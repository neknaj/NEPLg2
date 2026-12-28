# GUI font SFNT glyf outline point stream item collection path command stream prepare

1 点の輪郭は 2 件とも線分を生成しない。命令を 2 件準備した時点では終端の確認が残る。
終端の確認は命令を追加せず、集計と最終命令番号を保持する。
処理件数の上限が 0 なら未処理の命令を読み取らない。
1 件ずつ処理した場合も、途中の中断状態を引き継ぐことで一括処理と同じ計画を得る。
集計値と実際の処理件数を別に検査し、件数が欠落した結果を計画の入力として受理しない。

命令の復元に失敗した場合は、準備処理が未処理の命令番号と原因を保持することを検査する。
先頭のタグが未知の値である場合、辺の所属輪郭が範囲外である場合、点列が未完成の場合を個別に扱う。

source policy coverage labels:

- path_command_stream_prepare_types_ok
- path_command_stream_prepare_initial_summary_ok
- path_command_stream_prepare_path_command_value_accessor_ok
- path_command_stream_prepare_single_command_classification_ok
- path_command_stream_prepare_step_completed_no_dummy_ok
- path_command_stream_prepare_step_uses_f5aw_once_ok
- path_command_stream_prepare_drain_terminal_variants_ok
- path_command_stream_prepare_drain_budget_no_step_ok
- path_command_stream_prepare_no_fallback_no_byte_backed_no_traversal_no_vec_no_raster

## 処理件数と終端の確認を区別する

neplg2:test
case: glyf_prepare_stream_counts_and_completion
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

fn commands %impure fn GuiSfntSimpleGlyphOutlineStorageCapacity impure fn i32 impure fn i32 GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagCompleteOwner \capacity\contour\first_tag:
    let limit gui_sfnt_simple_glyph_outline_storage_limit 1 1 1 2
    let skip GuiSfntSimpleGlyphPathCommandTag::SkipNoSegment
    let tag gui_sfnt_simple_glyph_path_command_tag_scalar_value &skip
    let storage:
        gui_sfnt_simple_glyph_outline_storage_alloc &capacity &limit |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 0 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot 5 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot -7 |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot contour |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot first_tag |> unwrap_ok
        |> gui_sfnt_simple_glyph_outline_storage_push_scalar_slot tag |> unwrap_ok
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner storage completed capacity

fn rejected_value %fn &GuiSfntSimpleGlyphOutlinePointStreamItemCollection fn &GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagCompleteOwner GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueError \source\owner:
    let initial gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_initial
    let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor 0 2
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_step source owner initial cursor
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareStepErrorKind::StreamStepFailed: unit
        _: assert false
    let step %GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandStreamStepError unwrap *field::get_ref &failure "step_error"
    match *field::get_ref &step "kind":
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandStreamStepErrorKind::PathCommandValueLookupFailed: unit
        _: assert false
    let saved %GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandStreamCursor *field::get_ref &step "cursor"
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor_next_index &saved
    unwrap *field::get_ref &step "value_error"

fn check_rejected_commands %impure fn &GuiSfntSimpleGlyphOutlinePointStreamItemCollection impure fn &GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagCompleteOwner unit \source\owner:
    let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_capacity source
    let bad_tag commands capacity 0 0
    let tag_failure rejected_value source &bad_tag
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_kind &tag_failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind::PathCommandTagReadFailed: unit
        _: assert false
    let tag_error %GuiSfntSimpleGlyphOutlinePathCommandTagReadError unwrap *field::get_ref &tag_failure "tag_error"
    match gui_sfnt_simple_glyph_outline_path_command_tag_read_error_kind &tag_error:
        GuiSfntSimpleGlyphOutlinePathCommandTagReadErrorKind::PathCommandTagScalarUnknown: unit
        _: assert false
    assert_eq 0 unwrap gui_sfnt_simple_glyph_outline_path_command_tag_read_error_scalar_value &tag_error
    gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage bad_tag
    let skip GuiSfntSimpleGlyphPathCommandTag::SkipNoSegment
    let bad_edge commands capacity 1 gui_sfnt_simple_glyph_path_command_tag_scalar_value &skip
    let edge_failure rejected_value source &bad_edge
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_kind &edge_failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind::EdgeOwnerReadFailed: unit
        _: assert false
    let edge_error %GuiSfntSimpleGlyphOutlineEdgeOwnerReadError unwrap *field::get_ref &edge_failure "edge_owner_error"
    match gui_sfnt_simple_glyph_outline_edge_owner_read_error_kind &edge_error:
        GuiSfntSimpleGlyphOutlineEdgeOwnerReadErrorKind::EdgeOwnerContourOutOfRange: unit
        _: assert false
    gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage bad_edge
    let limit gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 1
    let incomplete unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &limit
    let span_failure rejected_value &incomplete owner
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_value_error_kind &span_failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandValueErrorKind::ContourSpanSourceFailed: unit
        _: assert false
    let span_error %GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanError unwrap *field::get_ref &span_failure "span_error"
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_contour_span_error_kind &span_error:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionContourSpanErrorKind::CollectionIncomplete: unit
        _: assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free incomplete

fn check_interrupted %fn GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminal fn i32 unit \result\expected:
    match result:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminal::StepBudgetExhausted saved:
            let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload_summary &saved
            let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload_cursor &saved
            assert_eq expected gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload_emitted_count &saved
            assert_eq expected gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_total_count &summary
            assert_eq expected gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor_next_index &cursor
        _: assert false

fn check_invalid_count %fn &GuiSfntSimpleGlyphOutlinePointStreamItemCollection fn &GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathSinkActionPathCommandTagCompleteOwner fn i32 unit \source\owner\count:
    let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_initial
    let cursor gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor 0 2
    let payload gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload summary cursor count
    let bad GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminal::StepBudgetExhausted payload
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget source owner bad 1
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareStepErrorKind::InvalidEmittedCount: unit
        _: assert false

fn main %impure fn void i32 \void:
    let source single unwrap_ok gui_glyph_id_result 531
    let capacity gui_sfnt_simple_glyph_outline_point_stream_item_collection_capacity &source
    let skip GuiSfntSimpleGlyphPathCommandTag::SkipNoSegment
    let owner commands capacity 0 gui_sfnt_simple_glyph_path_command_tag_scalar_value &skip
    check_rejected_commands &source &owner
    let initial gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_initial
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_total_count &initial
    assert_eq -1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_last_path_command_index &initial
    let cursor unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_path_command_stream_cursor &source &owner 0
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget &source &owner initial cursor 0:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminal::StepBudgetExhausted empty:
            let blocked gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload_cursor &empty
            assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor_next_index &blocked
            assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload_emitted_count &empty
        _: assert false
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_step &source &owner initial cursor:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareStep::Prepared first:
            match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_step_prepared_action &first:
                GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareAction::CountedSkipNoSegment: unit
                _: assert false
            let summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_step_prepared_summary &first
            assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_skip_no_segment_count &summary
            assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_last_path_command_index &summary
        _: assert false
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget &source &owner initial cursor 2:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminal::StepBudgetExhausted pending:
            let collected gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload_summary &pending
            let position gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload_cursor &pending
            assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_total_count &collected
            assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor_next_index &position
            match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_step &source &owner collected position:
                GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareStep::Completed end:
                    let after gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_step_completed_summary &end
                    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_total_count &after
                    assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_last_path_command_index &after
                _: assert false
        _: assert false
    let finished unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget &source &owner initial cursor 3
    match finished:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminal::Completed complete:
            let counts gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload_summary &complete
            assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload_emitted_count &complete
            assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_skip_no_segment_count &counts
            assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_move_to_count &counts
            assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_line_to_count &counts
            assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary_quadratic_to_count &counts
        _: assert false
    let plan unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_from_prepare_drain_terminal finished
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_draw_count &plan
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_path_segment_capacity &plan
    let first unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget &source &owner initial cursor 1
    check_interrupted first 1
    let paused unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget &source &owner first 0
    check_interrupted paused 1
    let second unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget &source &owner paused 1
    check_interrupted second 2
    let last unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget &source &owner second 1
    let split unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_from_prepare_drain_terminal last
    assert_eq gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_total_count &plan gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_total_count &split
    assert_eq gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_emitted_count &plan gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_emitted_count &split
    assert_eq gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_last_path_command_index &plan gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_last_path_command_index &split
    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_skip_no_segment_count &split
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_path_segment_capacity &split
    let repeated unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget &source &owner last 8
    let again unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_from_prepare_drain_terminal repeated
    assert_eq 2 gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_emitted_count &again
    let prefix_summary gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_summary 1 0 0 0 1 0
    let later gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_stream_cursor 1 2
    let start gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_terminal_payload prefix_summary later 0
    let incomplete GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamPrepareDrainTerminal::StepBudgetExhausted start
    let suffix unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_prepare_drain_budget &source &owner incomplete 2
    let mismatch unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_from_prepare_drain_terminal suffix
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_command_stream_sink_plan_error_kind &mismatch:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathCommandStreamSinkPlanErrorKind::EmittedCountMismatch: unit
        _: assert false
    check_invalid_count &source &owner -1
    check_invalid_count &source &owner 1
    gui_sfnt_simple_glyph_outline_storage_free gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_path_command_tag_complete_owner_storage owner
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free source
    0
```
