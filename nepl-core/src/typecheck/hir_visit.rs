//! Visits all expressions, including branches, nested blocks and indirect callees.

use crate::hir::{HirBody, HirExpr, HirExprKind, HirFunction};
use alloc::vec::Vec;

pub(crate) fn visit(function: &mut HirFunction, f: impl FnMut(&mut HirExpr)) {
    let HirBody::Block(block) = &mut function.body else {
        return;
    };
    visit_exprs(block.lines.iter_mut().map(|line| &mut line.expr), f);
}

pub(super) fn visit_exprs<'a>(
    roots: impl IntoIterator<Item = &'a mut HirExpr>,
    mut f: impl FnMut(&mut HirExpr),
) {
    let mut pending: Vec<_> = roots.into_iter().collect();
    while let Some(expr) = pending.pop() {
        f(expr);
        match &mut expr.kind {
            HirExprKind::Call { args, .. } | HirExprKind::Intrinsic { args, .. } => {
                pending.extend(args)
            }
            HirExprKind::CallIndirect { callee, args, .. } => {
                pending.push(callee);
                pending.extend(args);
            }
            HirExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                pending.push(cond);
                pending.push(then_branch);
                pending.push(else_branch);
            }
            HirExprKind::While { cond, body } => {
                pending.push(cond);
                pending.push(body);
            }
            HirExprKind::Match { scrutinee, arms } => {
                pending.push(scrutinee);
                pending.extend(arms.iter_mut().map(|arm| &mut arm.body));
            }
            HirExprKind::EnumConstruct { payload, .. } => pending.extend(payload.as_deref_mut()),
            HirExprKind::StructConstruct { fields, .. } => pending.extend(fields),
            HirExprKind::TupleConstruct { items } => pending.extend(items),
            HirExprKind::Block(block) => {
                pending.extend(block.lines.iter_mut().map(|line| &mut line.expr))
            }
            HirExprKind::Let { value, .. }
            | HirExprKind::Set { value, .. }
            | HirExprKind::AddrOf(value)
            | HirExprKind::Deref(value) => pending.push(value),
            HirExprKind::LiteralI32(_)
            | HirExprKind::LiteralI64(_)
            | HirExprKind::LiteralF32(_)
            | HirExprKind::LiteralBool(_)
            | HirExprKind::LiteralStr(_)
            | HirExprKind::Unit
            | HirExprKind::Var(_)
            | HirExprKind::FnValue(_)
            | HirExprKind::MemoizedFunctionValue(_)
            | HirExprKind::Drop { .. } => {}
        }
    }
}
