//! コード生成時に関数単位で再利用できる入力を判定する。

use super::{HirBlock, HirBody, HirExpr, HirExprKind, HirFunction, HirLine, HirMatchArm, HirParam};
use alloc::vec::Vec;

impl HirFunction {
    /// 型表、文字列、関数の索引など、モジュール側の入力は呼び出し側で照合する。
    /// 浮動小数点リテラルは生成する即値のビット列で比較する。
    pub(crate) fn same_codegen_input(&self, previous: &Self) -> bool {
        let Self {
            doc,
            name,
            origin_name,
            raw_memory_op,
            func_ty,
            params,
            result,
            effect,
            body,
            span,
        } = self;
        if func_ty != &previous.func_ty
            || result != &previous.result
            || effect != &previous.effect
            || raw_memory_op != &previous.raw_memory_op
            || span != &previous.span
            || name != &previous.name
            || origin_name != &previous.origin_name
            || doc != &previous.doc
            || params.len() != previous.params.len()
        {
            return false;
        }
        for (HirParam { name, ty, mutable }, old) in params.iter().zip(&previous.params) {
            if ty != &old.ty || mutable != &old.mutable || name != &old.name {
                return false;
            }
        }
        match (body, &previous.body) {
            (HirBody::Block(a), HirBody::Block(b)) => same_block(a, b),
            (HirBody::Wasm(a), HirBody::Wasm(b)) => a == b,
            (HirBody::LlvmIr(a), HirBody::LlvmIr(b)) => a == b,
            _ => false,
        }
    }
}

type Pending<'a> = Vec<(&'a HirExpr, &'a HirExpr)>;

fn same_block_header(a: &HirBlock, b: &HirBlock) -> bool {
    let HirBlock { lines, ty, span } = a;
    ty == &b.ty && span == &b.span && lines.len() == b.lines.len()
}

fn same_block(a: &HirBlock, b: &HirBlock) -> bool {
    if !same_block_header(a, b) {
        return false;
    }
    // 最上位は一行ずつ照合し、入れ子だけに共通の作業領域を使う。
    let mut pending = Vec::new();
    for (HirLine { expr, drop_result }, old) in a.lines.iter().zip(&b.lines) {
        if drop_result != &old.drop_result || !same_node(expr, &old.expr, &mut pending) {
            return false;
        }
        while let Some((expr, old)) = pending.pop() {
            if !same_node(expr, old, &mut pending) {
                return false;
            }
        }
    }
    true
}

fn pair_args<'a>(a: &'a [HirExpr], b: &'a [HirExpr], pending: &mut Pending<'a>) -> bool {
    if a.len() != b.len() {
        return false;
    }
    pending.extend(a.iter().zip(b).rev());
    true
}

fn same_node<'a>(a: &'a HirExpr, b: &'a HirExpr, pending: &mut Pending<'a>) -> bool {
    use HirExprKind::*;
    let HirExpr { kind, ty, span } = a;
    if ty != &b.ty || span != &b.span {
        return false;
    }
    let old = &b.kind;
    match kind {
        LiteralF32(value) => matches!(old, LiteralF32(other) if value.to_bits() == other.to_bits()),
        LiteralI32(_)
        | LiteralI64(_)
        | LiteralBool(_)
        | LiteralStr(_)
        | Unit
        | Var(_)
        | FnValue(_)
        | MemoizedFunctionValue(_)
        | Drop { name: _ } => kind == old,
        Call { callee, args } => {
            let Call {
                callee: prev,
                args: prior,
            } = old
            else {
                return false;
            };
            callee == prev && pair_args(args, prior, pending)
        }
        CallIndirect {
            callee,
            params,
            result,
            effect,
            args,
        } => {
            let CallIndirect {
                callee: old_callee,
                params: old_params,
                result: old_result,
                effect: old_effect,
                args: old_args,
            } = old
            else {
                return false;
            };
            if params != old_params
                || result != old_result
                || effect != old_effect
                || !pair_args(args, old_args, pending)
            {
                return false;
            }
            pending.push((callee, old_callee));
            true
        }
        If {
            cond,
            then_branch,
            else_branch,
        } => {
            let If {
                cond: test,
                then_branch: yes,
                else_branch: no,
            } = old
            else {
                return false;
            };
            pending.push((else_branch, no));
            pending.push((then_branch, yes));
            pending.push((cond, test));
            true
        }
        While { cond, body } => {
            let While {
                cond: test,
                body: prior,
            } = old
            else {
                return false;
            };
            pending.push((body, prior));
            pending.push((cond, test));
            true
        }
        Match { scrutinee, arms } => {
            let Match {
                scrutinee: value,
                arms: prior,
            } = old
            else {
                return false;
            };
            if arms.len() != prior.len() {
                return false;
            }
            for (arm, other) in arms.iter().zip(prior).rev() {
                let HirMatchArm {
                    pattern,
                    bind_local,
                    bind_ty,
                    bind_mode,
                    body,
                } = arm;
                if pattern != &other.pattern
                    || bind_local != &other.bind_local
                    || bind_ty != &other.bind_ty
                    || bind_mode != &other.bind_mode
                {
                    return false;
                }
                pending.push((body, &other.body));
            }
            pending.push((scrutinee, value));
            true
        }
        EnumConstruct {
            name,
            variant,
            type_args,
            payload,
        } => {
            let EnumConstruct {
                name: old_name,
                variant: old_variant,
                type_args: old_types,
                payload: old_payload,
            } = old
            else {
                return false;
            };
            if name != old_name || variant != old_variant || type_args != old_types {
                return false;
            }
            match (payload, old_payload) {
                (Some(expr), Some(other)) => {
                    pending.push((expr, other));
                    true
                }
                (None, None) => true,
                _ => false,
            }
        }
        StructConstruct {
            name,
            type_args,
            fields,
        } => {
            let StructConstruct {
                name: label,
                type_args: types,
                fields: prior,
            } = old
            else {
                return false;
            };
            name == label && type_args == types && pair_args(fields, prior, pending)
        }
        TupleConstruct { items } => {
            let TupleConstruct { items: prior } = old else {
                return false;
            };
            pair_args(items, prior, pending)
        }
        Block(block) => {
            let Block(prior) = old else { return false };
            if !same_block_header(block, prior) {
                return false;
            }
            for (line, other) in block.lines.iter().zip(&prior.lines).rev() {
                if line.drop_result != other.drop_result {
                    return false;
                }
                pending.push((&line.expr, &other.expr));
            }
            true
        }
        Let {
            name,
            mutable,
            value,
        } => {
            let Let {
                name: label,
                mutable: flag,
                value: prior,
            } = old
            else {
                return false;
            };
            pending.push((value, prior));
            name == label && mutable == flag
        }
        Set { name, value } => {
            let Set {
                name: label,
                value: prior,
            } = old
            else {
                return false;
            };
            pending.push((value, prior));
            name == label
        }
        Intrinsic {
            name,
            type_args,
            args,
        } => {
            let Intrinsic {
                name: label,
                type_args: types,
                args: prior,
            } = old
            else {
                return false;
            };
            name == label && type_args == types && pair_args(args, prior, pending)
        }
        AddrOf(value) => {
            let AddrOf(prior) = old else { return false };
            pending.push((value, prior));
            true
        }
        Deref(value) => {
            let Deref(prior) = old else { return false };
            pending.push((value, prior));
            true
        }
    }
}
