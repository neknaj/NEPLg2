# GUI font SFNT glyf outline point stream item collection path sink action drain outcome doctests

開始位置の点が曲線上にある場合は、処理件数を変えて中断と完了を区別する。
曲線上にない点を始点とする輪郭では、処理の上限が 0 でも最初の棄却理由を保持する。
各結果は元の点列を解放した後にも参照できる。

source policy coverage labels:

- path_sink_action_drain_outcome_types_ok
- path_sink_action_drain_outcome_private_projection_ok
- path_sink_action_drain_outcome_prevents_public_forged_pairing_ok
- path_sink_action_drain_outcome_start_uses_f5al_ok
- path_sink_action_drain_outcome_terminal_mapping_ok
- path_sink_action_drain_outcome_no_owner_no_fallback_no_byte_backed_traversal

## 入力の点数、処理件数、棄却理由

neplg2:test
case: glyf_collect_path_sink_outcome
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
    let glyph unwrap_ok gui_glyph_id_result 520
    let collection line glyph true
    let policy close_policy
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state_new
    let suspended unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget &collection state 0 &policy 0
    let completed unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget &collection state 0 &policy 7
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free collection
    match suspended:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome::StepBudgetExhausted partial:
            let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary_capacity &partial
            let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary_summary &partial
            let progress gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_state &summary
            assert_eq 2 gui_sfnt_simple_glyph_outline_storage_capacity_point_count &capacity
            assert_eq 1 gui_sfnt_simple_glyph_path_sink_action_apply_state_emitted_event_count &progress
        _: assert false
    match completed:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome::EndContour result:
            let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary_capacity &result
            let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary_summary &result
            let progress gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_state &summary
            assert_eq 4 gui_sfnt_simple_glyph_outline_storage_capacity_path_command_count &capacity
            assert_eq 4 gui_sfnt_simple_glyph_path_sink_action_apply_state_emitted_event_count &progress
            assert_eq 3 gui_sfnt_simple_glyph_path_sink_action_apply_state_no_action_count &progress
            assert_eq 1 gui_sfnt_simple_glyph_path_sink_action_apply_state_close_contour_count &progress
        _: assert false
    let source line glyph false
    let denied unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget &source state 0 &policy 0
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    match denied:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome::Rejected rejected:
            let payload gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_rejected_payload &rejected
            let summary gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_rejected_summary &payload
            let progress gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_state &summary
            assert_eq 1 gui_sfnt_simple_glyph_path_sink_action_apply_state_reject_count &progress
            assert_eq 0 gui_sfnt_simple_glyph_path_sink_action_apply_state_emitted_event_count &progress
            match gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_rejected_reason &payload:
                GuiSfntSimpleGlyphPathSinkRejectReason::UnsupportedOffCurveStart: unit
        _: assert false
    0
```
