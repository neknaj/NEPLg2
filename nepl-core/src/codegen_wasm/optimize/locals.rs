//! 隣接する局所変数の書き戻しと読み出しを統合し、未読の変数を除く。

use alloc::{vec, vec::Vec};
use wasm_encoder::{Instruction, ValType};

pub(super) fn simplify(
    params: u32,
    decls: &mut Vec<(u32, ValType)>,
    body: &mut Vec<Instruction<'static>>,
) {
    use Instruction::{Drop, LocalGet, LocalSet, LocalTee};

    if decls.is_empty()
        && (params == 0
            || !body
                .iter()
                .any(|op| matches!(op, LocalSet(_) | LocalTee(_))))
    {
        return;
    }
    let count = params + decls.iter().map(|d| d.0).sum::<u32>();
    // 隣接する set と get の間には分岐先がない。これ以外の get はループの
    // 次の反復や合流先での参照も含め、命令の前後関係にかかわらず保持する。
    let mut indices = vec![None; count as usize];
    let mut pairs = false;
    for (pos, op) in body.iter().enumerate() {
        match *op {
            LocalGet(i) | LocalSet(i) | LocalTee(i) if i >= count => return,
            LocalGet(i) if pos > 0 && matches!(body[pos - 1], LocalSet(j) if i == j) => {
                pairs = true;
            }
            LocalGet(i) => indices[i as usize] = Some(i),
            _ => {}
        }
    }
    if pairs {
        body.dedup_by(|right, left| match (&*left, &*right) {
            (LocalSet(i), LocalGet(j)) if i == j => {
                *left = LocalTee(*i);
                true
            }
            _ => false,
        });
    }

    // 引数の番号を保ち、残る局所変数を宣言順に詰めて同じ型の連続区間をまとめる。
    let mut next = params;
    let mut first = params as usize;
    let mut groups: usize = 0;
    for pos in 0..decls.len() {
        let (len, ty) = decls[pos];
        let end = first + len as usize;
        let base = next;
        for index in indices[first..end].iter_mut().flatten() {
            *index = next;
            next += 1;
        }
        first = end;
        let kept = next - base;
        if kept == 0 {
            continue;
        }
        if groups > 0 && decls[groups - 1].1 == ty {
            decls[groups - 1].0 += kept;
        } else {
            decls[groups] = (kept, ty);
            groups += 1;
        }
    }
    decls.truncate(groups);

    // set は値を消費し、tee はスタックに残す。どちらも値を生成した式は保持する。
    body.retain_mut(|op| {
        if let LocalGet(i) | LocalSet(i) | LocalTee(i) = op {
            if let Some(index) = indices[*i as usize] {
                *i = index;
            } else if matches!(op, LocalTee(_)) {
                return false;
            } else {
                debug_assert!(matches!(op, LocalSet(_)));
                *op = Drop;
            }
        }
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use wasm_encoder::{BlockType, Instruction::*, ValType::*};

    #[test]
    fn unread_writes_preserve_evaluation_order_and_stack_effects() {
        let mut decls = vec![(1, I32)];
        let mut body = vec![
            Call(3),
            LocalSet(0),
            Call(4),
            LocalTee(0),
            Drop,
            Call(5),
            LocalSet(0),
            LocalGet(0),
        ];
        simplify(0, &mut decls, &mut body);
        assert!(decls.is_empty());
        assert!(matches!(
            body.as_slice(),
            [Call(3), Drop, Call(4), Drop, Call(5)]
        ));
    }

    #[test]
    fn loop_back_edge_reads_the_previous_iteration() {
        let mut decls = vec![(2, I32)];
        let mut body = vec![
            Loop(BlockType::Empty),
            LocalGet(1),
            I32Const(1),
            I32Add,
            LocalSet(1),
            LocalGet(1),
            BrIf(0),
            End,
        ];
        simplify(0, &mut decls, &mut body);
        assert_eq!(decls, [(1, I32)]);
        assert!(matches!(
            body.as_slice(),
            [
                Loop(_),
                LocalGet(0),
                I32Const(1),
                I32Add,
                LocalTee(0),
                BrIf(0),
                End
            ]
        ));
    }

    #[test]
    fn both_assignments_reach_the_join() {
        let mut decls = vec![(2, I32)];
        let mut body = vec![
            LocalGet(0),
            If(BlockType::Empty),
            I32Const(3),
            LocalSet(2),
            Else,
            I32Const(7),
            LocalSet(2),
            LocalGet(2),
            Drop,
            End,
            LocalGet(2),
        ];
        simplify(1, &mut decls, &mut body);
        assert_eq!(decls, [(1, I32)]);
        assert!(matches!(
            body.as_slice(),
            [
                LocalGet(0),
                If(_),
                I32Const(3),
                LocalSet(1),
                Else,
                I32Const(7),
                LocalTee(1),
                Drop,
                End,
                LocalGet(1)
            ]
        ));
    }

    #[test]
    fn parameters_keep_their_indices_and_default_initialized_locals_keep_their_types() {
        let mut decls = vec![(2, I32), (1, I64), (2, I32), (1, F64)];
        let mut body = vec![
            LocalGet(1),
            LocalSet(3),
            I32Const(8),
            LocalTee(0),
            Drop,
            LocalGet(3),
            LocalGet(6),
            I32Add,
            LocalGet(7),
            Drop,
        ];
        simplify(2, &mut decls, &mut body);
        assert_eq!(decls, [(2, I32), (1, F64)]);
        assert!(matches!(
            body.as_slice(),
            [
                LocalGet(1),
                LocalSet(2),
                I32Const(8),
                Drop,
                LocalGet(2),
                LocalGet(3),
                I32Add,
                LocalGet(4),
                Drop
            ]
        ));
    }

    #[test]
    fn parameter_writes_without_local_declarations() {
        let mut decls = Vec::new();
        let mut body = vec![LocalGet(1), LocalSet(0), LocalGet(0), LocalGet(1), I32Add];
        simplify(2, &mut decls, &mut body);
        assert!(decls.is_empty());
        assert!(matches!(
            body.as_slice(),
            [LocalGet(1), LocalGet(1), I32Add]
        ));
    }

    #[test]
    fn an_invalid_local_index_cannot_disappear() {
        let mut decls = vec![(1, I32)];
        let mut body = vec![I32Const(1), LocalSet(1), LocalGet(1)];
        simplify(0, &mut decls, &mut body);
        assert_eq!(decls, [(1, I32)]);
        assert!(matches!(
            body.as_slice(),
            [I32Const(1), LocalSet(1), LocalGet(1)]
        ));
    }
}
