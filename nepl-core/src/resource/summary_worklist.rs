extern crate alloc;

use alloc::borrow::Cow;
use alloc::collections::{BinaryHeap, VecDeque};
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Reverse;

use super::model::ResourceModule;
#[cfg(test)]
use super::summary_dependency::build_function_summary_dependents;
use super::summary_dependency::ResourceSummaryDependencyGraph;
#[cfg(test)]
use super::summary_worklist_order::initial_summary_order;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SummaryLimit {
    pub(super) function_index: usize,
    pub(super) recomputations: usize,
}

/// 呼び出し先の解析結果が変化したときに、呼び出し元を再計算する。
///
/// 各検査は同じモジュールから得た逆辺を借用する。テストでは逆辺と処理順を
/// 独立に構築した場合と照合する。
pub(super) struct SummaryWorklist<'a> {
    dependents: Cow<'a, [Vec<usize>]>,
    pending: VecDeque<usize>,
    replay_order: Option<ReplayOrder>,
    queued: Vec<bool>,
    relevant: Vec<bool>,
    recomputed: Vec<bool>,
    max_recomputations: usize,
    recomputations: usize,
}

/// 所有権の要約では、入力の領域が関数の引数に由来する場合と由来が定まらない場合で、
/// 呼び出し先から得た射影の扱いが異なる。相互再帰の各辺に古い値が残ると、
/// 通知の到着順によってそれらを交互に伝搬し続ける。初回と同じ依存順で再計算し、
/// 先に確定できる呼び出し先の変更を呼び出し元へまとめて反映する。
struct ReplayOrder {
    rank: Vec<usize>,
    pending: BinaryHeap<Reverse<(usize, usize)>>,
}

impl<'a> SummaryWorklist<'a> {
    #[cfg(test)]
    pub(super) fn new_filtered(module: &ResourceModule, relevant: Vec<bool>) -> Self {
        Self::new_filtered_with_initial_skips(module, relevant, vec![false; module.functions.len()])
    }

    #[cfg(test)]
    pub(super) fn new_filtered_with_initial_skips(
        module: &ResourceModule,
        relevant: Vec<bool>,
        initially_skipped: Vec<bool>,
    ) -> Self {
        let dependents = build_function_summary_dependents(module);
        let initial_order = initial_summary_order(module);
        Self::new_filtered_with_graph_and_initial_skips(
            module,
            relevant,
            initially_skipped,
            Cow::Owned(dependents),
            &initial_order,
        )
    }

    pub(super) fn new_filtered_with_dependency_graph(
        module: &ResourceModule,
        relevant: Vec<bool>,
        graph: &'a ResourceSummaryDependencyGraph,
    ) -> Self {
        Self::new_filtered_with_graph_and_initial_skips(
            module,
            relevant,
            vec![false; module.functions.len()],
            Cow::Borrowed(graph.dependents()),
            graph.initial_order(),
        )
    }

    pub(super) fn new_filtered_with_dependency_edges(
        module: &ResourceModule,
        relevant: Vec<bool>,
        dependents: &'a [Vec<usize>],
        initial_order: &[usize],
    ) -> Self {
        Self::new_filtered_with_graph_and_initial_skips(
            module,
            relevant,
            vec![false; module.functions.len()],
            Cow::Borrowed(dependents),
            initial_order,
        )
    }

    /// 共有済みの依存辺 view と初期 skip 情報から worklist を作る。
    ///
    /// Resource summary cache から安全に replay できた関数は `initially_skipped` で
    /// 最初の worklist 投入を省く。ただし、その後に依存先 summary が変わって
    /// `notify_changed` で再投入された場合は通常の再計算対象になる。caller が
    /// summary kind ごとの依存辺 view を渡せるため、summary が実際には読まない
    /// function value や facade を固定点探索と dependency closure hash から外せる。
    pub(super) fn new_filtered_with_dependency_edges_and_initial_skips(
        module: &ResourceModule,
        relevant: Vec<bool>,
        initially_skipped: Vec<bool>,
        dependents: &'a [Vec<usize>],
        initial_order: &[usize],
    ) -> Self {
        Self::new_filtered_with_graph_and_initial_skips(
            module,
            relevant,
            initially_skipped,
            Cow::Borrowed(dependents),
            initial_order,
        )
    }

    fn new_filtered_with_graph_and_initial_skips(
        module: &ResourceModule,
        relevant: Vec<bool>,
        initially_skipped: Vec<bool>,
        dependents: Cow<'a, [Vec<usize>]>,
        initial_order: &[usize],
    ) -> Self {
        debug_assert_eq!(relevant.len(), module.functions.len());
        debug_assert_eq!(initially_skipped.len(), module.functions.len());
        debug_assert_eq!(dependents.len(), module.functions.len());
        let mut pending = VecDeque::new();
        let mut queued = vec![false; module.functions.len()];
        for &index in initial_order {
            if relevant[index] && !initially_skipped[index] {
                pending.push_back(index);
                queued[index] = true;
            }
        }
        let relevant_function_count = relevant.iter().filter(|is_relevant| **is_relevant).count();
        let max_recomputations = module
            .functions
            .len()
            .max(relevant_function_count)
            .saturating_mul(relevant_function_count.saturating_add(1));
        Self {
            dependents,
            pending,
            replay_order: None,
            queued,
            relevant,
            recomputed: vec![false; module.functions.len()],
            max_recomputations,
            recomputations: 0,
        }
    }

    /// 関数ごとに複数の情報を段階的に更新する解析では、更新のたびに
    /// 依存する関数を再検査する余地を確保する。実際の再投入は変更時に限る。
    pub(super) fn reserve_propagation(&mut self, updates: impl Fn(usize) -> usize) {
        let mut visits = self.pending.len();
        for (index, dependents) in self.dependents.iter().enumerate() {
            if self.relevant[index] {
                let count = dependents.iter().filter(|&&caller| self.relevant[caller]).count();
                visits = visits.saturating_add(count.saturating_mul(updates(index)));
            }
        }
        self.max_recomputations = self.max_recomputations.max(visits);
    }

    pub(super) fn prioritize_replays(&mut self, initial_order: &[usize]) {
        debug_assert_eq!(self.recomputations, 0);
        let mut rank = vec![0; self.relevant.len()];
        for (position, &index) in initial_order.iter().enumerate() {
            rank[index] = position;
        }
        self.replay_order = Some(ReplayOrder {
            rank,
            pending: BinaryHeap::new(),
        });
    }

    pub(super) fn try_pop(&mut self) -> Result<Option<usize>, SummaryLimit> {
        let pending = self.pending.front().copied().or_else(|| {
            let order = self.replay_order.as_ref()?;
            order.pending.peek().map(|Reverse((_, index))| *index)
        });
        let Some(index) = pending else {
            return Ok(None);
        };
        if self.recomputations >= self.max_recomputations {
            return Err(SummaryLimit {
                function_index: index,
                recomputations: self.recomputations,
            });
        }
        if self.pending.pop_front().is_none() {
            if let Some(order) = &mut self.replay_order {
                order.pending.pop();
            }
        }
        self.queued[index] = false;
        self.recomputed[index] = true;
        self.recomputations += 1;
        Ok(Some(index))
    }

    pub(super) fn notify_changed(&mut self, function_index: usize) {
        for dependent in &self.dependents[function_index] {
            if self.relevant[*dependent] && !self.queued[*dependent] {
                if let Some(order) = &mut self.replay_order {
                    order
                        .pending
                        .push(Reverse((order.rank[*dependent], *dependent)));
                } else {
                    self.pending.push_back(*dependent);
                }
                self.queued[*dependent] = true;
            }
        }
    }

    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    pub(super) fn relevant_count(&self) -> usize {
        self.relevant.iter().filter(|&&relevant| relevant).count()
    }

    pub(super) fn recomputations(&self) -> usize {
        self.recomputations
    }

    #[cfg(test)]
    pub(super) fn set_max_recomputations_for_test(&mut self, max_recomputations: usize) {
        self.max_recomputations = max_recomputations;
    }

    pub(super) fn unrecomputed_initial_skips(&self, initially_skipped: &[bool]) -> Vec<bool> {
        debug_assert_eq!(initially_skipped.len(), self.recomputed.len());
        initially_skipped
            .iter()
            .zip(self.recomputed.iter())
            .map(|(was_initially_skipped, was_recomputed)| {
                *was_initially_skipped && !*was_recomputed
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "summary_worklist_tests.rs"]
mod tests;
