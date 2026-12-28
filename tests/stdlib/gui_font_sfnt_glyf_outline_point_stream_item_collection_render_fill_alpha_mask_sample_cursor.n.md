# GUI font SFNT glyf outline point stream item collection render fill alpha mask sample cursor

標本の参照は位置を進めず、1 回の取得で 1 画素進む。
末尾の参照と完了時の所有権の返却を区別し、右隣の座標が i32 の上限を超える場合も検査する。

source policy coverage labels:

- render_fill_alpha_mask_sample_cursor_start_ok
- render_fill_alpha_mask_sample_cursor_completed_owner_invariant_ok
- render_fill_alpha_mask_sample_cursor_bounds_fail_closed_ok
- render_fill_alpha_mask_sample_cursor_position_overflow_checked_ok
- render_fill_alpha_mask_sample_cursor_read_alpha_ok
- render_fill_alpha_mask_sample_cursor_step_terminal_ok
- render_fill_alpha_mask_sample_cursor_recovery_free_ok
- render_fill_alpha_mask_sample_cursor_no_platform_no_command

## 標本の位置、末尾、座標の上限

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/frame" as @merge with tests
#import "core/field" as field
#import "core/gui/geometry" as *
#import "core/gui/render_style" as *
#import "core/result" as *
#import "core/test" as *

fn advance %impure fn GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCursor impure fn i32 impure fn i32 GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCursor \cursor\column\expected:
    let preview unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_read &cursor
    let position gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_position &preview
    assert_eq column x &position
    assert_eq 0 y &position
    assert_eq expected *field::get_ref &preview "alpha"
    match unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_step cursor:
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCursorTerminal::Sampled payload:
            let sample %GuiSfntSimpleGlyphRenderFillAlphaMaskSample *field::get_ref &payload "sample"
            assert_eq expected *field::get_ref &sample "alpha"
            gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_sampled_cursor payload
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCursorTerminal::Completed early:
            gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_free early
            test_fail "unexpected end of samples"

fn main %impure fn void i32 \void:
    let cursor unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_start test_fill GuiBlendMode::SourceOver
    let second advance cursor 0 63
    let end advance second 1 255
    match unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_read &end:
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCursorErrorKind::CellIndexOutOfRange: unit
        _: assert false
    match unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_step end:
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCursorTerminal::Completed mask:
            assert_eq 2 gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_cell_count &mask
            gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_free mask
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCursorTerminal::Sampled extra:
            gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_free gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_sampled_cursor extra
            assert false
    let config gui_sfnt_simple_glyph_render_fill_alpha_mask_config gui_point_new 2147483647 0 test_red GuiBlendMode::SourceOver
    let mask unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_start test_packed_cells 0 4 config
    let last unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_start mask
    let overflow advance last 2147483647 0
    let failure unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_step overflow
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCursorErrorKind::PositionXOverflow: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_error_cursor failure
    assert_eq 1 *field::get_ref &recovered "cell_index"
    gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_free recovered
    0
```
