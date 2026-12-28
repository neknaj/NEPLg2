# GUI font SFNT glyf outline point stream item collection path sink action start consumer doctests

開始位置には点列の字形と指定された輪郭番号を用いる。単独の点を含む輪郭では、
線分を生成しない理由を保持したまま最初の処理を 1 件として集計する。

source policy coverage labels:

- path_sink_action_start_item_capacity_glyph_authority_ok
- path_sink_action_start_item_step_item_ok
- path_sink_action_start_consumer_item_uses_f5ai_ok
- path_sink_action_start_consume_once_uses_f5aj_ok
- path_sink_action_start_consume_summary_uses_summary_projection_ok
- path_sink_action_start_consumer_error_propagates_ok
- path_sink_action_start_consumer_no_vec_no_fallback_no_byte_backed_traversal

## 輪郭番号の範囲と始点の種別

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

fn single %impure fn GuiGlyphId GuiSfntSimpleGlyphOutlinePointStreamItemCollection \glyph:
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 1 1 1 2
    let limit gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 1
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &limit
    let point gui_sfnt_simple_glyph_point glyph 0 5 -7 true true
    unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item point

fn close_policy %fn void GuiSfntSimpleGlyphPathSinkPolicy \void:
    gui_sfnt_simple_glyph_path_sink_policy GuiSfntSimpleGlyphPathOffCurveStartPolicy::RejectUnsupported GuiSfntSimpleGlyphPathClosurePolicy::EmitCloseAfterFinalEvent

fn main %impure fn void i32 \void:
    let glyph unwrap_ok gui_glyph_id_result 518
    let collection single glyph
    let policy close_policy
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state_new
    let negative unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_item &collection -1 &policy
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step_error_kind &negative:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepErrorKind::ContourSpanFailed: unit
        _: assert false
    let past unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_once &collection state 1 &policy
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step_error_kind &past:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepErrorKind::ContourSpanFailed: unit
        _: assert false
    let first unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_item &collection 0 &policy
    let step gui_sfnt_simple_glyph_path_sink_action_step_item_step &first
    let cursor gui_sfnt_simple_glyph_path_sink_action_step_cursor &step
    let contour gui_sfnt_simple_glyph_path_sink_action_cursor_contour_cursor &cursor
    assert_eq 0 gui_sfnt_simple_glyph_path_contour_cursor_contour_index &contour
    assert_eq 0 gui_sfnt_simple_glyph_path_contour_cursor_edge_index &contour
    match gui_sfnt_simple_glyph_path_sink_action_cursor_action_slot &cursor:
        GuiSfntSimpleGlyphPathSinkActionSlot::Primary: unit
        _: assert false
    let summary unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary &collection state 0 &policy
    let after gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_state &summary
    assert_eq 1 gui_sfnt_simple_glyph_path_sink_action_apply_state_emitted_event_count &after
    assert_eq 0 gui_sfnt_simple_glyph_path_sink_action_apply_state_reject_count &after
    match gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_status &summary:
        GuiSfntSimpleGlyphPathSinkActionApplyStatus::EmittedEvent event:
            match gui_sfnt_simple_glyph_path_sink_event_kind &event:
                GuiSfntSimpleGlyphPathSinkEventKind::SkipNoSegment reason:
                    match reason:
                        GuiSfntSimpleGlyphCurveNoSegmentReason::SinglePointContour: unit
                        _: assert false
                _: assert false
        _: assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free collection
    0
```
