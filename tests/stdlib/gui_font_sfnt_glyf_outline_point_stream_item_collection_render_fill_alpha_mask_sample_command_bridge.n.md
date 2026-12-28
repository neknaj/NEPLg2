# GUI font SFNT glyf outline point stream item collection render fill alpha mask sample command bridge

透明、半透明、積のオーバーフローを区別し、先頭の標本と同じ座標と色を持つ命令を生成する。
未対応の合成方法では、拒否した標本の内容を確認してから所有者を解放する。

source policy coverage labels:

- render_fill_alpha_mask_sample_command_gui_paint_color_ok
- render_fill_alpha_mask_sample_command_source_over_only_ok
- render_fill_alpha_mask_sample_command_alpha_scale_checked_ok
- render_fill_alpha_mask_sample_command_alpha_zero_transparent_ok
- render_fill_alpha_mask_sample_command_fill_rect_ok
- render_fill_alpha_mask_sample_command_cursor_success_before_advance_ok
- render_fill_alpha_mask_sample_command_cursor_rejected_sample_recovery_ok
- render_fill_alpha_mask_sample_command_cursor_terminal_free_ok
- render_fill_alpha_mask_sample_command_no_platform_no_target_no_fallback

## アルファ値と 1 画素の矩形命令

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/frame" as @merge with tests
#import "core/cast" as *
#import "core/field" as field
#import "core/gui/color" as *
#import "core/gui/geometry" as *
#import "core/gui/render_command" as *
#import "core/gui/render_style" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    assert_eq 0 unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_command_scale_alpha 0 4 255
    assert_eq 127 unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_command_scale_alpha 2 4 255
    match unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_command_scale_alpha 2147483647 2147483647 2:
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCommandErrorKind::PaintAlphaMultiplyOverflow: unit
        _: assert false
    let cursor unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_start test_fill GuiBlendMode::SourceOver
    match unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_command_cursor_step cursor:
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCommandCursorTerminal::Command item:
            let command %RenderCommand *field::get_ref &item "command"
            match command:
                RenderCommand::FillRect draw:
                    let rect %GuiRect *field::get_ref &draw "rect"
                    let paint %GuiPaint *field::get_ref &draw "paint"
                    let color gui_paint_color &paint
                    let expected %u8 cast 63
                    assert_eq expected a &color
                    assert_eq 0 x &rect
                    assert_eq 0 y &rect
                    assert_eq 1 width &rect
                    assert_eq 1 height &rect
                _: assert false
            let next gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_command_cursor_command_cursor item
            let sample unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_read &next
            assert_eq 255 *field::get_ref &sample "alpha"
            gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_free next
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCommandCursorTerminal::Completed early:
            gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_free early
            assert false
    let copy unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_cursor_start test_fill GuiBlendMode::Copy
    let failure unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_command_cursor_step copy
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCommandCursorErrorKind::CommandFailed reason:
            match reason:
                GuiSfntSimpleGlyphRenderFillAlphaMaskSampleCommandErrorKind::UnsupportedBlendMode: unit
                _: assert false
        _: assert false
    let rejected %Option GuiSfntSimpleGlyphRenderFillAlphaMaskSample *field::get_ref &failure "rejected_sample"
    match rejected:
        Option::Some sample:
            assert_eq 63 *field::get_ref &sample "alpha"
        Option::None: assert false
    gui_sfnt_simple_glyph_render_fill_alpha_mask_sample_command_cursor_error_free failure
    0
```
