//! 線形メモリの末尾に生成する集成型の一時領域。
//! 生存する値を次の反復の先頭に詰め、先行する領域はそのまま残す。

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use wasm_encoder::{BlockType, Instruction, MemArg, ValType};

use super::{emit_copy_linear_bytes, emit_inline_alloc, LocalMap};

const HEAP: MemArg = MemArg {
    offset: 0,
    align: 2,
    memory_index: 0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Allocation {
    Heap(Option<u32>),
    Scoped { entry: bool },
    Runtime(super::runtime_frame::Runtime),
}

#[derive(Debug, Default)]
pub(super) struct LoopScopes {
    enabled: bool,
    active: Vec<Loop>,
}

#[derive(Debug)]
struct Loop {
    base: u32,
    assigned: BTreeMap<u32, u32>,
}

fn save(locals: &mut LocalMap, insts: &mut Vec<Instruction<'static>>) -> u32 {
    use Instruction::*;
    let base = locals.alloc_temp(ValType::I32);
    insts.extend([I32Const(0), I32Load(HEAP), LocalSet(base)]);
    base
}

pub(super) fn restore(base: u32, size: u32, insts: &mut Vec<Instruction<'static>>) {
    use Instruction::*;
    insts.extend([I32Const(0), LocalGet(base)]);
    if size != 0 {
        insts.extend([I32Const(size as i32), I32Add]);
    }
    insts.push(I32Store(HEAP));
}

impl LocalMap {
    pub(super) fn begin_allocations(
        &mut self,
        allocation: Allocation,
        insts: &mut Vec<Instruction<'static>>,
    ) -> Option<u32> {
        match allocation {
            Allocation::Heap(index) => {
                self.set_alloc_helper_idx(index);
                None
            }
            Allocation::Runtime(runtime) => {
                self.set_alloc_helper_idx(Some(runtime.alloc));
                self.frame = Some(Default::default());
                None
            }
            Allocation::Scoped { entry } => {
                self.loops.enabled = true;
                entry.then(|| save(self, insts))
            }
        }
    }

    pub(super) fn begin_iteration(&mut self, insts: &mut Vec<Instruction<'static>>) {
        if self.loops.enabled {
            let base = save(self, insts);
            self.loops.active.push(Loop {
                base,
                assigned: BTreeMap::new(),
            });
        }
    }

    pub(super) fn tracking_iteration(&self) -> bool {
        !self.loops.active.is_empty()
    }

    pub(super) fn track_assignment(&mut self, idx: u32, size: usize) {
        for scope in &mut self.loops.active {
            // 基点を格納するローカルより先に宣言された変数だけが、
            // ループの外で参照される。入れ子では各階層を個別に調べる。
            if idx < scope.base {
                scope
                    .assigned
                    .insert(idx, u32::try_from(size).unwrap_or(u32::MAX));
            }
        }
    }

    pub(super) fn end_iteration(&mut self, insts: &mut Vec<Instruction<'static>>) {
        use Instruction::*;
        let Some(scope) = self.loops.active.pop() else {
            return;
        };
        let base = scope.base;
        let aligned = |size: u32| size.max(1).checked_add(3).map(|n| n & !3);
        let Some(total) = scope
            .assigned
            .values()
            .try_fold(0u32, |n, &size| n.checked_add(aligned(size)?))
        else {
            return;
        };
        if total > i32::MAX as u32 {
            return;
        }
        match scope.assigned.len() {
            0 => restore(base, 0, insts),
            1 => {
                let (&idx, &size) = scope.assigned.first_key_value().unwrap();
                // 以前の反復や外側のスコープから借りた位置は上書きしない。
                insts.extend([LocalGet(idx), LocalGet(base), I32GeU, If(BlockType::Empty)]);
                emit_copy_linear_bytes(base, 0, idx, 0, size as i32, insts);
                insts.extend([LocalGet(base), LocalSet(idx)]);
                restore(base, total, insts);
                insts.push(Else);
                restore(base, 0, insts);
                insts.push(End);
            }
            _ => {
                // 入れ替えや同一値の代入を保持するため、全変数を一時退避してから
                // まとめて移す。memory.copy は領域が重なる場合にも使用できる。
                let saved = self.alloc_temp(ValType::I32);
                emit_inline_alloc(self, insts, total);
                insts.push(LocalSet(saved));
                let mut offset = 0;
                for (idx, size) in scope.assigned {
                    emit_copy_linear_bytes(saved, offset, idx, 0, size as i32, insts);
                    insts.extend([LocalGet(base), I32Const(offset), I32Add, LocalSet(idx)]);
                    offset += aligned(size).unwrap() as i32;
                }
                emit_copy_linear_bytes(base, 0, saved, 0, total as i32, insts);
                restore(base, total, insts);
            }
        }
    }
}
