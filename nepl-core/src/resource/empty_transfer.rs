//! 型付き一括転送の 0 件の経路では、呼び出し先が実行する式だけを照合する。

use crate::hir::selected_definitions::ungroup;
use crate::hir::{HirBlock, HirBody, HirExpr, HirExprKind, HirFunction};
use crate::resource_primitives::MemoryHelperPrimitive;

use super::initialized_alias_relation_op::relation_holds;
use super::lower::LoweringEnvironment;
use super::model::ResourceScalar;
use super::result_variant::ResultVariant;
use super::variant_name::variant_names_match;

/// 0 件のときにメモリへアクセスせず成功することを確認する。
/// 比較や束縛を解釈できない場合、両ポインタの由来を通常どおり検査する。
pub(super) fn empty_transfer_returns_without_access(
    function: &HirFunction,
    env: &LoweringEnvironment,
) -> bool {
    let [_, _, count] = function.params.as_slice() else { return false };
    if function.params.iter().any(|p| p.mutable) {
        return false;
    }
    let HirBody::Block(block) = &function.body else { return false };
    let Some(mut expr) = result_after_projections(block, function, env) else { return false };
    loop {
        match &expr.kind {
            HirExprKind::Block(block) => {
                let Some(next) = result_after_projections(block, function, env) else { return false };
                expr = next;
            }
            HirExprKind::If { cond, then_branch, else_branch } => {
                let Some(value) = compare_at_zero(cond, &count.name, env) else { return false };
                expr = if value { then_branch } else { else_branch };
            }
            HirExprKind::EnumConstruct { variant, payload, .. } => {
                return variant_names_match(variant, ResultVariant::Ok.name())
                    && payload.as_deref().is_none_or(|value| matches!(value.kind, HirExprKind::Unit));
            }
            _ => return false,
        }
    }
}

fn result_after_projections<'a>(
    block: &'a HirBlock,
    function: &HirFunction,
    env: &LoweringEnvironment,
) -> Option<&'a HirExpr> {
    let (last, preceding) = block.lines.split_last()?;
    for line in preceding {
        let HirExprKind::Let { name, mutable: false, value } = &line.expr.kind else { return None };
        let HirExprKind::Call { callee, args } = &value.kind else { return None };
        let [arg] = args.as_slice() else { return None };
        let HirExprKind::Var(input) = &arg.kind else { return None };
        if function.params.iter().any(|p| p.name == *name)
            || !function.params[..2].iter().any(|p| p.name == *input)
            || env.memory.operation(callee, args, value.ty, env.types) != Some(MemoryHelperPrimitive::MemPtrAddr)
        {
            return None;
        }
    }
    (!last.drop_result).then_some(&last.expr)
}

fn compare_at_zero(expr: &HirExpr, count: &str, env: &LoweringEnvironment) -> Option<bool> {
    let expr = ungroup(expr)?;
    let HirExprKind::Call { callee, args } = &expr.kind else { return None };
    let ResourceScalar::Comparison(op) = env.scalars.operation(callee, args, expr.ty, env.types)?
    else { return None };
    let [left, right] = args.as_slice() else { return None };
    let operand = |value: &HirExpr| match &value.kind {
        HirExprKind::Var(name) if name == count => Some(0),
        HirExprKind::LiteralI32(value) => Some(*value),
        _ => None,
    };
    Some(relation_holds(operand(left)?, op.relation_op(), operand(right)?))
}
