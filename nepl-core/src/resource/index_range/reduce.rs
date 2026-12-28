//! 単一の戻り式を持つ関数で、添字と上限をそのまま受け取る経路を調べる。
//! 引数の展開は局所整数値の参照だけに限る。条件式も両方の枝も、
//! 比較、定数、変数および停止する整数演算で構成されることを確認する。

use super::{ungroup, variable, Cmp, Definitions, Effect, Expr, HirExpr, Range, ResourceScalar};
use crate::hir::selected_definitions::single_return;
use alloc::vec;

pub(super) struct Reduction<'d, 'm> {
    defs: &'d Definitions<'m>,
    outer: Range<'m>,
    remaining: usize,
    changed: bool,
}

impl<'d, 'm> Reduction<'d, 'm> {
    pub(super) fn new(defs: &'d Definitions<'m>, outer: Range<'m>) -> Self {
        // 再帰、深い転送、大きな式には元の呼び出しを残す。検査量はループごとに制限する。
        Self {
            defs,
            outer,
            remaining: 64,
            changed: false,
        }
    }

    pub(super) fn assignment(&mut self, value: &HirExpr) -> Option<(HirExpr, bool)> {
        self.changed = false;
        let result = self.expression(value, None)?;
        Some((result, self.changed))
    }

    fn expression(&mut self, expr: &HirExpr, local: Option<Range<'_>>) -> Option<HirExpr> {
        self.remaining = self.remaining.checked_sub(1)?;
        let expr = ungroup(expr)?;
        let types = self.defs.types;
        if types.resolve_id(expr.ty) != types.i32() {
            return None;
        }
        let range = local.unwrap_or(self.outer);
        let kind = match &expr.kind {
            Expr::LiteralI32(n) => Expr::LiteralI32(*n),
            Expr::Var(name) => {
                let name = if name == range.index {
                    self.outer.index
                } else if name == range.limit {
                    self.outer.limit
                } else if local.is_none() {
                    name.as_str()
                } else {
                    return None;
                };
                Expr::Var(name.into())
            }
            Expr::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let selected = self.predicate(ungroup(cond)?, range)?;
                let yes = self.expression(then_branch, local)?;
                let no = self.expression(else_branch, local)?;
                self.changed = true;
                return Some(if selected { yes } else { no });
            }
            Expr::Call { callee, args } => {
                let [left, right] = args.as_slice() else {
                    return None;
                };
                if matches!(self.defs.scalar(expr), Some(ResourceScalar::Arithmetic(_))) {
                    Expr::Call {
                        callee: callee.clone(),
                        args: vec![
                            self.expression(left, local)?,
                            self.expression(right, local)?,
                        ],
                    }
                } else {
                    let function = self.defs.functions.function(callee)?;
                    let [a, b] = function.params.as_slice() else {
                        return None;
                    };
                    if function.effect != Effect::Pure
                        || function.raw_memory_op.is_some()
                        || a.name == b.name
                        || a.mutable
                        || b.mutable
                        || types.resolve_id(a.ty) != types.i32()
                        || types.resolve_id(b.ty) != types.i32()
                        || types.resolve_id(function.result) != types.i32()
                    {
                        return None;
                    }
                    let args = (variable(left)?, variable(right)?);
                    let inner = if args == (range.index, range.limit) {
                        Range {
                            index: &a.name,
                            limit: &b.name,
                        }
                    } else if args == (range.limit, range.index) {
                        Range {
                            index: &b.name,
                            limit: &a.name,
                        }
                    } else {
                        return None;
                    };
                    return self.expression(single_return(function)?, Some(inner));
                }
            }
            _ => return None,
        };
        Some(HirExpr {
            kind,
            ty: expr.ty,
            span: expr.span,
        })
    }

    fn predicate(&self, expr: &HirExpr, range: Range<'_>) -> Option<bool> {
        let ResourceScalar::Comparison(op) = self.defs.scalar(expr)? else {
            return None;
        };
        let Expr::Call { args, .. } = &expr.kind else {
            return None;
        };
        let [a, b] = args.as_slice() else { return None };
        let a = ungroup(a)?;
        let b = ungroup(b)?;
        let (other, op) = if variable(a) == Some(range.index) {
            (b, op)
        } else if variable(b) == Some(range.index) {
            (
                a,
                match op {
                    Cmp::Lt => Cmp::Gt,
                    Cmp::Gt => Cmp::Lt,
                    Cmp::Ge => Cmp::Le,
                    Cmp::Le => Cmp::Ge,
                    _ => op,
                },
            )
        } else {
            return None;
        };
        if variable(other) == Some(range.limit) {
            return Some(matches!(op, Cmp::Lt | Cmp::Le | Cmp::Ne));
        }
        if matches!(other.kind, Expr::LiteralI32(0)) {
            return match op {
                Cmp::Lt => Some(false),
                Cmp::Ge => Some(true),
                _ => None,
            };
        }
        None
    }
}
