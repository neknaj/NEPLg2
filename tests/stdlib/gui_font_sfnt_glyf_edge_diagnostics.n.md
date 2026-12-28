# 辺の診断に元の値と下位の原因を保持する

点 2 件の輪郭で、要求 0 に対して辺 1 を渡す場合と、範囲外の辺 2 を取得する場合を区別する。
同一モジュール内で診断の変換関数を直接検査する。下位のエラーは辺と描画イベントの読取りから取得し、診断に保持された値、読取り位置、元のエラーを確認する。
辺と命令タグの記録に必要な領域はエラーから回収して再利用し、同じ輪郭の処理を最後まで実行する。

最初の輪郭の 2 辺から 4 イベントを生成する。各イベントに Primary と Tail の 2 回の処理があり、開始時に 1 回処理するため、残りの上限を 7 とする。末尾の処理が NoAction の場合も 1 回に数える。

neplg2:test
case: glyf_edge_diagnostics_preserve_context
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as @merge
#import "core/field" as fields
#import "core/gui/font" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn check_missing_edge %fn GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourEdgeError unit \error:
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge_error_kind &error:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourEdgeErrorKind::EdgeIndexOutOfRange: unit
        _: assert false
    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge_error_edge_index &error

fn check_missing_event %fn GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError unit \error:
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment_error_kind &error:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentErrorKind::ContourEdgeFailed: unit
        _: assert false
    check_missing_edge unwrap gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment_error_edge_error &error

fn main %impure fn void i32 \void:
    let glyph unwrap_ok gui_glyph_id_result 535
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 2 2 2 4
    let bound gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &bound
    let left gui_sfnt_simple_glyph_outline_point_stream_item gui_sfnt_simple_glyph_point glyph 0 3 -2 true false
    let right gui_sfnt_simple_glyph_outline_point_stream_item gui_sfnt_simple_glyph_point glyph 1 8 4 true true
    let prefix unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty left
    let source unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push prefix right
    let span unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span &source 0
    let edge unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge &source 0 1
    let count gui_sfnt_simple_glyph_outline_point_stream_item_collection_item_count &source
    let length gui_sfnt_simple_glyph_outline_point_stream_item_collection_items_len &source
    let cap gui_sfnt_simple_glyph_outline_point_stream_item_collection_items_cap &source
    let mismatch unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment_from_edge &source span 0 0 capacity count length cap edge
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment_error_kind &mismatch:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentErrorKind::CurveSegmentInvariantInvalid: unit
        _: assert false
    let kept unwrap gui_sfnt_simple_glyph_outline_point_stream_item_collection_curve_segment_error_edge &mismatch
    assert_eq 1 gui_sfnt_simple_glyph_contour_edge_index &kept
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state_new
    let policy gui_sfnt_simple_glyph_path_sink_policy GuiSfntSimpleGlyphPathOffCurveStartPolicy::KeepTypedSkip GuiSfntSimpleGlyphPathClosurePolicy::KeepOpen
    let summary match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget &source state 0 &policy 7:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome::EndContour done: done
        _: test_fail "expected a complete contour"
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 2 2 4
    let storage:
        gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 1 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 3 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 8 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot -2 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 4 |> unwrap_ok
    let start unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::Edge
    let initial gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner storage summary start
    let missing unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_edge &source 0 2
    let unavailable gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge_failed initial 2 span missing
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_kind &unavailable:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind::ContourEdgeSourceFailed: unit
        _: assert false
    check_missing_edge unwrap gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge_error &unavailable
    assert is_none gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge &unavailable
    let prior gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_owner unavailable
    let unexpected gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge_value_failed prior GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind::EdgeSourceIndexMismatch 0 span kept
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge_index &unexpected
    assert is_none gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge_error &unexpected
    let recorded unwrap gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge &unexpected
    assert_eq 1 gui_sfnt_simple_glyph_contour_edge_index &recorded
    let restored gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_owner unexpected
    let tags match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &source restored 2:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::PathCommandTagStarted ready: ready
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::StepBudgetExhausted partial:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage partial
            test_fail "missing edges"
    let marker unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_read_edge_owner &tags 1
    let wrong_marker gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_edge_owner_value_failed tags GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainErrorKind::EdgeOwnerIndexMismatch 0 0 marker
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_kind &wrong_marker:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainErrorKind::EdgeOwnerIndexMismatch: unit
        _: assert false
    let saved_marker %GuiSfntSimpleGlyphOutlineEdgeOwnerMarker unwrap *fields::get_ref &wrong_marker "edge_owner"
    assert_eq 1 gui_sfnt_simple_glyph_outline_edge_owner_marker_edge_index &saved_marker
    let returned gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_owner wrong_marker
    let bad_kind unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_kind_at &source 0 2 GuiSfntSimpleGlyphPathSinkEventSlot::First
    let absent gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_event_kind_failed returned 4 2 marker span bad_kind
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_kind &absent:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainErrorKind::EventKindSourceFailed: unit
        _: assert false
    let cause %GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError unwrap *fields::get_ref &absent "event_error"
    check_missing_event cause
    let reusable gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_owner absent
    let complete match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &source reusable 4:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::PathCommandTagCompleted ready: ready
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::StepBudgetExhausted partial:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_storage partial
            test_fail "missing tags"
    let tag unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_read_path_command_tag &complete 0
    let different gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_edge_owner_value_failed GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind::EdgeOwnerIndexMismatch capacity 0 0 tag marker
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_kind &different:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind::EdgeOwnerIndexMismatch: unit
        _: assert false
    let retained %GuiSfntSimpleGlyphOutlineEdgeOwnerMarker unwrap *fields::get_ref &different "edge_owner"
    assert_eq 1 gui_sfnt_simple_glyph_outline_edge_owner_marker_edge_index &retained
    let bad_event unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_event_at &source 0 2 GuiSfntSimpleGlyphPathSinkEventSlot::First
    let rejected gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_event_failed capacity 4 2 tag marker span bad_event
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_kind &rejected:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind::EventSourceFailed: unit
        _: assert false
    let nested %GuiSfntSimpleGlyphOutlinePointStreamItemCollectionCurveSegmentError unwrap *fields::get_ref &rejected "event_error"
    check_missing_event nested
    let stored %GuiSfntSimpleGlyphPathCommandTag unwrap *fields::get_ref &rejected "stored_tag"
    assert gui_sfnt_simple_glyph_path_command_tag_eq &stored &tag
    let valid unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_value &source &complete 0
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_path_command_index &valid
    gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage complete
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    0
```
