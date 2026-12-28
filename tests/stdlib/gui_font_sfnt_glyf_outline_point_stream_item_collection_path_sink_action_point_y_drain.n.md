# GUI font SFNT glyf outline point stream item collection path sink action PointY drain doctests

点列の 2 点目が不足すると、先に記録した Y 座標を残したまま入力の取得に失敗する。
同じ領域に 2 点目の Y 座標を追記し、先行する X 座標を含めた全座標を照合する。

Y 座標領域の終端の誤りと、直前の X 座標が未格納の場合の拒否を区別する。返却された領域に不足分を補って再開する。

source policy coverage labels:

- path_sink_action_point_y_drain_types_ok
- path_sink_action_point_y_drain_authority_checks_ok
- path_sink_action_point_y_drain_source_read_once_ok
- path_sink_action_point_y_drain_forged_item_checks_ok
- path_sink_action_point_y_drain_push_failure_recovers_point_y_owner_ok
- path_sink_action_point_y_drain_push_error_metadata_before_storage_ok
- path_sink_action_point_y_drain_completion_starts_edge_cursor_only_ok
- path_sink_action_point_y_drain_step_budget_no_read_no_push_ok
- path_sink_action_point_y_drain_no_fallback_no_byte_backed_no_traversal

## Y 座標の入力不足と記録済みの X 座標

neplg2:test
case: glyf_resume_point_y_after_missing_point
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
    let glyph unwrap_ok gui_glyph_id_result 526
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 2 2 2 4
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 2 2 4
    let partial_x:
        gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 1 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 3 |> unwrap_ok
    let start unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::PointY
    let bound gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &bound
    let prefix unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item gui_sfnt_simple_glyph_point glyph 0 3 -2 true false
    let shorter gui_sfnt_simple_glyph_outline_scalar_region_cursor GuiSfntSimpleGlyphOutlineScalarRegion::PointY 3 4 3
    let malformed gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner partial_x line_summary capacity shorter
    let mismatch unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_drain_to_edge_start_budget &prefix malformed 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_kind &mismatch:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainErrorKind::CursorCapacityMismatch: unit
        _: assert false
    let retained gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_owner mismatch
    let unready gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner retained line_summary capacity start
    let blocked unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_drain_to_edge_start_budget &prefix unready 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_kind &blocked:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainErrorKind::PointYPushFailed: unit
        _: assert false
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_point_index &blocked
    let pending gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_owner blocked
    assert_eq 2 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &pending
    let storage unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot pending 8
    let owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner storage line_summary capacity start
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_drain_to_edge_start_budget &prefix owner 2
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_kind &failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainErrorKind::PointSourceReadFailed: unit
        _: assert false
    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_point_index &failure
    assert is_some gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_read_error &failure
    assert is_none gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_item &failure
    let recovered gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_drain_error_owner failure
    let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_cursor &recovered
    assert_eq 4 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &cursor
    let source unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push prefix gui_sfnt_simple_glyph_outline_point_stream_item gui_sfnt_simple_glyph_point glyph 1 8 4 true true
    let held unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_drain_to_edge_start_budget &source recovered 0
    let partial match held:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainTerminal::StepBudgetExhausted saved: saved
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainTerminal::EdgeStarted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage unexpected
            test_fail "zero budget advanced Y coordinates"
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_drain_to_edge_start_budget &source partial 1:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainTerminal::EdgeStarted next:
            let position gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_cursor &next
            assert_eq 5 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &position
            let complete gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_edge_start_owner_storage next
            assert_eq 5 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &complete
            let left unwrap_ok gui_sfnt_simple_glyph_outline_storage_read_point_coordinate &complete 0
            let right unwrap_ok gui_sfnt_simple_glyph_outline_storage_read_point_coordinate &complete 1
            assert_eq 3 gui_sfnt_simple_glyph_outline_point_coordinate_x &left
            assert_eq -2 gui_sfnt_simple_glyph_outline_point_coordinate_y &left
            assert_eq 8 gui_sfnt_simple_glyph_outline_point_coordinate_x &right
            assert_eq 4 gui_sfnt_simple_glyph_outline_point_coordinate_y &right
            gui_sfnt_simple_glyph_outline_storage_free complete
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointYDrainTerminal::StepBudgetExhausted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_storage unexpected
            assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    0
```
