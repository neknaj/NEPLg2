extern crate alloc;

use alloc::vec::Vec;

use super::super::initialized::op_can_run_on_merged_path_state;
use super::super::initialized_path_state::ResourceCheckState;
use super::super::initialized_path_state_merge::merge_resource_check_states;
use super::super::model::{Place, ResourceMatchArm, ResourceOp};

/// ループには全経路で成立する不変条件だけを渡す。直線部分の式や代入では、
/// 通常の検査器が経路数の上限を保って各経路の値を更新する。
pub(super) fn preserve_ranges(paths: &[ResourceCheckState], op: &ResourceOp) -> bool {
    !matches!(op, ResourceOp::Loop { .. })
        && !op_can_run_on_merged_path_state(op, paths)
        && paths.windows(2).any(|pair| {
            pair[0].cells.initialized_raw_byte_ranges()
                != pair[1].cells.initialized_raw_byte_ranges()
        })
}

/// 同じ列挙子を返す複数の経路では、共通の範囲だけを初期化済みとする。
/// 列挙子が未確定の経路は、その経路から到達可能なすべての腕に含める。
pub(super) fn enter_arm(
    paths: &[ResourceCheckState],
    scrutinee: &Place,
    arm: &ResourceMatchArm,
) -> Option<ResourceCheckState> {
    let mut matching = paths.iter().filter(|path| {
        path.variant_initializations
            .match_arm_reachable(scrutinee, &arm.pattern)
    });
    let first = matching.next()?;
    let Some(second) = matching.next() else {
        return Some(first.clone());
    };
    let mut group = Vec::with_capacity(paths.len());
    group.push(first);
    group.push(second);
    group.extend(matching);
    Some(merge_resource_check_states(&group))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::cell_state_raw_range::InitializedRawRangeUnit;
    use crate::resource::collection_slot_state_table::CollectionSlotStateTable;
    use crate::resource::model::ResourceMatchPattern;
    use crate::span::Span;
    use crate::types::TypeCtx;

    #[test]
    fn an_arm_requires_its_range_on_every_reachable_path() {
        let ty = TypeCtx::new().i32();
        let result = Place::local("result".into(), ty);
        let data = Place::local("data".into(), ty);
        let arm = |pattern| ResourceMatchArm {
            pattern,
            bind_local: None,
            bind_source_name: None,
            bind_mode: None,
            ops: Vec::new(),
            value: data.clone(),
            span: Span::dummy(),
        };
        let ok = arm(ResourceMatchPattern::Variant("Result::Ok".into()));
        let any = arm(ResourceMatchPattern::Wildcard);
        let path = |tag: Option<&str>, written: bool| {
            let mut state = ResourceCheckState::new(
                Default::default(),
                CollectionSlotStateTable::new(),
                Default::default(),
                Default::default(),
                Default::default(),
                Default::default(),
            );
            if let Some(tag) = tag {
                state.variant_initializations.record_concrete_variant(&result, tag);
            }
            if written {
                state.cells.add_initialized_raw_byte_range(
                    &data,
                    &Place::i32_constant(4, ty),
                    InitializedRawRangeUnit::Bytes,
                    ty,
                );
            }
            state
        };
        let paths = [path(Some("Ok"), true), path(Some("Err"), false)];
        let ranges = |paths: &[ResourceCheckState], arm: &ResourceMatchArm| {
            enter_arm(paths, &result, arm)
                .map(|state| state.cells.initialized_raw_byte_ranges().len())
        };
        assert_eq!(ranges(&paths, &ok), Some(1));
        assert_eq!(ranges(&paths, &any), Some(0));
        assert_eq!(ranges(&paths[1..], &ok), None);
        for tag in [Some("Ok"), None] {
            let paths = [path(Some("Ok"), true), path(tag, false)];
            assert_eq!(ranges(&paths, &ok), Some(0));
        }
    }
}
