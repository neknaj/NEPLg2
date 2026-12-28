# GUI font SFNT glyf outline point stream item collection path sink action consumer item doctests

先頭の処理は始点への移動である。保存した次の処理を別の字形の点列に適用すると、
字形の不一致を通知する。処理の終端では後続の点列を参照しない。

source policy coverage labels:

- path_sink_action_item_next_continue_ok
- path_sink_action_item_next_end_ok
- path_sink_action_consumer_item_keeps_action_and_next_ok
- path_sink_action_consumer_item_error_propagates_ok
- path_sink_action_consumer_item_no_vec_no_fallback_no_byte_backed_traversal

## 先頭の移動と末尾の閉路

neplg2:test
case: glyf_reject_foreign_contour_cursor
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
    let glyph unwrap_ok gui_glyph_id_result 515
    let collection line glyph true
    let policy close_policy
    let item unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_start_item &collection 0 &policy
    let consumer unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item &collection &item &policy
    match gui_sfnt_simple_glyph_path_sink_action_consumer_item_action &consumer:
        GuiSfntSimpleGlyphPathSinkAction::EmitEvent event:
            match gui_sfnt_simple_glyph_path_sink_event_kind &event:
                GuiSfntSimpleGlyphPathSinkEventKind::MoveTo: unit
                _: assert false
        _: assert false
    match gui_sfnt_simple_glyph_path_sink_action_consumer_item_next &consumer:
        GuiSfntSimpleGlyphPathSinkActionItemNext::Continue next:
            let step gui_sfnt_simple_glyph_path_sink_action_step_item_step &next
            match gui_sfnt_simple_glyph_path_sink_action_step_action &step:
                GuiSfntSimpleGlyphPathSinkAction::NoAction: unit
                _: assert false
        _: assert false
    let other line unwrap_ok gui_glyph_id_result 516 true
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_item_next &other &item &policy
    match gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_contour_step_error_kind &failure:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionPathContourStepErrorKind::CursorGlyphMismatch: unit
        _: assert false
    let last_cursor gui_sfnt_simple_glyph_path_contour_cursor glyph 0 1 GuiSfntSimpleGlyphPathSinkEventSlot::Second
    let tail gui_sfnt_simple_glyph_path_sink_action_cursor last_cursor GuiSfntSimpleGlyphPathSinkActionSlot::Tail
    let step unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step &collection tail &policy
    let last unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_step_item &collection &step &policy
    let terminal unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_path_sink_action_consumer_item &other &last &policy
    match gui_sfnt_simple_glyph_path_sink_action_consumer_item_action &terminal:
        GuiSfntSimpleGlyphPathSinkAction::CloseContour close:
            assert_eq 0 gui_sfnt_simple_glyph_path_contour_close_contour_index &close
        _: assert false
    match gui_sfnt_simple_glyph_path_sink_action_consumer_item_next &terminal:
        GuiSfntSimpleGlyphPathSinkActionItemNext::EndContour: unit
        _: assert false
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free other
    gui_sfnt_simple_glyph_outline_point_stream_item_collection_free collection
    0
```
