use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::vec::Vec;

use crate::ast::{Block, PrefixExpr, PrefixItem, Stmt, Symbol, Visibility};
use crate::diagnostic_codes::{ResolveDiagnosticCode, TypeDiagnosticCode};
use crate::hir::{HirBlock, HirExpr, HirExprKind, HirLine};
use crate::resolve::DefId;
use crate::types::{TypeId, TypeKind};

use super::binding_rules::{
    detect_field_accessor_fn, emit_shadow_warning, find_visible_nonshadow_same_signature_func,
    find_visible_same_signature_func, is_callable_binding, shadow_blocked_by_nonshadow,
};
use super::diagnostics::{resolve_error, type_error};
use super::env::{Binding, BindingKind};
use super::signature::{declare_signature, mangle_function_symbol_for_def};
use super::syntax_helpers::gate_allows;
use super::{check_function, BlockChecker, StackEntry};

fn block_check_dump_enabled() -> bool {
    #[cfg(target_os = "none")]
    {
        false
    }
    #[cfg(not(target_os = "none"))]
    {
        std::env::var("NEPL_DUMP_HIR").is_ok()
    }
}

macro_rules! block_check_log {
    ($($arg:tt)*) => {{
        #[cfg(target_os = "none")]
        {
            let _ = core::format_args!($($arg)*);
        }
        #[cfg(not(target_os = "none"))]
        {
            std::eprintln!($($arg)*);
        }
    }};
}

macro_rules! block_check_dump {
    ($($arg:tt)*) => {
        if block_check_dump_enabled() {
            block_check_log!($($arg)*);
        }
    };
}

impl<'a> BlockChecker<'a> {
    pub(super) fn check_block(
        &mut self,
        block: &Block,
        base_depth: usize,
        new_scope: bool,
        expected_last_ty: Option<TypeId>,
    ) -> Option<(HirBlock, Option<TypeId>)> {
        let old_effect = self.current_effect;
        // Match arms pre-open the value scope for their pattern variables.
        // Their type labels still belong to the arm's own block.
        let label_mark = self.labels.mark();

        if new_scope {
            self.env.push_scope();
        }

        // Use the same active declarations for hoisting and checking. A
        // disabled declaration cannot change lookup or the block result.
        let mut active = Vec::new();
        let mut pending_if = None;
        for stmt in &block.items {
            if let Stmt::Directive(d) = stmt {
                if let Some(allowed) = gate_allows(d, self.target, self.profile, self.test_mode) {
                    pending_if = Some(allowed);
                    continue;
                }
            }
            if pending_if.take().unwrap_or(true) {
                active.push(stmt);
            }
        }
        let last_expr_idx = active.iter().rposition(|s| matches!(s, Stmt::Expr(_) | Stmt::ExprSemi(_, _)));
        let mut nested_signatures = BTreeMap::new();
        let mut function_values = Vec::new();
        let mut declarations = BTreeSet::new();
        for (idx, &stmt) in active.iter().enumerate() {
            if let Stmt::Expr(PrefixExpr { items, .. })
            | Stmt::ExprSemi(PrefixExpr { items, .. }, _) = stmt
            {
                if let Some(PrefixItem::Symbol(Symbol::Let {
                    name,
                    mutable,
                    no_shadow,
                })) = items.first()
                {
                    // Subsequent bindings take effect at their own declaration.
                    // In particular an earlier mutable binding remains mutable.
                    if name.name == "_" || !declarations.insert(&name.name) || *mutable
                        || self.env.lookup_current_value(&name.name).is_some()
                    {
                        continue;
                    }
                    if let Some(blocked) = shadow_blocked_by_nonshadow(self.env, &name.name) {
                        self.diagnostics.push(resolve_error(
                            ResolveDiagnosticCode::ShadowNoShadowViolation,
                            format!("cannot shadow non-shadowable symbol '{}'", name.name),
                            name.span,
                        ));
                        self.diagnostics.push(
                            resolve_error(
                                ResolveDiagnosticCode::ShadowNoShadowViolation,
                                "non-shadowable declaration is here",
                                blocked.span,
                            )
                            .with_secondary_label(name.span, Some("shadow attempt".into())),
                        );
                        continue;
                    }
                    if *no_shadow && self.env.lookup_any(&name.name).is_some() {
                        self.diagnostics.push(resolve_error(
                            ResolveDiagnosticCode::ShadowNoShadowConflict,
                            format!(
                                "noshadow declaration '{}' conflicts with existing symbol",
                                name.name
                            ),
                            name.span,
                        ));
                        continue;
                    }
                    // A complete annotation can describe a forward call.
                    // Labels introduced here remain local to the initializer.
                    let ty = match items.get(1) {
                        Some(PrefixItem::TypeAnnotation(annotation, _)) => {
                            let mark = self.labels.mark();
                            let ty = super::type_expr::type_from_expr(self.ctx, self.labels, annotation);
                            self.labels.restore(mark);
                            if super::hir_finalize::type_contains_unbound_var_outside(self.ctx, ty, &[]) {
                                self.ctx.fresh_var(None)
                            } else {
                                ty
                            }
                        }
                        Some(PrefixItem::Symbol(Symbol::Ident(id, args, true)))
                            if items.len() == 2 && args.is_empty() =>
                        {
                            function_values.push((name, id));
                            self.ctx.fresh_var(None)
                        }
                        _ => self.ctx.fresh_var(None),
                    };
                    emit_shadow_warning(
                        &mut self.diagnostics,
                        self.env,
                        &name.name,
                        name.span,
                        "let",
                    );
                    let _ = self.env.insert_local(Binding {
                        name: name.name.clone(),
                        ty,
                        visibility: Visibility::Private,
                        mutable: false,
                        no_shadow: *no_shadow,
                        defined: false,
                        span: name.span,
                        kind: BindingKind::Var(None),
                    });
                    block_check_dump!("typecheck: hoisted binding {}", name.name);
                }
            } else if let Stmt::FnAlias(_) = stmt {
                // function alias is handled at top-level
            } else if let Stmt::FnDef(f) = stmt {
                let mut labels = self.labels.clone();
                let (ty, bounds) = declare_signature(
                    self.ctx, &mut labels, f, self.traits, &mut self.diagnostics,
                );
                if let TypeKind::Function { effect, .. } = self.ctx.get(ty) {
                    if let Some(blocked) = shadow_blocked_by_nonshadow(self.env, &f.name.name) {
                        if is_callable_binding(blocked) {
                            if let Some(conflict) = find_visible_nonshadow_same_signature_func(
                                self.env,
                                self.import_resolution,
                                &f.name.name,
                                ty,
                                &bounds,
                                f.name.span,
                                self.ctx,
                            ) {
                                self.diagnostics.push(
                                    resolve_error(
                                        ResolveDiagnosticCode::ShadowNoShadowViolation,
                                        format!(
                                            "cannot shadow non-shadowable function '{}' with same signature",
                                            f.name.name
                                        ),
                                        f.name.span,
                                    ),
                                );
                                self.diagnostics.push(
                                    resolve_error(
                                        ResolveDiagnosticCode::ShadowNoShadowViolation,
                                        "non-shadowable function declaration is here",
                                        conflict.span,
                                    )
                                    .with_secondary_label(
                                        f.name.span,
                                        Some("shadow attempt".into()),
                                    ),
                                );
                                continue;
                            }
                            // 関数同名はオーバーロードとして扱う（異なるシグネチャは許可）。
                        } else {
                            self.diagnostics.push(resolve_error(
                                ResolveDiagnosticCode::ShadowNoShadowViolation,
                                format!("cannot shadow non-shadowable symbol '{}'", f.name.name),
                                f.name.span,
                            ));
                            self.diagnostics.push(
                                resolve_error(
                                    ResolveDiagnosticCode::ShadowNoShadowViolation,
                                    "non-shadowable declaration is here",
                                    blocked.span,
                                )
                                .with_secondary_label(f.name.span, Some("shadow attempt".into())),
                            );
                            continue;
                        }
                    }
                    if f.no_shadow
                        && (self
                            .env
                            .lookup_all_any_defined(&f.name.name)
                            .iter()
                            .any(|b| !is_callable_binding(b))
                            || find_visible_same_signature_func(
                                self.env,
                                self.import_resolution,
                                &f.name.name,
                                ty,
                                &bounds,
                                f.name.span,
                                self.ctx,
                            )
                            .is_some())
                    {
                        self.diagnostics.push(resolve_error(
                            ResolveDiagnosticCode::ShadowNoShadowConflict,
                            format!(
                                "noshadow declaration '{}' conflicts with existing symbol",
                                f.name.name
                            ),
                            f.name.span,
                        ));
                        continue;
                    }
                    let symbol = mangle_function_symbol_for_def(&f.name.name, ty, self.ctx, f.name.span);
                    let has_non_callable_conflict = self
                        .env
                        .lookup_all_any_defined(&f.name.name)
                        .iter()
                        .any(|b| !is_callable_binding(b));
                    if has_non_callable_conflict {
                        emit_shadow_warning(
                            &mut self.diagnostics,
                            self.env,
                            &f.name.name,
                            f.name.span,
                            "fn",
                        );
                    }
                    let _ = self.env.insert_local(Binding {
                        name: f.name.name.clone(),
                        ty,
                        visibility: Visibility::Private,
                        mutable: false,
                        no_shadow: f.no_shadow,
                        defined: true,
                        span: f.name.span,
                        kind: BindingKind::Func {
                            def_id: DefId::from_span(f.name.span),
                            symbol,
                            effect,
                            arity: f.params.len(),
                            builtin: None,
                            field_accessor: detect_field_accessor_fn(f),
                            type_param_bounds: bounds.clone(),
                            inherited_type_args: self.ctx.rigid_parameters().to_vec(),
                        },
                    });
                    nested_signatures.insert(idx, (ty, labels, bounds));
                } else {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::FunctionSignatureNotFunction,
                        "function signature must be a function type",
                        f.name.span,
                    ));
                }
            }
        }

        // All nested signatures are visible now. A reference to a single
        // monomorphic function already has a complete type, even before
        // its initializer is evaluated. Overloads and generics need context
        // in the initializer itself.
        for (name, id) in function_values {
            let candidates = self.lookup_callable_apply_bindings(&id.name, false, id.span);
            if let [binding] = candidates.bindings.as_slice() {
                if matches!(self.ctx.get(binding.ty), TypeKind::Function { type_params, .. } if type_params.is_empty())
                    && !super::hir_finalize::type_contains_unbound_var_outside(self.ctx, binding.ty, &[])
                {
                    if let Some(local) = self.env.lookup_mut(&name.name) {
                        local.ty = binding.ty;
                    }
                }
            }
        }

        let mut lines = Vec::new();
        let mut stack: Vec<StackEntry> = Vec::new();
        for _ in 0..base_depth {
            stack.push(StackEntry {
                ty: self.ctx.unit(),
                expr: HirExpr {
                    ty: self.ctx.unit(),
                    kind: HirExprKind::Unit,
                    span: block.span,
                },
                type_args: Vec::new(),
                assign: None,
                function_ref: Default::default(),
                auto_call: true,
            });
        }

        for (idx, stmt) in active.into_iter().enumerate() {
            // Drop stray unit between lines: [X, ()] -> [X]
            if stack.len() == base_depth + 1 {
                if matches!(self.ctx.get(stack.last().unwrap().ty), TypeKind::Unit) {
                    stack.pop();
                }
            }

            match stmt {
                Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) => {
                    let expected_stmt_ty = if matches!(stmt, Stmt::ExprSemi(_, _)) {
                        None
                    } else if Some(idx) == last_expr_idx {
                        expected_last_ty
                    } else {
                        None
                    };
                    let diagnostics_start = self.diagnostics.len();
                    let initializing = match expr.items.first() {
                        Some(PrefixItem::Symbol(Symbol::Let { name, .. })) => Some(name.span),
                        _ => None,
                    };
                    self.env.scopes.last_mut().unwrap().initializing = initializing;
                    let checked = self.check_prefix(expr, base_depth, &mut stack, expected_stmt_ty);
                    self.env.scopes.last_mut().unwrap().initializing = None;
                    match checked {
                        Some((typed, dropped_from_prefix)) => {
                            // A later use of the binding cannot specialize a
                            // generic call or function value in its initializer.
                            if let HirExprKind::Let { value, .. } = &typed.kind {
                                if !self.diagnostics[diagnostics_start..].iter().any(|d| {
                                    d.severity == crate::diagnostic::Severity::Error
                                }) {
                                    super::hir_finalize::unresolved_generic_call_type_arg_diagnostics_in_expr(
                                        self.ctx, value, &[], &mut self.diagnostics,
                                    );
                                }
                            }
                            let is_last_expr = Some(idx) == last_expr_idx;
                            let mut drop_result = !is_last_expr;
                            if matches!(stmt, Stmt::ExprSemi(_, _)) {
                                // `;` explicitly discards the statement value even
                                // when it appears on the last line of a block.
                                drop_result = true;
                            }

                            if dropped_from_prefix {
                                self.diagnostics.push(type_error(
                                    TypeDiagnosticCode::StackExtraValues,
                                    "expression left extra values on the stack",
                                    typed.span,
                                ));
                            }

                            // If there was an explicit semicolon token, require that the
                            // statement left exactly one value on the stack; otherwise
                            // emit a diagnostic and recover.
                            if let Stmt::ExprSemi(_, semi_span) = stmt {
                                if stack.len() != base_depth + 1 {
                                    let sp = semi_span.unwrap_or(typed.span);
                                    self.diagnostics.push(type_error(
                                        TypeDiagnosticCode::StackExtraValues,
                                        "statement must leave exactly one value on the stack",
                                        sp,
                                    ));
                                    while stack.len() > base_depth {
                                        stack.pop();
                                    }
                                    drop_result = true;
                                }
                            }

                            if drop_result {
                                // Pop all values down to base_depth
                                while stack.len() > base_depth {
                                    let _ = stack.pop();
                                }
                            }

                            // Previously a fallback was here; lower-let is handled in `check_prefix`

                            lines.push(HirLine {
                                expr: typed,
                                drop_result,
                            });
                        }
                        None => {}
                    }
                }
                Stmt::Directive(_) => {}
                Stmt::FnAlias(_) => {}
                Stmt::FnDef(f) => {
                    let Some((ty, mut labels, mut bounds)) = nested_signatures.remove(&idx) else {
                        continue;
                    };
                    if let Err((name, local, inferred)) = labels.inherit_locals(self.labels, label_mark, self.ctx) {
                        let expected = crate::diagnostic::type_display::type_name(self.ctx, local);
                        let actual = crate::diagnostic::type_display::type_name(self.ctx, inferred);
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::AnnotationMismatch,
                            format!("`.{name}` is `{expected}` in this scope, but a previous call requires `{actual}`"),
                            f.signature.span(),
                        ));
                        continue;
                    }
                    for (parameter, outer_bounds) in self.type_param_bounds.iter() {
                        bounds.insert(parameter, outer_bounds.to_vec());
                    }
                    match check_function(
                        f,
                        ty,
                        false,
                        self.target,
                        self.profile,
                        self.test_mode,
                        self.ctx,
                        self.env,
                        &mut labels,
                        self.string_table,
                        self.enums,
                        self.structs,
                        self.instantiations,
                        bounds,
                        self.traits,
                        self.impls,
                        self.generated_functions,
                        self.import_resolution,
                        self.source_map,
                    ) {
                        Ok(checked) => {
                            self.diagnostics.extend(checked.diagnostics);
                            self.generated_functions.push(checked.function, self.env);
                        }
                        Err(mut diags) => self.diagnostics.append(&mut diags),
                    }
                }
                Stmt::StructDef(_) => {}
                Stmt::EnumDef(_) => {}
                Stmt::Wasm(_) => {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::RawBlockInvalidPlacement,
                        "wasm block is only allowed as a function body",
                        block.span,
                    ));
                }
                Stmt::LlvmIr(_) => {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::RawBlockInvalidPlacement,
                        "llvm ir block is only allowed as a function body",
                        block.span,
                    ));
                }
                Stmt::Trait(_) | Stmt::Impl(_) => {}
            }
        }

        // Handle final stack depth. Prefer to be forgiving: if there are
        // extra values on the stack, drop them with a warning rather than
        // failing hard. This keeps `:`-blocks and `if` branch combinations
        // usable while preserving diagnostics for surprising code.
        let final_ty: TypeId;
        let value_ty: Option<TypeId>;
        if stack.len() == base_depth {
            let u = self.ctx.unit();
            final_ty = u;
            value_ty = Some(u);
        } else if stack.len() == base_depth + 1 {
            let t = stack.last().unwrap().ty;
            final_ty = t;
            value_ty = Some(t);
        } else if stack.len() > base_depth + 1 {
            // Too many values: report an error and pop extras for recovery.
            let extras = stack.len() - (base_depth + 1);
            for _ in 0..extras {
                // Pop and ignore the extra value(s).
                stack.pop();
            }
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::StackExtraValues,
                "block left extra values on the stack",
                block.span,
            ));
            if stack.len() == base_depth {
                let u = self.ctx.unit();
                final_ty = u;
                value_ty = Some(u);
            } else {
                let t = stack.last().unwrap().ty;
                final_ty = t;
                value_ty = Some(t);
            }
        } else {
            // Fewer than expected: this is a hard error.
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::BlockStackInconsistent,
                "block leaves inconsistent stack state",
                block.span,
            ));
            final_ty = self.ctx.unit();
            value_ty = None;
        };

        if block_check_dump_enabled() {
            block_check_dump!(
                "NEPL_DUMP_HIR: block span={:?} lines={} final_ty={:?} value_ty={:?}",
                block.span,
                lines.len(),
                final_ty,
                value_ty
            );
            // Print env scopes and a compact preview of the HIR lines for diagnosis
            block_check_dump!("NEPL_DUMP_HIR: env scopes=\n{:?}", self.env.scopes);
            for (i, l) in lines.iter().enumerate() {
                block_check_dump!(
                    "NEPL_DUMP_HIR: line {} -> expr.kind = {:?}, ty={:?}, drop={}",
                    i,
                    l.expr.kind,
                    l.expr.ty,
                    l.drop_result
                );
            }
        }

        if new_scope {
            self.env.pop_scope();
        }

        self.labels.restore(label_mark);
        self.current_effect = old_effect;

        Some((
            HirBlock {
                lines,
                ty: final_ty,
                span: block.span,
            },
            value_ty,
        ))
    }
}
