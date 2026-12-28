# GUI font SFNT glyf outline point stream item collection path sink action Edge drain doctests

各 1 点から成る 2 輪郭では、各辺が始点と同じ輪郭に属する。
終点の記録が不足している場合に先頭の辺の読取りが失敗し、領域を回収できる。
終点と座標を補い、輪郭の境界で中断してから辺の所有者を確認する。

格納領域と集計の字形が異なる場合、点列が未完成の場合、座標の格納が未完了の場合を区別し、同じ領域を再利用する。

source policy coverage labels:

- path_sink_action_edge_drain_types_ok
- path_sink_action_edge_drain_authority_checks_ok
- path_sink_action_edge_drain_endpoint_marker_non_consuming_ok
- path_sink_action_edge_drain_span_edge_source_checks_ok
- path_sink_action_edge_drain_push_failure_recovers_edge_owner_ok
- path_sink_action_edge_drain_push_error_metadata_before_storage_ok
- path_sink_action_edge_drain_completion_starts_path_command_tag_cursor_only_ok
- path_sink_action_edge_drain_step_budget_no_source_no_push_ok
- path_sink_action_edge_drain_no_fallback_no_byte_backed_no_traversal_no_curve_segment

## 輪郭の末尾から同じ輪郭の先頭へ戻る辺

neplg2:test
case: glyf_edge_owner_and_contour_wraparound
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
    let glyph unwrap_ok gui_glyph_id_result 527
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 2 2 2 2 4
    let limit gui_sfnt_simple_glyph_outline_storage_limit 2 2 2 4
    let bound gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let blank unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &bound
    let first unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push blank gui_sfnt_simple_glyph_outline_point_stream_item gui_sfnt_simple_glyph_point glyph 0 3 -2 true true
    let source unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push first gui_sfnt_simple_glyph_outline_point_stream_item gui_sfnt_simple_glyph_point glyph 1 8 4 true true
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit
    let start unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::Edge
    let other_glyph unwrap_ok gui_glyph_id_result 529
    let other gui_sfnt_simple_glyph_outline_storage_capacity other_glyph 2 2 2 2 4
    let foreign gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner empty completed other start
    let wrong_glyph unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &source foreign 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_kind &wrong_glyph:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind::StorageSummaryCapacityMismatch: unit
        _: assert false
    let retained gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_owner wrong_glyph
    let owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner retained completed capacity start
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &source owner 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_kind &failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind::EndpointMarkerReadFailed: unit
        _: assert false
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge_index &failure
    assert is_some gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_endpoint_error &failure
    let recovered gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_owner failure
    let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_cursor &recovered
    let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_summary &recovered
    assert_eq 6 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &cursor
    let partial_y:
        gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage recovered
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 0 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 1 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 3 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 8 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot -2 |> unwrap_ok
    let waiting gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner partial_y summary cursor
    let incomplete unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &bound
    let absent unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &incomplete waiting 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_kind &absent:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind::ContourSpanSourceFailed: unit
        _: assert false
    assert is_some gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_span_error &absent
    let unready gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_owner absent
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free incomplete
    let blocked unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &source unready 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_kind &blocked:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind::EdgePushFailed: unit
        _: assert false
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge_index &blocked
    let prior gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_owner blocked
    assert_eq 5 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &prior
    let ready unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot prior 4
    let retry gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner ready summary cursor
    let step unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &source retry 1
    let partial match step:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::StepBudgetExhausted saved: saved
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::PathCommandTagStarted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_storage unexpected
            test_fail "expected the first edge only"
    let middle gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_cursor &partial
    assert_eq 7 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &middle
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &source partial 1:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::PathCommandTagStarted next:
            let position gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_cursor &next
            assert_eq 8 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &position
            let storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_storage next
            let left unwrap_ok gui_sfnt_simple_glyph_outline_storage_read_edge_owner &storage 0
            let right unwrap_ok gui_sfnt_simple_glyph_outline_storage_read_edge_owner &storage 1
            assert_eq 0 gui_sfnt_simple_glyph_outline_edge_owner_marker_contour_index &left
            assert_eq 1 gui_sfnt_simple_glyph_outline_edge_owner_marker_contour_index &right
            assert_eq 1 gui_sfnt_simple_glyph_outline_edge_owner_marker_edge_index &right
            gui_sfnt_simple_glyph_outline_storage_free storage
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::StepBudgetExhausted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage unexpected
            assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    0
```
