extern crate alloc;

use alloc::vec::Vec;

use super::collection_slot_summary_build_state::CollectionSlotSummaryBuildState;
use super::collection_slot_summary_model::{
    CollectionSlotLifecycleReturnPath, CollectionSlotLifecycleSummaryOp,
};
use super::collection_slot_summary_return_model::CollectionSlotLifecyclePathPrecondition;

#[derive(Clone)]
pub(super) struct ReturnPathBuildState {
    pub(super) state: CollectionSlotSummaryBuildState,
    /// 呼び出しで所有者を移した場合の戻り値の射影と対応する仮引数。
    /// 再確保ではアドレスが変化するため、通常の別名とは独立に追跡する。
    pub(super) transfers: Vec<(super::model::Place, super::summary_projection::SummaryPlace)>,
    pub(super) preconditions: Vec<CollectionSlotLifecyclePathPrecondition>,
    pub(super) ops: Vec<CollectionSlotLifecycleSummaryOp>,
}

pub(super) fn push_return_path(
    out: &mut Vec<CollectionSlotLifecycleReturnPath>,
    path: CollectionSlotLifecycleReturnPath,
) {
    if !out.contains(&path) {
        out.push(path);
    }
}
