# GUI font SFNT glyf outline point stream item collection path command stream sink plan

移動 1 件、直線 2 件、二次曲線 3 件、線分を生成しない命令 1 件を準備すると、
パスには 6 件、ラスタライズ用の辺には 5 件の容量を要する。
同一の集計値でも、処理を中断した時点の結果からは容量を確定できない。
失敗時には元の集計と出力済みの件数を保持する。

命令数と格納量は `i32` で表す。3 回の加算の各段階で上限を検査する。
二次曲線 1 件につきラスタライズ用に 7 個の値を格納できる領域を要するため、
306,783,378 件まで表現できる。容量だけを計算し、格納領域は確保しない。

neplg2:test
case: glyf_plan_command_counts_and_overflow
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/field" as field
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn payload %fn i32 fn i32 fn i32 fn i32 fn i32 fn i32 GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminalPayload \total\moves\lines\curves\skips\emitted:
    let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary total moves lines curves skips sub emitted 1
    let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor emitted total
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload summary cursor emitted

fn prepare %fn GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminalPayload Result GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlan GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanError \data:
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_from_prepare_drain_terminal GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminal::Completed data

fn rejected %fn GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminalPayload GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind \data:
    let failure unwrap_err prepare data
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_error_kind &failure

fn capacity_error %fn GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlan GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkOwnerAllocErrorKind \plan:
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_from_plan &plan
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc_error_kind &failure

fn main %fn void i32 \void:
    let input payload 7 1 2 3 1 7
    let plan unwrap_ok prepare input
    assert_eq 7 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_total_count &plan
    assert_eq 6 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_path_segment_capacity &plan
    assert_eq 5 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_draw_count &plan
    assert_eq 5 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_raster_edge_capacity &plan
    let capacity unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_from_plan &plan
    assert_eq 24 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_path_sink_scalar_capacity &capacity
    assert_eq 31 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_raster_mask_scalar_capacity &capacity
    let partial GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminal::StepBudgetExhausted input
    let stopped unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_from_prepare_drain_terminal partial
    assert_eq 7 *field::get_ref &stopped "total_count"
    assert_eq 7 *field::get_ref &stopped "emitted_count"
    assert_eq 1 *field::get_ref &stopped "move_to_count"
    assert_eq 2 *field::get_ref &stopped "line_to_count"
    assert_eq 3 *field::get_ref &stopped "quadratic_to_count"
    assert_eq 1 *field::get_ref &stopped "skip_no_segment_count"
    assert_eq 6 *field::get_ref &stopped "last_path_command_index"
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_error_kind &stopped:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind::PrepareNotCompleted: unit
        _: assert false
    match rejected payload 0 0 0 0 0 0:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind::NoCommandsPrepared: unit
        _: assert false
    match rejected payload 7 1 -1 3 1 7:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind::NegativeLineToCount: unit
        _: assert false
    match rejected payload 7 1 2 3 0 7:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind::PreparedCountMismatch: unit
        _: assert false
    let mismatch unwrap_err prepare payload 7 1 2 3 1 6
    assert_eq 7 *field::get_ref &mismatch "total_count"
    assert_eq 6 *field::get_ref &mismatch "emitted_count"
    assert_eq 5 *field::get_ref &mismatch "last_path_command_index"
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_error_kind &mismatch:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind::EmittedCountMismatch: unit
        _: assert false
    match rejected payload 2147483647 1 2147483646 0 1 2147483647:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind::CountOverflow: unit
        _: assert false
    let max_plan unwrap_ok prepare payload 2147483647 1 0 0 2147483646 2147483647
    let small unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_from_plan &max_plan
    assert_eq 3 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_path_sink_scalar_capacity &small
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_raster_mask_scalar_capacity &small
    match rejected payload 2147483647 0 2147483647 1 0 2147483647:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind::CountOverflow: unit
        _: assert false
    match rejected payload 2147483647 1 2147483646 1 0 2147483647:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind::CountOverflow: unit
        _: assert false
    let fits unwrap_ok prepare payload 306783378 0 0 306783378 0 306783378
    let limit unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_from_plan &fits
    assert_eq 2147483646 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_capacity_raster_mask_scalar_capacity &limit
    let overflow unwrap_ok prepare payload 306783379 0 0 306783379 0 306783379
    match capacity_error overflow:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkOwnerAllocErrorKind::CountOverflow: unit
        _: assert false
    let sum_overflow unwrap_ok prepare payload 715827883 715827882 1 0 0 715827883
    match capacity_error sum_overflow:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkOwnerAllocErrorKind::CountOverflow: unit
        _: assert false
    let wrong_draw_count gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan 7 7 4 1 2 3 1 6 5 6
    match capacity_error wrong_draw_count:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkOwnerAllocErrorKind::DrawCountMismatch: unit
        _: assert false
    0
```
