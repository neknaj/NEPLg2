# GUI font SFNT glyf outline point stream item collection path sink action PointX drain doctests

輪郭の終点が未記録の場合、X 座標の記録を開始できない。
エラーが返した領域に終点を補い、1 点ずつ処理して書込み位置と 2 点の X 座標を照合する。

次の位置が領域の終端を越える場合と、入力に最初の点が存在しない場合の診断を区別する。

source policy coverage labels:

- path_sink_action_point_x_drain_types_ok
- path_sink_action_point_x_drain_authority_checks_ok
- path_sink_action_point_x_drain_source_read_once_ok
- path_sink_action_point_x_drain_forged_item_checks_ok
- path_sink_action_point_x_drain_push_failure_recovers_point_x_owner_ok
- path_sink_action_point_x_drain_push_error_metadata_before_storage_ok
- path_sink_action_point_x_drain_completion_starts_point_y_cursor_only_ok
- path_sink_action_point_x_drain_step_budget_no_read_no_push_ok
- path_sink_action_point_x_drain_no_fallback_no_byte_backed_no_traversal

## 格納位置の不一致と X 座標の再試行

neplg2:test
case: glyf_resume_point_x_after_cursor_error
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

fn line %impure fn GuiGlyphId impure fn bool GuiSfntSimpleGlyphOutlinePointStreamItemCollection \glyph\on_curve:
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 2 2 2 4
    let limit gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &limit
    let first gui_sfnt_simple_glyph_point glyph 0 3 -2 on_curve false
    let second gui_sfnt_simple_glyph_point glyph 1 8 4 true true
    let prefix unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item first
    unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push prefix gui_sfnt_simple_glyph_outline_point_stream_item second

fn line_summary %fn GuiSfntSimpleGlyphOutlineStorageCapacity GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary \capacity:
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state 4 0 0 4
    let summary gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary state GuiSfntSimpleGlyphPathSinkActionApplyStatus::NoAction GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::EndContour
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary capacity summary

fn main %impure fn void i32 \void:
    let collection line unwrap_ok gui_glyph_id_result 525 true
    let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_capacity &collection
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 2 2 4
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit
    let start unwrap_ok gui_sfnt_simple_glyph_outline_scalar_region_cursor_try_from_capacity &capacity GuiSfntSimpleGlyphOutlineScalarRegion::PointX
    let past gui_sfnt_simple_glyph_outline_scalar_region_cursor GuiSfntSimpleGlyphOutlineScalarRegion::PointX 1 3 4
    let malformed gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner empty line_summary capacity past
    let outside unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_drain_to_point_y_start_budget &collection malformed 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_kind &outside:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainErrorKind::CursorInvalid: unit
        _: assert false
    let retained gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_owner outside
    let valid gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner retained line_summary capacity start
    let bound gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let missing unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &bound
    let unreadable unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_drain_to_point_y_start_budget &missing valid 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_kind &unreadable:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainErrorKind::PointSourceReadFailed: unit
        _: assert false
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_point_index &unreadable
    assert is_some gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_read_error &unreadable
    let owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_owner unreadable
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free missing
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_drain_to_point_y_start_budget &collection owner 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_kind &failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainErrorKind::PointXPushFailed: unit
        _: assert false
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_point_index &failure
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_region_error_kind &failure:
        Option::Some why:
            match why:
                GuiSfntSimpleGlyphOutlineRegionPushErrorKind::StorageCursorMismatch: unit
                _: assert false
        _: assert false
    let recovered gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_drain_error_owner failure
    let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_cursor &recovered
    let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_summary &recovered
    let storage gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_storage recovered
    assert_eq 1 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &cursor
    assert_eq 0 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &storage
    let prefix unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot storage 1
    let retry gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner prefix summary cursor
    let first unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_drain_to_point_y_start_budget &collection retry 1
    let partial match first:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainTerminal::StepBudgetExhausted saved: saved
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainTerminal::PointYStarted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_storage unexpected
            test_fail "expected the first X coordinate only"
    let middle gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_cursor &partial
    assert_eq 2 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &middle
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_drain_to_point_y_start_budget &collection partial 1:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainTerminal::PointYStarted next:
            let position gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_cursor &next
            assert_eq 3 gui_sfnt_simple_glyph_outline_scalar_region_cursor_next_index &position
            let xs gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_y_start_owner_storage next
            assert_eq 3 gui_sfnt_simple_glyph_outline_storage_scalar_slots_len &xs
            let a unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot xs -2
            let complete unwrap_ok gui_sfnt_simple_glyph_outline_storage_push_scalar_slot a 4
            let left unwrap_ok gui_sfnt_simple_glyph_outline_storage_read_point_coordinate &complete 0
            let right unwrap_ok gui_sfnt_simple_glyph_outline_storage_read_point_coordinate &complete 1
            assert_eq 3 gui_sfnt_simple_glyph_outline_point_coordinate_x &left
            assert_eq 8 gui_sfnt_simple_glyph_outline_point_coordinate_x &right
            gui_sfnt_simple_glyph_outline_storage_free complete
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPointXDrainTerminal::StepBudgetExhausted unexpected:
            gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_point_x_start_owner_storage unexpected
            assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free collection
    0
```
