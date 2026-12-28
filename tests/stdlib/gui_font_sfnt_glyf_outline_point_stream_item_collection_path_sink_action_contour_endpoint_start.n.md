# GUI font SFNT glyf outline point stream item collection path sink action contour endpoint start doctests

領域と集計で点数が異なる場合、未使用の格納領域を回収できる。
正しい容量の集計と組み合わせて再試行し、輪郭の先頭位置と直前の終点が未設定であることを検査する。

source policy coverage labels:

- path_sink_action_contour_endpoint_start_types_ok
- path_sink_action_contour_endpoint_start_borrows_storage_capacity_ok
- path_sink_action_contour_endpoint_start_capacity_mismatch_recovers_owner_ok
- path_sink_action_contour_endpoint_start_allocated_starts_cursor_ok
- path_sink_action_contour_endpoint_start_rejected_no_cursor_ok
- path_sink_action_contour_endpoint_start_step_budget_no_cursor_ok
- path_sink_action_contour_endpoint_start_no_fallback_no_byte_backed_no_push

## 容量不一致の検出と再試行

neplg2:test
case: glyf_recover_mismatched_outline_storage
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

fn completed %fn GuiSfntSimpleGlyphOutlineStorageCapacity GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary \capacity:
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state 2 0 0 2
    let summary gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary state GuiSfntSimpleGlyphPathSinkActionApplyStatus::NoAction GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::EndContour
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary capacity summary

fn main %impure fn void i32 \void:
    let glyph unwrap_ok gui_glyph_id_result 522
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 1 1 1 2
    let other gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 2 2 2 4
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 1 1 2
    let storage unwrap_ok gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit
    let owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner storage completed other
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_terminal_start_contour_endpoint GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal::Allocated owner
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_error_kind &failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartErrorKind::StorageSummaryCapacityMismatch: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_error_owner failure
    let original gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner_storage recovered
    assert_eq 0 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &original
    let saved completed capacity
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_terminal_start_contour_endpoint GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal::StepBudgetExhausted saved:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartTerminal::StepBudgetExhausted partial:
            let source gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary_capacity &partial
            assert_eq 1 gui_sfnt_simple_glyph_outline_storage_capacity_point_count &source
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartTerminal::Started unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_owner_storage unexpected
            assert false
        _: assert false
    let valid gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_owner original saved
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_storage_terminal_start_contour_endpoint GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionStorageTerminal::Allocated valid:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointStartTerminal::Started opened:
            let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_owner_cursor &opened
            assert_eq 0 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &cursor
            assert_eq 1 gui_sfnt_simple_glyph_outline_scalar_region_cursor_end &cursor
            assert is_none gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_owner_previous_endpoint &opened
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_start_owner_storage opened
        _: assert false
    0
```
