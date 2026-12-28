# 点の読取りと列要素への変換の診断を区別する

点を 1 件読み取っても位置が 0 から進まない読取り結果を作り、列要素への変換が失敗することを確認する。
次に、正しい読取り結果に位置が進まない列要素を対応させる。診断を組み立てる関数を同一モジュールで直接呼び、どちらの段階で位置が失われたかを元の値から判別できることを検査する。

neplg2:test
case: glyf_preserve_stalled_point_steps
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/glyf" as @merge
#import "core/gui/font" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn next_point %fn &GuiSfntSimpleGlyphOutlinePointReadStep i32 \step:
    let cursor gui_sfnt_simple_glyph_outline_point_read_step_next_cursor step
    gui_sfnt_simple_glyph_outline_point_read_cursor_next_point_index &cursor

fn main %fn void i32 \void:
    let glyph unwrap_ok gui_glyph_id_result 536
    let bounds gui_sfnt_glyph_bounds glyph 0 0 10 12
    let topology gui_sfnt_simple_glyph_topology glyph bounds 1 1 0 0 0
    let capacity gui_sfnt_simple_glyph_outline_storage_capacity glyph 1 1 1 1 2
    let start gui_sfnt_simple_glyph_outline_point_read_cursor 0
    let next gui_sfnt_simple_glyph_outline_point_read_cursor 1
    let point gui_sfnt_simple_glyph_point glyph 0 5 7 true true
    let stalled gui_sfnt_simple_glyph_outline_point_read_step GuiSfntSimpleGlyphOutlinePointReadStepStatus::Point start start some point
    let failure unwrap_err gui_sfnt_simple_glyph_outline_point_stream_item_step_from_point_step &stalled
    let read_error gui_sfnt_simple_glyph_outline_point_read_drain_error_step_invariant start capacity topology stalled
    match gui_sfnt_simple_glyph_outline_point_read_drain_error_kind &read_error:
        GuiSfntSimpleGlyphOutlinePointReadDrainErrorKind::StepInvariantInvalid: unit
        _: assert false
    assert is_none gui_sfnt_simple_glyph_outline_point_read_drain_error_step_error &read_error
    let saved unwrap gui_sfnt_simple_glyph_outline_point_read_drain_error_step &read_error
    assert_eq 0 next_point &saved
    let old_point unwrap gui_sfnt_simple_glyph_outline_point_read_step_point &saved
    assert_eq 5 gui_sfnt_simple_glyph_point_x &old_point
    let conversion gui_sfnt_simple_glyph_outline_point_stream_item_drain_error_item_step_convert_failed start capacity topology stalled failure
    match gui_sfnt_simple_glyph_outline_point_stream_item_drain_error_kind &conversion:
        GuiSfntSimpleGlyphOutlinePointStreamItemDrainErrorKind::ItemStepConvertFailed: unit
        _: assert false
    assert is_none gui_sfnt_simple_glyph_outline_point_stream_item_drain_error_item_step &conversion
    let cause unwrap gui_sfnt_simple_glyph_outline_point_stream_item_drain_error_item_step_error &conversion
    match gui_sfnt_simple_glyph_outline_point_stream_item_step_error_kind &cause:
        GuiSfntSimpleGlyphOutlinePointStreamItemStepErrorKind::PointStepInvariantInvalid: unit
        _: assert false
    let rejected gui_sfnt_simple_glyph_outline_point_stream_item_step_error_step &cause
    assert_eq 0 next_point &rejected
    let valid gui_sfnt_simple_glyph_outline_point_read_step GuiSfntSimpleGlyphOutlinePointReadStepStatus::Point start next some point
    let converted unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_step_from_point_step &valid
    let item unwrap gui_sfnt_simple_glyph_outline_point_stream_item_step_item &converted
    let incomplete gui_sfnt_simple_glyph_outline_point_stream_item_step GuiSfntSimpleGlyphOutlinePointStreamItemStepStatus::Item start start some item
    let inconsistent gui_sfnt_simple_glyph_outline_point_stream_item_drain_error_item_step_invariant start capacity topology valid incomplete
    match gui_sfnt_simple_glyph_outline_point_stream_item_drain_error_kind &inconsistent:
        GuiSfntSimpleGlyphOutlinePointStreamItemDrainErrorKind::ItemStepInvariantInvalid: unit
        _: assert false
    assert is_none gui_sfnt_simple_glyph_outline_point_stream_item_drain_error_item_step_error &inconsistent
    let point_step unwrap gui_sfnt_simple_glyph_outline_point_stream_item_drain_error_point_step &inconsistent
    let item_step unwrap gui_sfnt_simple_glyph_outline_point_stream_item_drain_error_item_step &inconsistent
    let actual gui_sfnt_simple_glyph_outline_point_stream_item_step_next_cursor &item_step
    assert_eq 1 next_point &point_step
    assert_eq 0 gui_sfnt_simple_glyph_outline_point_read_cursor_next_point_index &actual
    0
```
