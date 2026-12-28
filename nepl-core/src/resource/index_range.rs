//! 符号付き整数の走査で確定した比較を、その反復の式に限って簡約する。
//! 共有の関数定義を変更せず、検査済みの引数だけを呼び出し位置で展開する。

use alloc::vec::Vec;
use core::cell::OnceCell;

use crate::ast::Effect;
use crate::hir::selected_definitions::{ungroup, SelectedDefinitions};
use crate::hir::{HirBlock, HirBody, HirExpr, HirExprKind as Expr, HirFunction, HirModule};
use crate::types::TypeCtx;

use super::model::ResourceScalar;
use super::scalar_definition::ScalarDefinitions;
use super::scalar_primitive::{I32ArithmeticPrimitive as Arith, I32ComparisonPrimitive as Cmp};

mod reduce;
use reduce::Reduction;

struct Definitions<'a> {
    types: &'a TypeCtx,
    functions: SelectedDefinitions<'a>,
    scalars: ScalarDefinitions<'a>,
}

impl<'a> Definitions<'a> {
    fn new(types: &'a TypeCtx, module: &'a HirModule) -> Self {
        let functions = SelectedDefinitions::new(module);
        let scalars = ScalarDefinitions::new(&functions, types);
        Self {
            types,
            functions,
            scalars,
        }
    }

    fn scalar(&self, expr: &HirExpr) -> Option<ResourceScalar> {
        let Expr::Call { callee, args } = &expr.kind else {
            return None;
        };
        self.scalars.operation(callee, args, expr.ty, self.types)
    }
}

#[derive(Clone, Copy)]
struct Range<'a> {
    index: &'a str,
    limit: &'a str,
}

fn variable(expr: &HirExpr) -> Option<&str> {
    let Expr::Var(name) = &ungroup(expr)?.kind else {
        return None;
    };
    Some(name.as_str())
}

struct Edit {
    function: usize,
    line: usize,
    assignment: usize,
    value: HirExpr,
}

/// 判定中は全ての定義を同じ状態で参照する。別のループの簡約結果を
/// 新たな根拠に使わず、呼び出し先の公開名や関数値も変更しない。
pub(crate) fn simplify_index_guards(types: &TypeCtx, module: &mut HirModule) {
    let definitions = OnceCell::new();
    let mut edits = Vec::new();
    for (function, f) in module.functions.iter().enumerate() {
        let HirBody::Block(block) = &f.body else {
            continue;
        };
        if f.effect != Effect::Pure || f.raw_memory_op.is_some() || f.params.is_empty() {
            continue;
        }
        for (line, statement) in block.lines.iter().enumerate().skip(1) {
            let Expr::While { cond, body } = &statement.expr.kind else {
                continue;
            };
            let Expr::Block(body) = &body.kind else {
                continue;
            };
            let Expr::Let {
                mutable: true,
                value,
                ..
            } = &block.lines[line - 1].expr.kind
            else {
                continue;
            };
            if body.lines.len() < 2
                || !matches!(value.kind, Expr::LiteralI32(n) if n >= 0)
                || f.params
                    .iter()
                    .any(|p| p.mutable || types.resolve_id(p.ty) != types.i32())
            {
                continue;
            }
            let defs = definitions.get_or_init(|| Definitions::new(types, module));
            let Some(range) = induction(defs, f, block, line, cond, body) else {
                continue;
            };
            let start = edits.len();
            let mut reduction = Reduction::new(defs, range);
            for (assignment, item) in body.lines[..body.lines.len() - 1].iter().enumerate() {
                let Expr::Set { value, .. } = &item.expr.kind else {
                    unreachable!()
                };
                let Some((value, changed)) = reduction.assignment(value) else {
                    edits.truncate(start);
                    break;
                };
                if changed {
                    edits.push(Edit {
                        function,
                        line,
                        assignment,
                        value,
                    });
                }
            }
        }
    }
    drop(definitions);
    for edit in edits {
        let HirBody::Block(block) = &mut module.functions[edit.function].body else {
            unreachable!()
        };
        let Expr::While { body, .. } = &mut block.lines[edit.line].expr.kind else {
            unreachable!()
        };
        let Expr::Block(body) = &mut body.kind else {
            unreachable!()
        };
        let Expr::Set { value, .. } = &mut body.lines[edit.assignment].expr.kind else {
            unreachable!()
        };
        **value = edit.value;
    }
}

/// 比較が成立する回では i < limit ≦ i32::MAX なので、末尾の i + 1 は
/// 折り返さない。初期値の非負性は直前の宣言で検査する。上限は不変引数とし、
/// 影になる束縛、別名の作成、途中での添字の変更を許さない。
fn induction<'a>(
    defs: &Definitions<'_>,
    function: &HirFunction,
    block: &'a HirBlock,
    line: usize,
    cond: &'a HirExpr,
    body: &HirBlock,
) -> Option<Range<'a>> {
    let cond = ungroup(cond)?;
    let Expr::Call { args, .. } = &cond.kind else {
        return None;
    };
    let [a, b] = args.as_slice() else { return None };
    let (index, limit) = match defs.scalar(cond)? {
        ResourceScalar::Comparison(Cmp::Lt) => (variable(a)?, variable(b)?),
        ResourceScalar::Comparison(Cmp::Gt) => (variable(b)?, variable(a)?),
        _ => return None,
    };
    let Expr::Let { name, .. } = &block.lines[line - 1].expr.kind else {
        return None;
    };
    if index != name
        || index == limit
        || !function.params.iter().any(|p| p.name == limit)
        || function.params.iter().any(|p| p.name == index)
        || !block.lines[..line - 1].iter().all(|stmt| {
            matches!(&stmt.expr.kind, Expr::Let { name, value, .. }
                if name != index && name != limit && matches!(value.kind, Expr::LiteralI32(_)))
        })
    {
        return None;
    }
    let (last, prefix) = body.lines.split_last()?;
    for item in prefix {
        let Expr::Set { name, .. } = &item.expr.kind else {
            return None;
        };
        if name == index || name == limit {
            return None;
        }
    }
    let Expr::Set { name, value } = &last.expr.kind else {
        return None;
    };
    let step = ungroup(value)?;
    let Expr::Call { args, .. } = &step.kind else {
        return None;
    };
    if name != index || defs.scalar(step)? != ResourceScalar::Arithmetic(Arith::Add) {
        return None;
    }
    let [current, one] = args.as_slice() else {
        return None;
    };
    if variable(current)? != index || !matches!(one.kind, Expr::LiteralI32(1)) {
        return None;
    }
    Some(Range { index, limit })
}
