use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::vec::Vec;

use crate::ast::{Block, PrefixExpr, PrefixItem, Stmt, Symbol, Visibility};
use crate::diagnostic::type_display::type_name;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirBlock, HirExpr, HirExprKind, HirLine};
use crate::resolve::DefId;
use crate::types::{TypeId, TypeKind};

use super::binding_rules::{check_shadow, detect_field_accessor_fn, prepare_function, Declaration};
use super::diagnostics::type_error;
use super::env::{Binding, BindingKind};
use super::signature::{declare_signature, mangle_function_symbol_for_def};
use super::syntax_helpers::StatementGates;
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
    // 初期化式だけでは具体化できない総称関数を先に診断する。
    // その後で前方参照の型と結合し、別名や後続の使用にも同じ型を伝える。
    fn check_initializer(
        &mut self,
        head: Option<&PrefixItem>,
        value: &HirExpr,
        diagnostics_start: usize,
    ) {
        if self.diagnostics[diagnostics_start..].iter()
            .any(|d| d.severity == crate::diagnostic::Severity::Error)
        {
            return;
        }
        let before = self.diagnostics.len();
        super::hir_finalize::unresolved_generic_call_type_arg_diagnostics_in_expr(
            self.ctx, value, &[], &mut self.diagnostics,
        );
        if self.diagnostics.len() != before {
            return;
        }
        let Some(PrefixItem::Symbol(Symbol::Let { name, .. })) = head else {
            return;
        };
        let Some((usage, expected)) = self.generated_functions.forward_read(name.span) else {
            return;
        };
        let checkpoint = self.ctx.checkpoint();
        if self.ctx.unify(expected, value.ty).is_ok() {
            self.ctx.commit(checkpoint);
            return;
        }
        self.ctx.rollback(checkpoint);
        self.diagnostics.push(
            type_error(
                TypeDiagnosticCode::AssignmentMismatch,
                format!(
                    "an earlier use of `{}` requires `{}`, but this initializer has type `{}`",
                    name.name,
                    type_name(self.ctx, expected),
                    type_name(self.ctx, value.ty),
                ),
                value.span,
            )
            .with_secondary_label(usage, Some(format!("`{}` is first used here", name.name)))
            .with_help("use the same type for the initializer and the earlier reference"),
        );
    }

    pub(super) fn check_block(
        &mut self,
        block: &Block,
        base_depth: usize,
        new_scope: bool,
        expected_last_ty: Option<TypeId>,
    ) -> Option<(HirBlock, Option<TypeId>)> {
        self.check_block_with_lambda(block, base_depth, new_scope, expected_last_ty, false)
    }

    pub(super) fn check_block_with_lambda(
        &mut self,
        block: &Block,
        base_depth: usize,
        new_scope: bool,
        mut expected_last_ty: Option<TypeId>,
        infer_lambda_effect: bool,
    ) -> Option<(HirBlock, Option<TypeId>)> {
        let mut pending_lambda = None;
        let old_effect = self.current_effect;
        // Match arms pre-open the value scope for their pattern variables.
        // Their type labels still belong to the arm's own block.
        let label_mark = self.labels.mark();

        if new_scope {
            self.env.push_scope();
        }

        // Use the same active declarations for hoisting and checking. A
        // disabled declaration cannot change lookup or the block result.
        let gates = StatementGates {
            target: self.target,
            profile: self.profile,
            test_mode: self.test_mode,
        };
        let mut has_alias = false;
        let mut active = gates.active(block)
            .inspect(|stmt| has_alias |= matches!(stmt, Stmt::FnAlias(_)))
            .collect::<Vec<_>>();
        let aliases = if has_alias {
            super::function_alias::local::classify(
                active.iter().copied(),
                |id| self.lookup_unqualified_value_for_read(id, false).is_some(),
                |id| self.lookup_unqualified_callable_any(id).is_some(),
            )
        } else {
            Default::default()
        };
        let bindings = aliases.values.iter()
            .map(|&(i, alias)| (i, super::function_alias::local::value_binding(alias)))
            .collect::<Vec<_>>();
        for (index, binding) in &bindings {
            active[*index] = binding;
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
                    check_shadow(
                        &mut self.diagnostics,
                        self.env,
                        self.import_resolution,
                        name,
                        Declaration::Value("binding"),
                        *no_shadow,
                    );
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
                        _ => {
                            use super::function_alias::local::{initial, Initial};
                            if let Some(Initial::Name { target, forced }) = initial(items) {
                                let earlier = name.name != target.name && declarations.contains(&target.name);
                                function_values.push((name, target, forced, earlier));
                            }
                            self.ctx.fresh_var(None)
                        }
                    };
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
            } else if let Stmt::FnDef(f) = stmt {
                let mut labels = self.labels.clone();
                // 無名関数はブロックの値であり、仮引数を束縛する前に期待型を確定する。
                let lambda_ty = expected_last_ty.filter(|&expected| {
                    f.is_lambda && matches!(
                        self.ctx.get_ref(self.ctx.resolve_id(expected)),
                        TypeKind::Function { type_params, params, .. }
                            if type_params.is_empty() && params.len() == f.params.len()
                    )
                });
                let (ty, bounds) = if let Some(ty) = lambda_ty {
                    (ty, Default::default())
                } else {
                    declare_signature(
                        self.ctx, &mut labels, f, self.traits, &mut self.diagnostics,
                    )
                };
                if let TypeKind::Function { effect, .. } = self.ctx.get(ty) {
                    if !prepare_function(
                        &mut self.diagnostics, self.env, self.import_resolution, self.ctx,
                        &f.name, f.no_shadow, f.params.len(), ty, &bounds,
                    ) {
                        continue;
                    }
                    let symbol = mangle_function_symbol_for_def(&f.name.name, ty, self.ctx, f.name.span);
                    let binding = Binding {
                        name: f.name.name.clone(),
                        ty,
                        visibility: Visibility::Private,
                        mutable: false,
                        no_shadow: f.no_shadow,
                        defined: true,
                        span: f.name.span,
                        kind: BindingKind::Func {
                            constructor: None,
                            def_id: DefId::from_span(f.name.span),
                            symbol,
                            effect,
                            arity: f.params.len(),
                            builtin: None,
                            field_accessor: detect_field_accessor_fn(f),
                            type_param_bounds: bounds.clone(),
                            inherited_type_args: self.ctx.rigid_parameters().to_vec(),
                        },
                    };
                    // ブロック末尾で取得するのは宣言した関数の値である。
                    // 引数がない場合も、通常の関数型への束縛と同様に自動適用を抑える。
                    if f.is_lambda {
                        expected_last_ty = Some(ty);
                    }
                    if f.is_lambda && infer_lambda_effect {
                        // 無名関数を参照するのは同じブロックの末尾だけである。
                        // 本体が要求する effect を確定してから関数値を登録する。
                        pending_lambda = Some(binding);
                    } else {
                        let _ = self.env.insert_local(binding);
                    }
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

        if !aliases.functions.is_empty() {
            super::function_alias::declare(
                self.env, self.import_resolution, self.ctx, &mut self.diagnostics,
                &aliases.functions, |_| false,
            );
        }

        // 初期化式の位置で既に宣言された値を優先する。引数を要する関数の
        // 単独の束縛は関数値を保持し、引数なしの関数は明示した参照だけを保持する。
        for (name, id, forced, earlier) in function_values {
            let ty = if let Some((_, candidates)) = self.lookup_qualified_bindings(id) {
                let [binding] = candidates.as_slice() else { continue };
                binding.ty
            } else if earlier {
                let Some(local) = self.env.lookup_current_value(&id.name) else { continue };
                local.ty
            } else if let Some(value) = self.lookup_unqualified_value_for_read(id, false) {
                value.ty
            } else {
                let candidates = self.lookup_all_unqualified_callables(id);
                let [binding] = candidates.as_slice() else { continue };
                binding.ty
            };
            let TypeKind::Function { type_params, params, result, .. } =
                self.ctx.get_ref(self.ctx.resolve_id(ty))
            else { continue };
            // オーバーロードや総称関数は初期化式で具体化する。
            if !type_params.is_empty()
                || super::hir_finalize::type_contains_unbound_var_outside(self.ctx, ty, &[])
            {
                continue;
            }
            let value = if forced || !params.is_empty() { ty } else { *result };
            if matches!(self.ctx.get_ref(self.ctx.resolve_id(value)), TypeKind::Function { .. }) {
                if let Some(local) = self.env.lookup_mut(&name.name) {
                    local.ty = value;
                }
            }
        }

        let mut lines = Vec::new();
        let mut diverges = false;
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
                origin: Default::default(),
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
                        Some(typed) => {
                            if let HirExprKind::Let { value, .. } = &typed.kind {
                                self.check_initializer(expr.items.first(), value, diagnostics_start);
                            }
                            let is_last_expr = Some(idx) == last_expr_idx;
                            let mut drop_result = !is_last_expr;
                            if matches!(stmt, Stmt::ExprSemi(_, _)) {
                                // `;` explicitly discards the statement value even
                                // when it appears on the last line of a block.
                                drop_result = true;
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

                            // 破棄できるのは式が返した値だけである。非復帰の式の後に
                            // 到達可能な値はなく、末尾の `;` でも `unit` にはならない。
                            diverges |= self.ctx.resolve_id(typed.ty) == self.ctx.never();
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
                    let checked = check_function(
                        f,
                        ty,
                        pending_lambda.as_mut(),
                        self.target,
                        self.profile,
                        self.test_mode,
                        self.ctx,
                        self.env,
                        &mut labels,
                        self.string_table,
                        self.enums,
                        self.structs,
                        self.constructor_functions,
                        bounds,
                        self.traits,
                        self.impls,
                        self.generated_functions,
                        self.import_resolution,
                        self.source_map,
                    );
                    if let Some(binding) = pending_lambda.take() {
                        expected_last_ty = Some(binding.ty);
                        let _ = self.env.insert_local(binding);
                    }
                    match checked {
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
        if diverges && (stack.len() == base_depth || stack.len() == base_depth + 1) {
            final_ty = self.ctx.never();
            value_ty = Some(final_ty);
        } else if stack.len() == base_depth {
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
