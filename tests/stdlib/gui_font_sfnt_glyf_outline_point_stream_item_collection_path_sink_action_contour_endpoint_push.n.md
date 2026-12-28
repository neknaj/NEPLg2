# GUI font SFNT glyf outline point stream item collection path sink action contour endpoint push doctests

2 点から成る最後の輪郭には、点番号 1 を終点として記録する。
点番号 0 の指定を拒否した時点で、領域の書込み位置と直前の終点を維持する。

source policy coverage labels:

- path_sink_action_contour_endpoint_push_types_ok
- path_sink_action_contour_endpoint_push_started_calls_f5e_once_ok
- path_sink_action_contour_endpoint_push_success_uses_returned_state_ok
- path_sink_action_contour_endpoint_push_error_recovers_start_owner_ok
- path_sink_action_contour_endpoint_push_rejected_no_endpoint_no_push_ok
- path_sink_action_contour_endpoint_push_step_budget_no_endpoint_no_push_ok
- path_sink_action_contour_endpoint_push_no_fallback_no_byte_backed_read_push

## 最終輪郭の終点を修正して再試行する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/gui/font" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn line_summary %fn GuiSfntSimpleGlyphOutlineStorageCapacity GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary \capacity:
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state 4 0 0 4
    let summary gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary state GuiSfntSimpleGlyphPathSinkActionApplyStatus::NoAction GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::EndContour
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary capacity summary

fn main %impure fn void i32 \void:
    let glyph unwrap_ok gui_glyph_id_result 523
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 2 2 2 4
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 2 2 4
    let storage unwrap_ok gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit
    let owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner storage line_summary capacity
    let ready unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_terminal_start_contour_endpoint GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal::Allocated owner
    let bad gui_sfnt_simple_glyph_contour_endpoint_slot 0 0
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_terminal_push_endpoint ready bad
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_error_push_error_kind &failure:
        GuiSfntSimpleGlyphContourEndpointPushErrorKind::FinalEndpointMismatch: unit
        _: assert false
    let supplied gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_error_endpoint &failure
    assert_eq 0 gui_sfnt_simple_glyph_contour_endpoint_slot_end_point_index &supplied
    assert is_none gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_error_region_error_kind &failure
    let saved gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_error_owner failure
    let position gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_owner_cursor &saved
    assert_eq 0 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &position
    assert is_none gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_owner_previous_endpoint &saved
    let retry GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartTerminal::Started saved
    let correct gui_sfnt_simple_glyph_contour_endpoint_slot 0 1
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_terminal_push_endpoint retry correct:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointPushTerminal::Pushed pushed:
            let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_cursor &pushed
            assert_eq 1 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &cursor
            assert_eq 1 unwrap gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_previous_endpoint &pushed
            let output gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_storage pushed
            assert_eq 1 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &output
            gui_sfnt_simple_glyph_outline_storage_free output
        _: assert false
    0
```
