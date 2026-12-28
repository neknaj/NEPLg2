# 単純グリフの格納領域の切替え

## 次の領域に移る際に命令の対の数を再検査する

点 1 件に対して 2 命令を格納できる領域を確保する。点列、格納領域、集計に記録した命令の対の数だけを 1 から 0 に変える。
終点、X 座標、Y 座標、辺を順に格納し、各領域の終端で次の領域の開始に失敗することを検査する。エラーの原因と返却された領域の格納数を照合する。
最後に正しい容量情報へ戻すと、同じ領域の次の位置から命令タグの記録を開始できる。

neplg2:test
case: glyf_revalidate_command_pairs_at_region_end
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/field" as field
#import "core/gui/font" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn check_cause %fn Option StdErrorKind unit \cause:
    match unwrap cause:
        StdErrorKind::InvalidOperation: unit
        _: assert false

fn main %impure fn void i32 \void:
    let glyph unwrap_ok gui_glyph_id_result 534
    let valid gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 1 1 1 2
    let bad gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 1 1 0 2
    let bound gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 1
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &valid &bound
    let point gui_sfnt_simple_glyph_point glyph 0 5 -7 true true
    let mut source unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item point
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state_new
    let policy gui_sfnt_simple_glyph_path_sink_policy GuiSfntSimpleGlyphPathOffCurveStartPolicy::KeepTypedSkip GuiSfntSimpleGlyphPathClosurePolicy::KeepOpen
    let original match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget &source state 0 &policy 3:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome::EndContour done: done
        _: test_fail "expected one complete contour"
    let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary bad gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary_summary &original
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 1 1 2
    let allocation unwrap_ok gui_sfnt_simple_glyph_outline_storage_alloc &valid &limit
    let mut endpoint unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot allocation 0
    field::put source "capacity" bad
    field::put endpoint "capacity" bad
    let at_endpoint gui_sfnt_simple_glyph_outline_scalar_region_cursor GuiSfntSimpleGlyphOutlineScalarRegion::ContourEndpoint 0 1 1
    let endpoints gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner endpoint summary at_endpoint some 0
    let no_x unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_drain_to_point_x_start_budget &source endpoints 0
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_kind &no_x:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainErrorKind::PointXCursorStartFailed: unit
        _: assert false
    check_cause gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_cursor_error_kind &no_x
    let one gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_drain_error_owner no_x
    assert_eq 1 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &one
    let xs unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot one 5
    let at_x gui_sfnt_simple_glyph_outline_scalar_region_cursor GuiSfntSimpleGlyphOutlineScalarRegion::PointX 1 2 2
    let x_owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner xs summary at_x
    let no_y unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_drain_to_point_y_start_budget &source x_owner 0
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_kind &no_y:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainErrorKind::PointYCursorStartFailed: unit
        _: assert false
    check_cause gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_cursor_error_kind &no_y
    let two gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_owner no_y
    assert_eq 2 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &two
    let ys unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot two -7
    let at_y gui_sfnt_simple_glyph_outline_scalar_region_cursor GuiSfntSimpleGlyphOutlineScalarRegion::PointY 2 3 3
    let y_owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner ys summary at_y
    let no_edge unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_drain_to_edge_start_budget &source y_owner 0
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_kind &no_edge:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainErrorKind::EdgeCursorStartFailed: unit
        _: assert false
    check_cause gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_cursor_error_kind &no_edge
    let three gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_owner no_edge
    assert_eq 3 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &three
    let edges unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot three 0
    let at_edge gui_sfnt_simple_glyph_outline_scalar_region_cursor GuiSfntSimpleGlyphOutlineScalarRegion::Edge 3 4 4
    let edge_owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner edges summary at_edge
    let no_tag unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &source edge_owner 0
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_kind &no_tag:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind::PathCommandTagCursorStartFailed: unit
        _: assert false
    check_cause gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_cursor_error_kind &no_tag
    let mut recovered gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_owner no_tag
    assert_eq 4 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &recovered
    field::put recovered "capacity" valid
    field::put source "capacity" valid
    let retry gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner recovered original at_edge
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &source retry 0:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::PathCommandTagStarted ready:
            let start gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_cursor &ready
            assert_eq 4 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &start
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_storage ready
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::StepBudgetExhausted partial:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage partial
            assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    0
```
