# GUI font SFNT glyf outline point stream item collection path command value doctests

往路と復路のうち 3 件目だけに誤った種別を記録する。
範囲外の番号と格納した種別の不一致を区別し、その後も同じ領域から他の命令を読めることを確かめる。
座標は小数点以下 1 ビットの固定小数点表現である。

source policy coverage labels:

- path_command_value_types_ok
- path_command_value_authority_checks_ok
- path_command_value_path_command_tag_scalar_read_ok
- path_command_value_complete_owner_non_consuming_ok
- path_command_value_edge_owner_non_consuming_ok
- path_command_value_source_event_exactly_once_ok
- path_command_value_source_kind_from_event_ok
- path_command_value_tag_mismatch_error_ok
- path_command_value_skip_reason_rederived_from_source_event_ok
- path_command_value_no_fallback_no_byte_backed_no_stream_no_raster

## 命令番号と移動先の座標

neplg2:test
case: glyf_path_command_tag_and_coordinates
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/field" as field
#import "core/gui/font" as *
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
    let source line unwrap_ok gui_glyph_id_result 529 true
    let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_capacity &source
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 2 2 4
    let move_tag GuiSfntSimpleGlyphPathCommandTag::MoveTo
    let line_tag GuiSfntSimpleGlyphPathCommandTag::LineTo
    let move_code gui_sfnt_simple_glyph_path_command_tag_scalar_value &move_tag
    let line_code gui_sfnt_simple_glyph_path_command_tag_scalar_value &line_tag
    let storage:
        gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 1 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 3 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 8 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot -2 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 4 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 0 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 0 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot move_code |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot line_code |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot line_code |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot line_code |> unwrap_ok
    let owner gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner storage line_summary capacity
    let outside unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_value &source &owner 4
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_kind &outside:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind::PathCommandIndexInvalid: unit
        _: assert false
    let wrong unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_value &source &owner 2
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_kind &wrong:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind::TagMismatch: unit
        _: assert false
    assert_eq 2 *field::get_ref &wrong "path_command_index"
    assert_eq 1 *field::get_ref &wrong "edge_index"
    let outbound unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_value &source &owner 1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_command &outbound:
        GuiSfntSimpleGlyphPathCommand::LineTo command:
            assert_eq 16 gui_sfnt_simple_glyph_path_line_to_x2 &command
            assert_eq 8 gui_sfnt_simple_glyph_path_line_to_y2 &command
        _: assert false
    let back unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_value &source &owner 3
    assert_eq 3 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_path_command_index &back
    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_edge_index &back
    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_contour_edge_index &back
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_event_slot &back:
        GuiSfntSimpleGlyphPathSinkEventSlot::Second: unit
        _: assert false
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_command &back:
        GuiSfntSimpleGlyphPathCommand::LineTo command:
            assert_eq 6 gui_sfnt_simple_glyph_path_line_to_x2 &command
            assert_eq -4 gui_sfnt_simple_glyph_path_line_to_y2 &command
        _: assert false
    gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage owner
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    0
```
