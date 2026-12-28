# GUI font SFNT glyf outline point stream item collection raster mask writer

始点への移動は現在位置だけを更新し、続く直線は種類と両端の座標を記録する。
始点を設定する前に直線を渡した場合は、エラーから所有者を回収して同じ位置から再試行する。

source policy coverage labels:

- raster_mask_writer_types_ok
- raster_mask_writer_private_owner_ok
- raster_mask_writer_start_validation_order_ok
- raster_mask_writer_push_validation_order_ok
- raster_mask_writer_inner_complete_checks_ok
- raster_mask_writer_kind_progress_bounds_ok
- raster_mask_writer_stable_scalar_order_ok
- raster_mask_writer_current_point_behavior_ok
- raster_mask_writer_push_failure_recovery_ok
- raster_mask_writer_partial_failure_fail_closed_ok
- raster_mask_writer_no_fallback_no_byte_backed_no_traversal_no_render

## 移動と直線の書込み位置

neplg2:test
case: glyf_raster_mask_writer_recover_owner
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as @merge with tests
#import "core/field" as field
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let plan gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan 2 2 1 1 1 0 0 2 1 1
    let sink unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc &plan
    let initial unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_start sink
    let move_tag GuiSfntSimpleGlyphPathCommandTag::MoveTo
    let line_tag GuiSfntSimpleGlyphPathCommandTag::LineTo
    let start GuiSfntSimpleGlyphPathCommand::MoveTo gui_sfnt_simple_glyph_path_move_to 0 0 2 -4
    let end GuiSfntSimpleGlyphPathCommand::LineTo gui_sfnt_simple_glyph_path_line_to 0 0 6 8
    let first gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value 0 0 0 0 GuiSfntSimpleGlyphPathSinkEventSlot::First move_tag move_tag start
    let second gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value 1 0 0 0 GuiSfntSimpleGlyphPathSinkEventSlot::Second line_tag line_tag end
    let prefix unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value_continue initial first
    let complete unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value_continue prefix second
    let writer unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_mask_writer_owner_start complete
    let premature gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value 0 0 0 0 GuiSfntSimpleGlyphPathSinkEventSlot::First line_tag line_tag end
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_mask_writer_owner_push_value writer premature
    let kind %&GuiSfntSimpleGlyphOutlinePointStreamItemCollectionRasterMaskWriterPushErrorKind field::get_ref &failure "kind"
    match kind:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionRasterMaskWriterPushErrorKind::CurrentPointMissing: unit
        _: assert false
    let recovered into_owner failure
    assert_eq 0 *field::get_ref &recovered "written_count"
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_mask_writer_owner_push_value recovered first:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionRasterMaskWriterStep::MovedCurrentPoint moved:
            assert_eq 0 *field::get_ref &moved "raster_mask_scalar_count"
            assert_eq 2 *field::get_ref &moved "current_x2"
            assert_eq -4 *field::get_ref &moved "current_y2"
            match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_mask_writer_owner_push_value moved second:
                GuiSfntSimpleGlyphOutlinePointStreamItemCollectionRasterMaskWriterStep::WrittenLineEdge done:
                    assert_eq 2 *field::get_ref &done "written_count"
                    assert_eq 5 *field::get_ref &done "raster_mask_scalar_count"
                    assert_eq 6 *field::get_ref &done "current_x2"
                    assert_eq 8 *field::get_ref &done "current_y2"
                    gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_mask_writer_owner_free done
                _: test_fail "expected a line"
        _: test_fail "expected a move"
    0
```
