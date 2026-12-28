//! 初期化範囲の再検査
//! 同一の呼び出しの検査中に限り、同じ関数を同じ仮引数上の条件で
//! 検査した結果を再利用する。型と各要約の参照はこの間固定される。

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::{InitializedRawByteRange, ProvenRanges};

// 完了順に 1 ビットずつ割り当て、間接的に参照した検査も含める。
type Dependencies = u16;
const MAX_CHECKS: usize = Dependencies::BITS as usize;

#[derive(Default)]
pub(in crate::resource) struct ProofStack(RefCell<ProofState>);

#[derive(Default)]
struct ProofState {
    active: Vec<Frame>,
    completed: Vec<Completed>,
    rejected: bool,
}

#[derive(Debug)]
struct Frame {
    name: String,
    dependencies: Dependencies,
}

struct Completed {
    name: String,
    dependencies: Dependencies,
    assumptions: Vec<InitializedRawByteRange>,
    answer: ProvenRanges,
}

impl ProofState {
    fn lookup(
        &self, name: &str, assumptions: &[InitializedRawByteRange],
    ) -> Option<(Dependencies, ProvenRanges)> {
        // 再帰を形成し得るのは、再利用する検査の経路上にある呼び出しだけである。
        // 完了済みの別の枝で検査した同名関数は、この判定に含めない。
        self.completed.iter().enumerate().find_map(|(index, entry)| {
            if entry.name != name || entry.answer.ranges.is_empty()
                || entry.assumptions.as_slice() != assumptions
            {
                return None;
            }
            let cyclic = self.completed[..index].iter().enumerate().any(|(i, child)| {
                entry.dependencies & (1 << i) != 0
                    && self.active.iter().any(|frame| frame.name == child.name)
            });
            (!cyclic).then(|| (entry.dependencies | (1 << index), entry.answer.clone()))
        })
    }
}

impl ProofStack {
    /// 再帰または検査回数の上限を超えた場合、呼び出しの連鎖全体で
    /// 追加の保証を破棄する。再利用した結果は検査回数に算入しない。
    pub(super) fn evaluate(
        &self,
        name: &str,
        assumptions: &[InitializedRawByteRange],
        check: impl FnOnce() -> ProvenRanges,
    ) -> ProvenRanges {
        {
            let mut state = self.0.borrow_mut();
            if state.rejected || state.active.iter().any(|prior| prior.name == name) {
                state.rejected = true;
                return ProvenRanges::default();
            }
            if let Some((dependencies, answer)) = state.lookup(name, assumptions) {
                if let Some(parent) = state.active.last_mut() {
                    parent.dependencies |= dependencies;
                }
                return answer;
            }
            if state.active.len() + state.completed.len() >= MAX_CHECKS {
                state.rejected = true;
                return ProvenRanges::default();
            }
            state.active.push(Frame { name: String::from(name), dependencies: 0 });
        }
        let result = check();
        let mut state = self.0.borrow_mut();
        let Frame { name, dependencies } = state.active.pop().expect("active prefix proof");
        let rejected = state.rejected;
        if state.active.is_empty() {
            state.completed.clear();
            state.rejected = false;
        } else if !rejected {
            let index = state.completed.len();
            if let Some(parent) = state.active.last_mut() {
                parent.dependencies |= dependencies | (1 << index);
            }
            // 保証のない呼び出しも完了順と検査回数に含める。
            state.completed.push(Completed {
                name,
                dependencies,
                assumptions: if result.ranges.is_empty() { Vec::new() } else { assumptions.to_vec() },
                answer: result.clone(),
            });
        }
        if rejected { ProvenRanges::default() } else { result }
    }
}
