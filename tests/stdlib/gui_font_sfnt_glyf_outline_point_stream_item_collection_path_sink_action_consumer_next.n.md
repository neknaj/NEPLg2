# GUI font SFNT glyf outline point stream item collection path sink action consumer next doctests

消費した処理だけを集計する。棄却された処理は後続の処理を持つ場合にも停止する。
終端に達した場合、集計済みの処理を重ねて適用しない。

source policy coverage labels:

- path_sink_action_consumer_item_next_continue_ok
- path_sink_action_consumer_item_next_end_ok
- path_sink_action_consumer_apply_advance_continue_saved_next_ok
- path_sink_action_consumer_apply_advance_terminal_ok
- path_sink_action_consumer_apply_advance_does_not_reinterpret_original_item_or_action
- path_sink_action_consumer_item_consume_once_keeps_apply_and_advance_ok
- path_sink_action_consumer_item_consume_once_error_propagates_ok
- path_sink_action_consumer_item_consume_once_no_vec_no_fallback_no_byte_backed_traversal

## 継続、中断、終端での次の処理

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

fn line %impure fn GuiGlyphId impure fn bool GuiSfntSimpleGlyphOutlinePointStreamItemCollection \glyph\on_curve:
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 2 2 2 4
    let limit gui_sfnt_simple_glyph_outline_point_stream_item_collection_limit 2
    let empty unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_alloc &capacity &limit
    let first gui_sfnt_simple_glyph_point glyph 0 3 -2 on_curve false
    let second gui_sfnt_simple_glyph_point glyph 1 8 4 true true
    let prefix unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push empty gui_sfnt_simple_glyph_outline_point_stream_item first
    unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_push prefix gui_sfnt_simple_glyph_outline_point_stream_item second

fn close_policy %fn void GuiSfntSimpleGlyphPathSinkPolicy \void:
    gui_sfnt_simple_glyph_path_sink_policy GuiSfntSimpleGlyphPathOffCurveStartPolicy::RejectUnsupported GuiSfntSimpleGlyphPathClosurePolicy::EmitCloseAfterFinalEvent

fn main %impure fn void i32 \void:
    let collection line unwrap_ok gui_glyph_id_result 517 true
    let policy close_policy
    let start unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_consumer_item &collection 0 &policy
    let state gui_sfnt_simple_glyph_path_sink_action_apply_state 4 3 2 1
    let first unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item_consume_once &collection state &start &policy
    let after gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_apply_state &first
    assert_eq 5 gui_sfnt_simple_glyph_path_sink_action_apply_state_emitted_event_count &after
    assert_eq 3 gui_sfnt_simple_glyph_path_sink_action_apply_state_reject_count &after
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item_next &collection &start &policy:
        GuiSfntSimpleGlyphPathSinkActionConsumerItemNext::Continue next:
            match gui_sfnt_simple_glyph_path_sink_action_consumer_item_action &next:
                GuiSfntSimpleGlyphPathSinkAction::NoAction: unit
                _: assert false
        _: assert false
    match gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_advance &first:
        GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::Continue following:
            let second unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item_consume_once &collection after &following &policy
            let later gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_apply_state &second
            assert_eq 5 gui_sfnt_simple_glyph_path_sink_action_apply_state_emitted_event_count &later
            assert_eq 2 gui_sfnt_simple_glyph_path_sink_action_apply_state_no_action_count &later
        _: assert false
    let reject GuiSfntSimpleGlyphPathSinkAction::Reject GuiSfntSimpleGlyphPathSinkRejectReason::UnsupportedOffCurveStart
    let denied gui_sfnt_simple_glyph_path_sink_action_consumer_item reject gui_sfnt_simple_glyph_path_sink_action_consumer_item_next &start
    let rejected gui_sfnt_simple_glyph_path_sink_action_consumer_item_apply state &denied
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_apply_advance &collection &rejected &policy:
        GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::Rejected reason:
            match reason:
                GuiSfntSimpleGlyphPathSinkRejectReason::UnsupportedOffCurveStart: unit
        _: assert false
    let terminal gui_sfnt_simple_glyph_path_sink_action_consumer_item GuiSfntSimpleGlyphPathSinkAction::NoAction GuiSfntSimpleGlyphPathSinkActionItemNext::EndContour
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item_next &collection &terminal &policy:
        GuiSfntSimpleGlyphPathSinkActionConsumerItemNext::EndContour: unit
        _: assert false
    let last unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item_consume_once &collection state &terminal &policy
    match gui_sfnt_simple_glyph_path_sink_action_consumer_consume_step_advance &last:
        GuiSfntSimpleGlyphPathSinkActionConsumerApplyAdvance::EndContour: unit
        _: assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free collection
    0
```
