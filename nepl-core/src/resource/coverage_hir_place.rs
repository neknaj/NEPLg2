extern crate alloc;

use alloc::string::String;

use crate::hir::{HirExpr, HirExprKind};
use crate::types::TypeCtx;

use super::address_projection::intrinsic_is_address_projection;
use super::coverage::ResourceCoverageCounts;
use super::coverage_hir_projection::{
    compiler_field_load_base_and_offset, get_field_intrinsic_owner,
    intrinsic_projects_reference_field,
};
use super::coverage_hir_scope::HirCoverageContext;

/// 値として読まれる末端だけを数える。中間の射影は変数や間接参照と
/// 同様に、読み出しまたは借用の対象を指定する。
fn nested_field_owner<'a>(
    context: &HirCoverageContext<'_>,
    expr: &'a HirExpr,
    types: &TypeCtx,
    string_literals: &[String],
) -> Option<&'a HirExpr> {
    let HirExprKind::Intrinsic { name, args, .. } = &expr.kind else {
        return None;
    };
    get_field_intrinsic_owner(name, args, expr.ty, types, string_literals).or_else(|| {
        compiler_field_load_base_and_offset(name, args, expr.ty, context.scalars(), types)
            .map(|(base, _)| base)
    })
}

pub(super) fn hir_place_expr_coverage(
    context: &mut HirCoverageContext<'_>,
    expr: &HirExpr,
    counts: &mut ResourceCoverageCounts,
    types: &TypeCtx,
    string_literals: &[String],
) {
    if let Some(owner) = nested_field_owner(context, expr, types, string_literals) {
        hir_field_projection_source_coverage(context, owner, counts, types, string_literals);
        return;
    }
    match &expr.kind {
        HirExprKind::Var(_) => {}
        HirExprKind::Deref(inner) => {
            counts.deref_projections += 1;
            hir_place_expr_coverage(context, inner, counts, types, string_literals);
        }
        HirExprKind::Intrinsic { name, args, .. }
            if intrinsic_is_address_projection(name) && !args.is_empty() =>
        {
            if intrinsic_projects_reference_field(name, args, expr.ty, types) {
                counts.borrows += 1;
                counts.deref_projections += 1;
            }
            hir_place_expr_coverage(context, &args[0], counts, types, string_literals);
            for arg in args.iter().skip(1) {
                context.hir_expr_coverage(arg, counts, types, string_literals);
            }
        }
        _ => context.hir_expr_coverage(expr, counts, types, string_literals),
    }
}

pub(super) fn hir_field_projection_source_coverage(
    context: &mut HirCoverageContext<'_>,
    expr: &HirExpr,
    counts: &mut ResourceCoverageCounts,
    types: &TypeCtx,
    string_literals: &[String],
) {
    if let Some(address) = context.callee_effects().load_address(expr) {
        if let Some(owner) = nested_field_owner(context, expr, types, string_literals) {
            hir_field_projection_source_coverage(context, owner, counts, types, string_literals);
            return;
        }
        counts.deref_projections += 1;
        hir_place_expr_coverage(context, address, counts, types, string_literals);
    } else {
        hir_place_expr_coverage(context, expr, counts, types, string_literals);
    }
}

pub(super) fn hir_reference_owner_source_coverage(
    context: &mut HirCoverageContext<'_>,
    expr: &HirExpr,
    counts: &mut ResourceCoverageCounts,
    types: &TypeCtx,
    string_literals: &[String],
) {
    if let HirExprKind::AddrOf(inner) = &expr.kind {
        hir_place_expr_coverage(context, inner, counts, types, string_literals);
    } else {
        hir_place_expr_coverage(context, expr, counts, types, string_literals);
    }
}
