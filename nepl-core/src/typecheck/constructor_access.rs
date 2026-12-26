//! 構造体の型引数に応じて決まる格納領域の構築権限を検査する。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::diagnostic::{type_display::type_name, Diagnostic};
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExprKind, HirFunction, HirModule};
use crate::resolve::DefId;
use crate::source_map::SourceMap;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::copy_capability::{
    is_complete_aggregate_value, local_struct_definition, target_contains_owner_backed_aggregate,
};
use super::diagnostics::type_error;
use super::hir_visit::visit;
use super::model::{StructConstructorPolicy, StructInfo};

/// 通常の型検査と単相化後の検査で、宣言元とフィールドの所有権を同じ規則で判定する。
pub(super) fn storage_construction_error(
    ctx: &TypeCtx,
    structs: &BTreeMap<String, StructInfo>,
    source_map: Option<&SourceMap>,
    name: &str,
    applied_ty: TypeId,
    mut fields: impl Iterator<Item = TypeId>,
    span: Span,
) -> Option<Diagnostic> {
    let info = &structs[name];
    let holds_owner = match info.constructor_policy {
        StructConstructorPolicy::OwnerBackedAggregateBoundaryOnly => true,
        StructConstructorPolicy::Public => {
            target_contains_owner_backed_aggregate(ctx, structs, applied_ty)
        }
        StructConstructorPolicy::RawMemoryBoundaryOnly(_) => false,
    };
    if !holds_owner
        || source_map
            .is_some_and(|map| map.owner_aggregate_constructor_boundary_allowed_at(span, name))
        || (local_struct_definition(ctx, structs, info.ty, span)
            && fields.all(|field| {
                is_complete_aggregate_value(ctx, field)
                    || !target_contains_owner_backed_aggregate(ctx, structs, field)
            }))
    {
        return None;
    }
    Some(
        type_error(
            TypeDiagnosticCode::OwnerAggregateConstructorRestricted,
            format!("cannot construct `{name}` from its storage fields here"),
            span,
        )
        .with_secondary_label(info.span, Some(format!("`{name}` is declared here")))
        .with_note(format!(
            "the instantiated type is `{}`",
            type_name(ctx, applied_ty)
        ))
        .with_help("use the defining module's constructor to preserve the storage invariants"),
    )
}

/// 型検査時の宣言表を保持し、単相化した関数に限って再検査する。
/// 一つの構築子を共有する関数値も参照位置ごとに判定する。
#[derive(Debug, Default)]
pub(crate) struct ConstructorChecks {
    structs: BTreeMap<String, StructInfo>,
    generic: BTreeSet<DefId>,
}

impl ConstructorChecks {
    pub(super) fn new(
        ctx: &TypeCtx,
        functions: &[HirFunction],
        structs: BTreeMap<String, StructInfo>,
    ) -> Self {
        if !structs.values().any(|info| !info.type_params.is_empty()) {
            return Self::default();
        }
        let generic: BTreeSet<_> = functions
            .iter()
            .filter(|f| {
                matches!(ctx.get_ref(f.func_ty),
                    TypeKind::Function { type_params, .. } if !type_params.is_empty())
            })
            .filter_map(|f| DefId::from_span(f.span))
            .collect();
        if generic.is_empty() {
            Self::default()
        } else {
            Self { structs, generic }
        }
    }

    pub(crate) fn check(
        self,
        module: &mut HirModule,
        ctx: &TypeCtx,
        source_map: Option<&SourceMap>,
    ) -> Vec<Diagnostic> {
        let mut errors = Vec::new();
        if self.generic.is_empty() {
            return errors;
        }
        for function in &mut module.functions {
            let span = function.span;
            if !DefId::from_span(span).is_some_and(|id| self.generic.contains(&id)) {
                continue;
            }
            visit(function, |expr| {
                let error = match &expr.kind {
                    // 宣言位置を持つ共通の構築子本体は、後続の関数値参照で検査する。
                    HirExprKind::StructConstruct {
                        name,
                        type_args,
                        fields,
                    } if !type_args.is_empty()
                        && self.structs.get(name).is_some_and(|info| info.span != span) =>
                    {
                        storage_construction_error(
                            ctx,
                            &self.structs,
                            source_map,
                            name,
                            expr.ty,
                            fields.iter().map(|field| field.ty),
                            expr.span,
                        )
                    }
                    HirExprKind::FnValue(identity)
                    | HirExprKind::MemoizedFunctionValue(identity) => {
                        let TypeKind::Function { params, result, .. } =
                            ctx.get_ref(ctx.resolve_id(identity.function_ty))
                        else {
                            return;
                        };
                        let TypeKind::Apply { base, .. } = ctx.get_ref(ctx.resolve_id(*result))
                        else {
                            return;
                        };
                        let TypeKind::Struct { name, .. } =
                            ctx.get_ref(ctx.resolve_named_type_id(*base))
                        else {
                            return;
                        };
                        let Some(info) = self.structs.get(name) else {
                            return;
                        };
                        if identity.def_id.is_none()
                            || identity.def_id != DefId::from_span(info.span)
                        {
                            return;
                        }
                        storage_construction_error(
                            ctx,
                            &self.structs,
                            source_map,
                            name,
                            *result,
                            params.iter().copied(),
                            expr.span,
                        )
                    }
                    _ => return,
                };
                if let Some(error) = error {
                    errors.push(error);
                }
            });
        }
        errors
    }
}
