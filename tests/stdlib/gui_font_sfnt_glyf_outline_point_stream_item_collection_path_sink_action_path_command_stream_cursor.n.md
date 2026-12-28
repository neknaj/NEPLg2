# GUI font SFNT glyf outline point stream item collection path command stream cursor doctests

1 点の輪郭は 2 件の命令を持つ。負の番号と終端を超える番号を拒否する。
終端そのものは有効な開始位置であり、その位置では追加の命令を取得しない。
途中で停止した場合は次の未処理の番号から再開する。

source policy coverage labels:

- path_command_stream_cursor_types_ok
- path_command_stream_cursor_authority_checks_ok
- path_command_stream_cursor_validation_ok
- path_command_stream_step_completed_no_value_no_lookup_ok
- path_command_stream_step_emits_via_f5av_once_ok
- path_command_stream_drain_terminal_variants_ok
- path_command_stream_drain_budget_no_step_no_lookup_ok
- path_command_stream_no_fallback_no_byte_backed_no_traversal_no_vec_no_raster

## 命令列の始点、終端、再開位置

neplg2:test
case: glyf_command_stream_cursor_and_resume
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

fn single %impure fn GuiGlyphId GuiSfntSimpleGlyphOutlinePointStreamItemCollection \glyph:
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 1 1 1 2
    let limit gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 1
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &limit
    let point gui_sfnt_simple_glyph_point glyph 0 5 -7 true true
    unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item point

fn completed %fn GuiSfntSimpleGlyphOutlineStorageCapacity GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionDrainSummary \capacity:
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state 2 0 0 2
    let summary gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary state GuiSfntSimpleGlyphPathSinkActionApplyStatus::NoAction GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::EndContour
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_drain_summary capacity summary

fn commands %impure fn GuiSfntSimpleGlyphOutlineStorageCapacity GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagCompleteOwner \capacity:
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 1 1 2
    let skip GuiSfntSimpleGlyphPathCommandTag::SkipNoSegment
    let tag gui_sfnt_simple_glyph_path_command_tag_scalar_value &skip
    let storage:
        gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 0 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 5 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot -7 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 0 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot tag |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot tag |> unwrap_ok
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner storage completed capacity

fn main %impure fn void i32 \void:
    let source single unwrap_ok gui_glyph_id_result 530
    let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_capacity &source
    let owner commands capacity
    let under unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_stream_cursor &source &owner -1
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor_error_kind &under:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandStreamCursorErrorKind::StartIndexInvalid: unit
        _: assert false
    let over unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_stream_cursor &source &owner 3
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor_error_kind &over:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandStreamCursorErrorKind::StartIndexInvalid: unit
        _: assert false
    let malformed gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor 0 3
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_step &source &owner malformed
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandStreamStepErrorKind::CursorRejected: unit
        _: assert false
    let end unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_stream_cursor &source &owner 2
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_step &source &owner end:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandStreamStep::Completed result:
            assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor_next_index &result
        _: assert false
    let begin unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_stream_cursor &source &owner 0
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_drain_budget &source &owner begin 1:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandStreamDrainTerminal::StepBudgetExhausted partial:
            assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_drain_terminal_payload_emitted_count &partial
            let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_drain_terminal_payload_cursor &partial
            assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor_next_index &cursor
            match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_step &source &owner cursor:
                GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandStreamStep::Emitted emitted:
                    let last gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_emitted_value &emitted
                    let after gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_emitted_next_cursor &emitted
                    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_path_command_index &last
                    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor_next_index &after
                _: assert false
        _: assert false
    gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage owner
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    0
```
