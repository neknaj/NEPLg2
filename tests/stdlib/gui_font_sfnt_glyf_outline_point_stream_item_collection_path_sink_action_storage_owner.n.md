# GUI font SFNT glyf outline point stream item collection path sink action storage owner doctests

上限を超える容量で確保を試み、失敗に含まれる元の集計を取り出して上限を変更し再試行する。
中断と棄却の場合、同じ上限を適用しても領域の確保には進まない。

source policy coverage labels:

- path_sink_action_storage_owner_types_ok
- path_sink_action_storage_owner_allocates_only_end_contour_ok
- path_sink_action_storage_owner_rejected_no_owner_ok
- path_sink_action_storage_owner_step_budget_no_owner_ok
- path_sink_action_storage_owner_alloc_error_preserves_summary_ok
- path_sink_action_storage_owner_no_fallback_no_byte_backed_traversal

## 完了時だけ領域を確保する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/gui/font" as *
#import "core/result" as *
#import "core/test" as *

fn line %impure fn GuiGlyphId impure fn bool GuiSfntSimpleGlyphOutlinePointStreamItemCollection \glyph\on_curve:
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 2 2 2 4
    let limit gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &limit
    let first gui_sfnt_simple_glyph_point glyph 0 3 -2 on_curve false
    let second gui_sfnt_simple_glyph_point glyph 1 8 4 true true
    let prefix unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item first
    unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push prefix gui_sfnt_simple_glyph_outline_point_stream_item second

fn close_policy %fn void GuiSfntSimpleGlyphPathSinkPolicy \void:
    gui_sfnt_simple_glyph_path_sink_policy GuiSfntSimpleGlyphPathOffCurveStartPolicy::RejectUnsupported GuiSfntSimpleGlyphPathClosurePolicy::EmitCloseAfterFinalEvent

fn main %impure fn void i32 \void:
    let glyph unwrap_ok gui_glyph_id_result 521
    let collection line glyph true
    let policy close_policy
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state_new
    let suspended unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget &collection state 0 &policy 0
    let finished unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget &collection state 0 &policy 7
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free collection
    let source line glyph false
    let denied unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget &source state 0 &policy 0
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    let small gui_sfnt_simple_glyph_outline_storage_limit 1 1 2 4
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_outcome_alloc_storage_owner suspended &small:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal::StepBudgetExhausted partial:
            let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary_capacity &partial
            assert_eq 2 gui_sfnt_simple_glyph_outline_storage_capacity_point_count &capacity
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal::Allocated unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner_storage unexpected
            assert false
        _: assert false
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_outcome_alloc_storage_owner denied &small:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal::Rejected rejected:
            let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_rejected_capacity &rejected
            assert_eq 2 gui_sfnt_simple_glyph_outline_storage_capacity_point_count &capacity
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal::Allocated unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner_storage unexpected
            assert false
        _: assert false
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_outcome_alloc_storage_owner finished &small
    let cause gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_alloc_error_alloc_error &failure
    match gui_sfnt_simple_glyph_outline_storage_alloc_error_kind &cause:
        GuiSfntSimpleGlyphOutlineStorageAllocErrorKind::CapacityRejected: unit
        _: assert false
    let saved gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_alloc_error_summary &failure
    let exact gui_sfnt_simple_glyph_outline_storage_limit 1 2 2 4
    let retry GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome::EndContour saved
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_outcome_alloc_storage_owner retry &exact:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal::Allocated owner:
            let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner_storage_capacity &owner
            let storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner_storage owner
            assert_eq 4 gui_sfnt_simple_glyph_outline_storage_capacity_path_command_count &capacity
            assert_eq 0 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &storage
            gui_sfnt_simple_glyph_outline_storage_free storage
        _: assert false
    0
```
