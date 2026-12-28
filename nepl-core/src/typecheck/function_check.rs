use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::ast::{FnBody, FnDef, Visibility};
use crate::compiler::{BuildProfile, CompileTarget};
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirBody, HirFunction, HirParam};
use crate::resolve::ImportResolution;
use crate::source_map::SourceMap;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::binding_rules::{check_shadow, Declaration};
use super::diagnostics::type_error;
use super::env::{Binding, BindingKind, Env};
use super::hir_finalize::{
    resolve_type_ids_in_function, unresolved_generic_call_type_arg_diagnostics,
};
use super::model::{CheckedFunction, EnumInfo, StructInfo};
use super::signature::{
    mangle_function_symbol, mangle_function_symbol_for_def, type_contains_unbound_var,
};
use super::traits::{
    type_param_has_trait_application_bound, BoundEnv, ImplInfo, PendingTraitCheck, TraitInfo,
};
use super::type_expr::{LabelEnv, StringTable};
use super::BlockChecker;

macro_rules! function_check_log {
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
// ---------------------------------------------------------------------
// Function checking
// ---------------------------------------------------------------------

fn snapshot_function_type_param_bindings(
    ctx: &TypeCtx,
    func_ty: TypeId,
) -> BTreeMap<TypeId, Option<TypeId>> {
    let mut out = BTreeMap::new();
    let TypeKind::Function { type_params, .. } = ctx.get(func_ty) else {
        return out;
    };
    for tp in type_params {
        out.extend(ctx.snapshot_type_var_bindings(tp));
    }
    out
}

pub(super) fn check_function(
    f: &FnDef,
    func_ty: TypeId,
    inferred_lambda: Option<&mut Binding>,
    target: CompileTarget,
    profile: BuildProfile,
    test_mode: bool,
    ctx: &mut TypeCtx,
    env: &mut Env,
    labels: &mut LabelEnv,
    strings: &mut StringTable,
    enums: &BTreeMap<String, EnumInfo>,
    structs: &BTreeMap<String, StructInfo>,
    constructor_functions: &mut BTreeMap<String, HirFunction>,
    type_param_bounds: BoundEnv,
    traits: &BTreeMap<String, TraitInfo>,
    impls: &Vec<ImplInfo>,
    generated_functions: &mut super::captures::NestedFunctions,
    import_resolution: &ImportResolution,
    source_map: Option<&SourceMap>,
) -> Result<CheckedFunction, Vec<Diagnostic>> {
    let mut diags = Vec::new();
    let func_ty_snapshot = ctx.snapshot_type_var_bindings(func_ty);
    let type_param_snapshot = snapshot_function_type_param_bindings(ctx, func_ty);
    let (type_params, params_ty, result_ty, effect) = match ctx.get(func_ty) {
        TypeKind::Function {
            type_params,
            params,
            result,
            effect,
        } => (type_params, params, result, effect),
        _ => {
            diags.push(type_error(
                TypeDiagnosticCode::FunctionSignatureNotFunction,
                "function signature must be a function type",
                f.name.span,
            ));
            return Err(diags);
        }
    };
    if params_ty.len() != f.params.len() {
        diags.push(type_error(
            TypeDiagnosticCode::ArgumentArityMismatch,
            "parameter count mismatch with signature",
            f.name.span,
        ));
        return Err(diags);
    }
    diags.extend(
        crate::target_precheck::precheck_function_raw_body_target_with_test_mode(
            f, target, profile, test_mode,
        ),
    );
    if diags
        .iter()
        .any(|d| matches!(d.severity, crate::diagnostic::Severity::Error))
    {
        return Err(diags);
    }

    env.push_scope();
    for (param, ty) in f.params.iter().zip(&params_ty) {
        if param.name == "_" {
            continue;
        }
        check_shadow(
            &mut diags,
            env,
            import_resolution,
            param,
            Declaration::Value("parameter"),
            false,
        );
        let _ = env.insert_local(Binding {
            name: param.name.clone(),
            ty: *ty,
            visibility: Visibility::Private,
            mutable: false,
            no_shadow: false,
            defined: true,
            span: param.span,
            kind: BindingKind::Var(None),
        });
    }

    let checked_body = ctx.with_rigid_parameters(&type_params, |ctx| {
        let mut checker = BlockChecker {
            ctx,
            env,
            labels,
            string_table: strings,
            diagnostics: diags,
            failed_call_results: Vec::new(),
            pending_trait_bound_checks: Vec::new(),
            pending_struct_values: Vec::new(),
            current_effect: effect,
            inferred_effect: inferred_lambda.is_some().then_some(effect),
            enums,
            structs,
            constructor_functions,
            type_param_bounds: type_param_bounds.clone(),
            import_resolution,
            traits,
            impls,
            generated_functions,
            target,
            profile,
            test_mode,
            source_map,
        };

        let body_res = match &f.body {
            FnBody::Parsed(b) => {
                if let Some(raw) = checker.select_target_raw_body(b) {
                    if !checker.validate_raw_body_effect(&raw, f.name.span) {
                        checker.ctx.restore_type_var_bindings(&func_ty_snapshot);
                        return Err(checker.diagnostics);
                    }
                    raw
                } else {
                    match checker.check_block(b, 0, true, Some(result_ty)) {
                        Some((blk, _val)) => {
                            let lambda_body_failed = f.is_lambda && checker.diagnostics.iter().any(
                                |d| d.severity == crate::diagnostic::Severity::Error,
                            );
                            if !lambda_body_failed && checker.ctx.unify_expression(blk.ty, result_ty).is_err() {
                                let expected = crate::diagnostic::type_display::type_name(checker.ctx, result_ty);
                                let actual = crate::diagnostic::type_display::type_name(checker.ctx, blk.ty);
                                let span = blk.lines.iter().rev().find(|line| !line.drop_result)
                                    .map_or(f.name.span, |line| line.expr.span);
                                let expected_param = checker.labels.parameter_span(checker.ctx.resolve_id(result_ty));
                                let actual_param = checker.labels.parameter_span(checker.ctx.resolve_id(blk.ty));
                                let mut error = type_error(
                                    TypeDiagnosticCode::ReturnTypeMismatch,
                                    if checker.ctx.resolve_id(result_ty) == checker.ctx.never() {
                                        format!("this function is declared `never`, but its body returns `{actual}`")
                                    } else if f.is_lambda {
                                        format!("this anonymous function must return `{expected}`, found `{actual}`")
                                    } else if expected_param.is_some() && actual_param.is_some() && expected == actual {
                                        format!("`{}` returns a different type parameter also named `{actual}`", f.name.name)
                                    } else {
                                        format!("`{}` must return `{expected}`, found `{actual}`", f.name.name)
                                    },
                                    span,
                                );
                                if f.is_lambda {
                                    error = error.with_secondary_label(f.name.span, Some(format!(
                                        "the caller expects a function returning `{expected}`"
                                    )));
                                } else {
                                    error = error.with_secondary_label(f.signature.span(), Some(format!(
                                        "this signature requires `{expected}`"
                                    )));
                                }
                                if checker.ctx.resolve_id(result_ty) == checker.ctx.never() {
                                    error = error.with_help("declare the type returned by the body or make every path diverge");
                                } else if let (Some(required), Some(given)) = (expected_param, actual_param) {
                                    error = error.with_secondary_label(required, Some(format!(
                                        "the result must use `{expected}` declared here"
                                    ))).with_secondary_label(given, Some(format!(
                                        "the returned value uses `{actual}` declared here"
                                    ))).with_note("each declaration lets its caller choose the type independently");
                                } else if checker.ctx.is_rigid_parameter(result_ty) {
                                    error = error.with_note(format!(
                                        "the caller chooses `{expected}`, so returning a fixed type cannot satisfy this signature"
                                    ));
                                }
                                checker.diagnostics.push(error);
                            }
                            HirBody::Block(blk)
                        }
                        None => {
                            checker.ctx.restore_type_var_bindings(&func_ty_snapshot);
                            return Err(checker.diagnostics);
                        }
                    }
                }
            }
            FnBody::Wasm(wb) => {
                let raw = HirBody::Wasm(wb.clone());
                if !checker.validate_raw_body_effect(&raw, f.name.span) {
                    checker.ctx.restore_type_var_bindings(&func_ty_snapshot);
                    return Err(checker.diagnostics);
                }
                raw
            }
            FnBody::LlvmIr(lb) => {
                let raw = HirBody::LlvmIr(lb.clone());
                if !checker.validate_raw_body_effect(&raw, f.name.span) {
                    checker.ctx.restore_type_var_bindings(&func_ty_snapshot);
                    return Err(checker.diagnostics);
                }
                raw
            }
        };
        checker.check_pending_struct_values();
        Ok((
            body_res,
            checker.diagnostics,
            checker.pending_trait_bound_checks,
            checker.inferred_effect.unwrap_or(effect),
        ))
    });
    let params = f.params.iter().zip(&params_ty).map(|(p, ty)| HirParam {
        name: env.local_name(&p.name, p.span),
        ty: *ty,
        mutable: false,
    }).collect();
    env.pop_scope();
    let (body, mut diag_out, pending_trait_checks, body_effect) = checked_body?;
    for PendingTraitCheck {
        bound,
        target_ty,
        span,
    } in pending_trait_checks
    {
        let resolved = ctx.resolve_id(target_ty);
        let satisfied = type_param_has_trait_application_bound(
            ctx,
            &type_param_bounds,
            target_ty,
            &bound.application.trait_id,
            &bound.application.args,
        ) || type_param_has_trait_application_bound(
            ctx,
            &type_param_bounds,
            resolved,
            &bound.application.trait_id,
            &bound.application.args,
        ) || impls.iter().any(|imp| {
            imp.matches_trait_application(ctx, &bound.application.trait_id, &bound.application.args)
                && ctx.type_pattern_matches(imp.target_ty, resolved)
        });
        if !satisfied {
            diag_out.push(type_error(
                TypeDiagnosticCode::TraitBoundUnsatisfied,
                format!(
                    "type does not satisfy trait bound '{}'",
                    bound.display_name(ctx)
                ),
                span,
            ));
        }
    }
    let has_error = diag_out
        .iter()
        .any(|d| matches!(d.severity, crate::diagnostic::Severity::Error));
    if has_error {
        ctx.restore_type_var_bindings(&func_ty_snapshot);
        return Err(diag_out);
    }

    ctx.restore_type_var_bindings(&type_param_snapshot);
    let (func_ty, out_name) = if let Some(binding) = inferred_lambda {
        let ty = if body_effect == effect {
            func_ty
        } else {
            ctx.function(Vec::new(), params_ty.clone(), result_ty, body_effect)
        };
        let name = mangle_function_symbol_for_def(&f.name.name, ty, ctx, f.name.span);
        binding.ty = ty;
        if let BindingKind::Func { effect, symbol, .. } = &mut binding.kind {
            *effect = body_effect;
            *symbol = name.clone();
        }
        (ty, name)
    } else {
        let name = env
            .lookup_func_symbol(&f.name.name, func_ty, f.name.span, ctx)
            .unwrap_or_else(|| {
                if type_contains_unbound_var(ctx, func_ty) {
                    f.name.name.clone()
                } else {
                    mangle_function_symbol(&f.name.name, func_ty, ctx)
                }
            });
        (func_ty, name)
    };
    let effect = body_effect;
    // The source signature has only explicit parameters. A lifted function
    // must also specialize its captures, local types and nested calls.
    let lifted_ty = if ctx.rigid_parameters().is_empty() {
        func_ty
    } else {
        let mut parameters = type_params;
        parameters.extend_from_slice(ctx.rigid_parameters());
        ctx.function(parameters, params_ty.clone(), result_ty, effect)
    };
    let mut function = HirFunction {
        doc: f.doc.clone(),
        name: out_name,
        origin_name: f.name.name.clone(),
        raw_memory_op: super::memory_operation::operation(ctx, &f.name.name, &params_ty, result_ty).filter(|&op| {
            source_map
                .is_some_and(|map| map.raw_memory_operation_boundary_allowed_at(f.name.span, op))
        }),
        func_ty: lifted_ty,
        params,
        result: result_ty,
        effect,
        body,
        span: f.name.span,
    };
    if let Some(diagnostic) = super::memory_operation::selected_body_diagnostic(ctx, &function) {
        ctx.restore_type_var_bindings(&func_ty_snapshot);
        diag_out.push(diagnostic);
        return Err(diag_out);
    }
    resolve_type_ids_in_function(ctx, &mut function);
    let unresolved_type_arg_diags = unresolved_generic_call_type_arg_diagnostics(ctx, &function);
    if !unresolved_type_arg_diags.is_empty() {
        return Err(unresolved_type_arg_diags);
    }
    if crate::log::is_verbose() {
        let block_ty = match &function.body {
            HirBody::Block(block) => ctx.type_to_string(block.ty),
            _ => String::from("<non-block>"),
        };
        let tail_ty = match &function.body {
            HirBody::Block(block) => block
                .lines
                .last()
                .map(|line| ctx.type_to_string(line.expr.ty))
                .unwrap_or_else(|| String::from("<empty-block>")),
            _ => String::from("<non-block>"),
        };
        function_check_log!(
            "check_function result: name={} result={} block_ty={} tail_ty={} func_ty={}",
            function.name,
            ctx.type_to_string(function.result),
            block_ty,
            tail_ty,
            ctx.type_to_string(function.func_ty)
        );
    }
    Ok(CheckedFunction {
        function,
        diagnostics: diag_out,
    })
}
