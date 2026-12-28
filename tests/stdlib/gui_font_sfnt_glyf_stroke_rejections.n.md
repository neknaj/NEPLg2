# 単純グリフの線分の計量と境界辺の接合に対する拒否条件

## 線を指定していない描画要求を拒否し、格納領域を解放する

移動と直線描画の 2 命令を格納した後で、塗りだけを指定して線分の計量を要求する。要求の開始時に失敗したことを確認し、エラーが保持する命令の格納領域を解放する。

neplg2:test
case: glyf_stroke_metric_reject_fill_only
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/cast" as *
#import "core/gui" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let plan gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan 2 2 1 1 1 0 0 2 1 1
    let storage unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc &plan
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_start storage
    let move_tag GuiSfntSimpleGlyphPathCommandTag::MoveTo
    let move GuiSfntSimpleGlyphPathCommand::MoveTo gui_sfnt_simple_glyph_path_move_to 0 0 0 0
    let start gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value 0 0 0 0 GuiSfntSimpleGlyphPathSinkEventSlot::First move_tag move_tag move
    let first unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value_continue empty start
    let line_tag GuiSfntSimpleGlyphPathCommandTag::LineTo
    let line GuiSfntSimpleGlyphPathCommand::LineTo gui_sfnt_simple_glyph_path_line_to 0 0 16 8
    let end gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value 1 0 0 0 GuiSfntSimpleGlyphPathSinkEventSlot::Second line_tag line_tag line
    let writer unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value_continue first end
    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_written_count &writer
    let full %u8 cast 255
    let fill gui_paint_solid rgba8888_new full full full full
    let paint unwrap_ok gui_glyph_paint_result some fill none gui_shadow_ref_none GuiBlendMode::SourceOver
    let failure unwrap_err gui_sfnt_simple_glyph_render_stroke_source_segment_metric_checkpoint_owner_build writer gui_point_new 0 0 paint
    match gui_sfnt_simple_glyph_render_stroke_source_segment_metric_checkpoint_build_error_kind &failure:
        GuiSfntSimpleGlyphRenderStrokeSourceSegmentMetricCheckpointBuildErrorKind::RequestStartFailed: unit
        _: assert false
    gui_sfnt_simple_glyph_render_stroke_source_segment_metric_checkpoint_build_error_free failure
    0
```

## 左右が異なる境界辺の接合を拒否する

直線の左右に 1 本ずつ境界辺を生成する。線端と接合方式を確認し、同じ側の辺を接続する処理に左右の辺を渡した場合のエラーを検査する。

neplg2:test
case: glyf_stroke_join_reject_opposite_sides
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as * with tests
#import "core/gui" as *
#import "core/result" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let style gui_sfnt_simple_glyph_render_stroke_closure_test_style_projection
    match gui_sfnt_simple_glyph_render_stroke_closure_style_projection_cap &style:
        GuiStrokeCap::Butt: unit
        _: assert false
    match gui_sfnt_simple_glyph_render_stroke_closure_style_projection_join &style:
        GuiStrokeJoin::Bevel: unit
        _: assert false
    let left gui_sfnt_simple_glyph_render_stroke_test_neutral_line_side_edge GuiSfntSimpleGlyphRenderStrokeSideEdgeProjectionSide::Left
    let right gui_sfnt_simple_glyph_render_stroke_test_neutral_line_side_edge GuiSfntSimpleGlyphRenderStrokeSideEdgeProjectionSide::Right
    let rejected unwrap_err gui_sfnt_simple_glyph_render_stroke_join_closure_projection_from_side_edges 0 &left 1 &right &style
    match rejected:
        GuiSfntSimpleGlyphRenderStrokeEdgeClosureErrorKind::JoinSideMismatch: 0
        _: 1
```
