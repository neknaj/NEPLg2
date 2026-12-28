# 単純グリフの辺と輪郭の対応

## 格納済みの点と字形情報の不一致、および輪郭の終点が異なる点列の混用を拒否する

字形 533 の点列の容量情報だけを字形 532 のものに変更する。X 座標と Y 座標の格納前に各点の字形を照合し、原因となった点を取得できることを検査する。

字形、3 点の座標、輪郭数を固定し、輪郭の終点番号を 1 と 2 から 0 と 2 に変える。辺 1 の所属先が輪郭 0 から輪郭 1 に移る。
元の終点を格納したまま変更後の点列を渡し、辺 1 の記録、命令 2 のタグの記録、命令 2 の復元で範囲の不一致を検査する。
エラーが保持する領域を回収し、元の点列に戻すと未処理の位置から再開できる。

最初の輪郭の 2 辺から 4 イベントを生成する。各イベントに Primary と Tail の 2 回の処理があり、開始時に 1 回処理するため、残りの上限を 7 とする。末尾で輪郭を閉じる。

neplg2:test
case: glyf_reject_stale_contour_membership
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/field" as field
#import "core/gui/font" as *
#import "core/math/bool" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn points %impure fn GuiGlyphId impure fn bool GuiSfntSimpleGlyphOutlinePointStreamItemCollection \glyph\first_ends:
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 2 3 3 3 6
    let limit gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 3
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &limit
    let a gui_sfnt_simple_glyph_point glyph 0 3 -2 true first_ends
    let b gui_sfnt_simple_glyph_point glyph 1 8 4 true not first_ends
    let c gui_sfnt_simple_glyph_point glyph 2 6 1 true true
    let one unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item a
    let two unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push one gui_sfnt_simple_glyph_outline_point_stream_item b
    unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push two gui_sfnt_simple_glyph_outline_point_stream_item c

fn check_stale_point %fn GuiSfntSimpleGlyphOutlinePointStreamItem unit \item:
    let point gui_sfnt_simple_glyph_outline_point_stream_item_point &item
    let glyph gui_sfnt_simple_glyph_point_glyph &point
    assert_eq 533 gui_glyph_id_raw &glyph
    assert_eq 0 gui_sfnt_simple_glyph_point_index &point

fn prepare_edges %impure fn &GuiSfntSimpleGlyphOutlinePointStreamItemCollection GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeStartOwner \source:
    let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_capacity source
    let policy gui_sfnt_simple_glyph_path_sink_policy GuiSfntSimpleGlyphPathOffCurveStartPolicy::RejectUnsupported GuiSfntSimpleGlyphPathClosurePolicy::EmitCloseAfterFinalEvent
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state_new
    let summary match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary_drain_outcome_budget source state 0 &policy 7:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainOutcome::EndContour complete: complete
        _: test_fail "expected the first contour to finish"
    let limit gui_sfnt_simple_glyph_outline_storage_limit 2 3 3 6
    let storage unwrap_ok gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit
    let start unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::ContourEndpoint
    let initial gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner storage summary start none
    let xs match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_drain_to_point_x_start_budget source initial 2:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainTerminal::PointXStarted ready: ready
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionContourEndpointDrainTerminal::StepBudgetExhausted partial:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_contour_endpoint_push_owner_storage partial
            test_fail "missing contour endpoints"
    let mut stale points unwrap_ok gui_glyph_id_result 533 false
    field::put stale "capacity" capacity
    let wrong_x unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_drain_to_point_y_start_budget &stale xs 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_kind &wrong_x:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainErrorKind::PointSourceGlyphMismatch: unit
        _: assert false
    check_stale_point unwrap gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_item &wrong_x
    let restored_x gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_owner wrong_x
    let ys match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_drain_to_point_y_start_budget source restored_x 3:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainTerminal::PointYStarted ready: ready
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainTerminal::StepBudgetExhausted partial:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_storage partial
            test_fail "missing X coordinates"
    let wrong_y unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_drain_to_edge_start_budget &stale ys 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_kind &wrong_y:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainErrorKind::PointSourceGlyphMismatch: unit
        _: assert false
    check_stale_point unwrap gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_item &wrong_y
    let restored_y gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_owner wrong_y
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free stale
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_drain_to_edge_start_budget source restored_y 3:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainTerminal::EdgeStarted ready: ready
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainTerminal::StepBudgetExhausted partial:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_storage partial
            test_fail "missing Y coordinates"

fn main %impure fn void i32 \void:
    let glyph unwrap_ok gui_glyph_id_result 532
    let original points glyph false
    let changed points glyph true
    let edges prepare_edges &original
    let wrong_edge unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &changed edges 2
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_kind &wrong_edge:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainErrorKind::ContourSpanInvariantMismatch: unit
        _: assert false
    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_edge_index &wrong_edge
    let recovered_edges gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_drain_error_owner wrong_edge
    let position gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_cursor &recovered_edges
    assert_eq 9 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &position
    let tags match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_drain_to_path_command_tag_start_budget &original recovered_edges 2:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::PathCommandTagStarted ready: ready
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionEdgeDrainTerminal::StepBudgetExhausted partial:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage partial
            test_fail "missing edge ownership"
    let prefix match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &original tags 2:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::StepBudgetExhausted saved: saved
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::PathCommandTagCompleted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage unexpected
            test_fail "expected two command tags"
    let wrong_tag unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &changed prefix 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_kind &wrong_tag:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainErrorKind::ContourSpanInvariantMismatch: unit
        _: assert false
    let recovered_tags gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_drain_error_owner wrong_tag
    let index gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_cursor &recovered_tags
    assert_eq 13 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &index
    let complete match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_drain_to_complete_budget &original recovered_tags 4:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::PathCommandTagCompleted ready: ready
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagDrainTerminal::StepBudgetExhausted partial:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_start_owner_storage partial
            test_fail "missing command tags"
    let wrong_value unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_value &changed &complete 2
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_kind &wrong_value:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind::ContourSpanInvariantMismatch: unit
        _: assert false
    let value unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_value &original &complete 2
    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_path_command_index &value
    gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage complete
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free changed
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free original
    0
```
