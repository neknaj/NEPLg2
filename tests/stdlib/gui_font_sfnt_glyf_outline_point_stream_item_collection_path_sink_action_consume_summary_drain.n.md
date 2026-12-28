# GUI font SFNT glyf outline point stream item collection path sink action consume summary drain doctests

1 点の輪郭には、描画を省略する 2 件の命令と、各命令の後続処理がある。
最初の 1 件を適用した後、残りの件数が 0 以下なら状態を保持する。
指定された件数を消費した時点で輪郭が完結する場合は完了を優先する。

source policy coverage labels:

- path_sink_action_consume_summary_advance_once_continue_ok
- path_sink_action_consume_summary_advance_once_terminal_ok
- path_sink_action_consume_summary_advance_once_uses_f5aj_ok
- path_sink_action_consume_summary_drain_budget_zero_negative_ok
- path_sink_action_consume_summary_drain_budget_continue_recurses_ok
- path_sink_action_start_consume_summary_drain_uses_f5ak_ok
- path_sink_action_consume_summary_drain_no_vec_no_fallback_no_byte_backed_traversal

## 処理上限での中断と再開

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as *
#import "core/gui/font" as *
#import "core/result" as *
#import "core/test" as *

fn single %impure fn GuiGlyphId GuiSfntSimpleGlyphOutlinePointStreamItemCollection \glyph:
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 1 1 1 2
    let limit gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 1
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &limit
    let point gui_sfnt_simple_glyph_point glyph 0 5 -7 true true
    unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item point

fn close_policy %fn void GuiSfntSimpleGlyphPathSinkPolicy \void:
    gui_sfnt_simple_glyph_path_sink_policy GuiSfntSimpleGlyphPathOffCurveStartPolicy::RejectUnsupported GuiSfntSimpleGlyphPathClosurePolicy::EmitCloseAfterFinalEvent

fn paused %fn GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryDrain GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummary \drain:
    match drain:
        GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryDrain::StepBudgetExhausted saved: saved
        _: test_fail "expected a suspended contour"

fn main %impure fn void i32 \void:
    let collection single unwrap_ok gui_glyph_id_result 519
    let policy close_policy
    let first unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consume_summary &collection gui_sfnt_simple_glyph_path_sink_action_apply_state_new 0 &policy
    let blocked paused unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_consume_summary_drain_budget &collection &first &policy -1
    let same paused unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_consume_summary_drain_budget &collection &blocked &policy 0
    let initial gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_state &same
    assert_eq 1 gui_sfnt_simple_glyph_path_sink_action_apply_state_emitted_event_count &initial
    assert_eq 0 gui_sfnt_simple_glyph_path_sink_action_apply_state_no_action_count &initial
    let later paused unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_consume_summary_drain_budget &collection &same &policy 2
    let pending gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_state &later
    assert_eq 2 gui_sfnt_simple_glyph_path_sink_action_apply_state_emitted_event_count &pending
    assert_eq 1 gui_sfnt_simple_glyph_path_sink_action_apply_state_no_action_count &pending
    assert_eq 0 gui_sfnt_simple_glyph_path_sink_action_apply_state_close_contour_count &pending
    let terminal unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_consume_summary_drain_budget &collection &later &policy 1
    match terminal:
        GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryDrain::EndContour final:
            let done gui_sfnt_simple_glyph_path_sink_action_consumer_consume_summary_state &final
            assert_eq 2 gui_sfnt_simple_glyph_path_sink_action_apply_state_emitted_event_count &done
            assert_eq 1 gui_sfnt_simple_glyph_path_sink_action_apply_state_close_contour_count &done
            match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_consume_summary_advance_once &collection &final &policy:
                GuiSfntSimpleGlyphPathSinkActionConsumerConsumeSummaryAdvance::EndContour: unit
                _: assert false
        _: assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free collection
    0
```
