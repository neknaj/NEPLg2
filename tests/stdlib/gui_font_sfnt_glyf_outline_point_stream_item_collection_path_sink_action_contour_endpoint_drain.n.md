# GUI font SFNT glyf outline point stream item collection path sink action contour endpoint drain doctests

2 輪郭のうち最初の終点だけが格納された状態から再開する。
残りの件数が 0 なら点列を参照しない。点列が不完全なときは、
失敗した輪郭番号と書込み位置を取得し、同じ領域で再試行できる。

終点の領域に X 座標用のカーソルを渡すと、点列の読取り前に拒否される。
記録済みの終点を再度書き込む操作も拒否され、返却された領域の次の位置から再開できる。

source policy coverage labels:

- path_sink_action_contour_endpoint_drain_types_ok
- path_sink_action_contour_endpoint_drain_authority_checks_ok
- path_sink_action_contour_endpoint_drain_source_span_once_ok
- path_sink_action_contour_endpoint_drain_span_failure_recovers_push_owner_ok
- path_sink_action_contour_endpoint_drain_push_failure_recovers_push_owner_ok
- path_sink_action_contour_endpoint_drain_completion_starts_point_x_cursor_only_ok
- path_sink_action_contour_endpoint_drain_step_budget_no_span_no_push_ok
- path_sink_action_contour_endpoint_drain_no_fallback_no_byte_backed_no_traversal

## 点列の不足による中断と所有権の回収

neplg2:test
case: glyf_resume_incomplete_contour_endpoints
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
    let glyph unwrap_ok gui_glyph_id_result 524
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 2 2 2 2 4
    let limit gui_sfnt_simple_glyph_outline_storage_limit 2 2 2 4
    let slots unwrap_ok gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit
    let prefix unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot slots 0
    let cursor gui_sfnt_simple_glyph_outline_scalar_region_cursor GuiSfntSimpleGlyphOutlineScalarRegion::ContourEndpoint 0 2 1
    let bound gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &bound
    let wrong unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::PointX
    let misplaced gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner prefix completed capacity wrong some 0
    let wrong_region unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_drain_to_point_x_start_budget &empty misplaced 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_kind &wrong_region:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainErrorKind::CursorRegionMismatch: unit
        _: assert false
    let kept gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_owner wrong_region
    assert_eq 1 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &kept
    let owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner kept completed capacity cursor some 0
    let paused unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_drain_to_point_x_start_budget &empty owner 0
    let partial match paused:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainTerminal::StepBudgetExhausted saved: saved
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainTerminal::PointXStarted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_storage unexpected
            test_fail "expected a suspended endpoint"
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_drain_to_point_x_start_budget &empty partial 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_kind &failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainErrorKind::EndpointSourceFailed: unit
        _: assert false
    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_contour_index &failure
    assert is_some gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_source_error &failure
    let saved_owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_owner failure
    let position gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_cursor &saved_owner
    assert_eq 1 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &position
    let first unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item gui_sfnt_simple_glyph_point glyph 0 1 2 true true
    let collection unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push first gui_sfnt_simple_glyph_outline_point_stream_item gui_sfnt_simple_glyph_point glyph 1 4 8 true true
    let written gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_storage saved_owner
    let rewind unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::ContourEndpoint
    let stale gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner written completed capacity rewind none
    let duplicate unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_drain_to_point_x_start_budget &collection stale 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_kind &duplicate:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainErrorKind::EndpointPushFailed: unit
        _: assert false
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_contour_index &duplicate
    let retained gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_owner duplicate
    assert_eq 1 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &retained
    let recovered gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner retained completed capacity position some 0
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_drain_to_point_x_start_budget &collection recovered 1:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainTerminal::PointXStarted next:
            let start gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_cursor &next
            assert_eq 2 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &start
            let storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_storage next
            assert_eq 2 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &storage
            gui_sfnt_simple_glyph_outline_storage_free storage
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainTerminal::StepBudgetExhausted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_storage unexpected
            assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free collection
    0
```
