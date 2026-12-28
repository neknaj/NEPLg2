# GUI font SFNT glyf outline point stream item collection path command stream sink writer

命令の順序、種別の不一致、種別ごとの件数超過を区別する。
各失敗で書込み済み件数と領域の長さを確認し、正しい命令で再試行する。
線分を生成しない命令は処理件数に含め、座標の格納数には含めない。
結果の種別を返す形式と書込み用の所有者を直接返す形式を交互に用い、同じ記録位置から継続できることを確認する。

source policy coverage labels:

- path_command_stream_sink_writer_types_ok
- path_command_stream_sink_writer_path_command_value_tag_accessors_ok
- path_command_stream_sink_writer_start_validation_order_ok
- path_command_stream_sink_writer_push_validation_order_ok
- path_command_stream_sink_writer_kind_progress_bounds_ok
- path_command_stream_sink_writer_tag_consistency_ok
- path_command_stream_sink_writer_stable_scalar_order_ok
- path_command_stream_sink_writer_progress_update_ok
- path_command_stream_sink_writer_push_failure_recovery_ok
- path_command_stream_sink_writer_partial_failure_fail_closed_ok
- path_command_stream_sink_writer_skip_no_segment_no_push_ok
- path_command_stream_sink_writer_no_fallback_no_byte_backed_no_traversal_no_raster

## 書込みの失敗から同じ領域で再開する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn value %fn i32 fn GuiSfntSimpleGlyphPathCommandTag fn GuiSfntSimpleGlyphPathCommand GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValue \index\tag\command:
    let edge div_s index 2
    let slot if eq rem_s index 2 0 GuiSfntSimpleGlyphPathSinkEventSlot::First GuiSfntSimpleGlyphPathSinkEventSlot::Second
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value index edge 0 edge slot tag tag command

fn move %fn i32 fn i32 fn i32 GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValue \index\x\y:
    let command GuiSfntSimpleGlyphPathCommand::MoveTo gui_sfnt_simple_glyph_path_move_to 0 div_s index 2 x y
    value index GuiSfntSimpleGlyphPathCommandTag::MoveTo command

fn checked %fn GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterStep fn GuiSfntSimpleGlyphPathCommandTag GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterOwner \step\expected:
    match step:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterStep::WrittenMoveTo writer:
            let actual GuiSfntSimpleGlyphPathCommandTag::MoveTo
            assert gui_sfnt_simple_glyph_path_command_tag_eq &actual &expected
            writer
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterStep::WrittenLineTo writer:
            let actual GuiSfntSimpleGlyphPathCommandTag::LineTo
            assert gui_sfnt_simple_glyph_path_command_tag_eq &actual &expected
            writer
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterStep::WrittenQuadraticTo writer:
            let actual GuiSfntSimpleGlyphPathCommandTag::QuadraticTo
            assert gui_sfnt_simple_glyph_path_command_tag_eq &actual &expected
            writer
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterStep::SkippedNoSegment writer:
            let actual GuiSfntSimpleGlyphPathCommandTag::SkipNoSegment
            assert gui_sfnt_simple_glyph_path_command_tag_eq &actual &expected
            writer

fn main %impure fn void i32 \void:
    let plan gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan 6 6 2 2 1 1 2 4 2 5
    let storage unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_owner_alloc &plan
    let writer unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_start storage
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_written_count &writer
    assert_eq 14 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_path_sink_scalar_capacity &writer
    let command GuiSfntSimpleGlyphPathCommand::LineTo gui_sfnt_simple_glyph_path_line_to 0 0 16 8
    let line value 1 GuiSfntSimpleGlyphPathCommandTag::LineTo command
    let too_early unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value writer line
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_push_error_kind &too_early:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterPushErrorKind::CommandIndexOutOfOrder: unit
        _: assert false
    let initial gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_push_error_writer too_early
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_path_sink_scalars_len &initial
    let first checked unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value initial move 0 6 -4 GuiSfntSimpleGlyphPathCommandTag::MoveTo
    let wrong gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value 1 0 0 0 GuiSfntSimpleGlyphPathSinkEventSlot::Second GuiSfntSimpleGlyphPathCommandTag::MoveTo GuiSfntSimpleGlyphPathCommandTag::LineTo command
    let mismatch unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value first wrong
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_push_error_kind &mismatch:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterPushErrorKind::StoredSourceTagMismatch: unit
        _: assert false
    let retry gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_push_error_writer mismatch
    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_written_count &retry
    assert_eq 3 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_path_sink_scalars_len &retry
    let second checked unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value retry line GuiSfntSimpleGlyphPathCommandTag::LineTo
    let extra value 2 GuiSfntSimpleGlyphPathCommandTag::LineTo command
    let excess unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value second extra
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_push_error_kind &excess:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterPushErrorKind::LineToCountExceeded: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_push_error_writer excess
    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_written_count &recovered
    assert_eq 6 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_path_sink_scalar_count &recovered
    let third unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value_continue recovered move 2 16 8
    let curve GuiSfntSimpleGlyphPathCommand::QuadraticTo gui_sfnt_simple_glyph_path_quadratic_to 0 1 9 4 6 -4 false
    let fourth checked unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value third value 3 GuiSfntSimpleGlyphPathCommandTag::QuadraticTo curve GuiSfntSimpleGlyphPathCommandTag::QuadraticTo
    assert_eq 14 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_path_sink_scalars_len &fourth
    let skip GuiSfntSimpleGlyphPathCommand::SkipNoSegment gui_sfnt_simple_glyph_path_skip_no_segment 0 2 GuiSfntSimpleGlyphCurveNoSegmentReason::SinglePointContour
    let fifth unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value_continue fourth value 4 GuiSfntSimpleGlyphPathCommandTag::SkipNoSegment skip
    let done checked unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value fifth value 5 GuiSfntSimpleGlyphPathCommandTag::SkipNoSegment skip GuiSfntSimpleGlyphPathCommandTag::SkipNoSegment
    assert_eq 6 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_written_count &done
    assert_eq 5 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_last_path_command_index &done
    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_move_to_count &done
    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_line_to_count &done
    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_quadratic_to_count &done
    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_skip_no_segment_count &done
    assert_eq 14 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_path_sink_scalars_len &done
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_raster_mask_scalars_len &done
    let after_end unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_owner_push_value done value 6 GuiSfntSimpleGlyphPathCommandTag::SkipNoSegment skip
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_push_error_kind &after_end:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkWriterPushErrorKind::CommandIndexOutOfRange: unit
        _: assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_writer_push_error_free after_end
    0
```
