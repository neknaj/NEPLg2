# GUI font SFNT glyf outline point stream item collection render shadow source sample command bridge

描画位置に影の移動量を一度だけ反映する。先頭の画素には不透明な赤、
隣の画素には透明な赤を割り当てる。未対応の合成方法では元の標本を確認できる。

source policy coverage labels:

- render_shadow_source_sample_command_f5lq_authority_ok
- render_shadow_source_sample_command_order_error_evidence_ok
- render_shadow_source_sample_command_source_over_only_ok
- render_shadow_source_sample_command_alpha_scale_checked_ok
- render_shadow_source_sample_command_alpha_zero_transparent_ok
- render_shadow_source_sample_command_fill_rect_ok
- render_shadow_source_sample_command_conversion_before_advance_ok
- render_shadow_source_sample_command_rejected_sample_recovery_ok
- render_shadow_source_sample_command_terminal_free_ok
- render_shadow_source_sample_command_no_resource_platform_compositor

## 影の標本から矩形命令を生成する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "core/cast" as *
#import "core/field" as field
#import "core/gui/color" as *
#import "core/gui/geometry" as *
#import "core/gui/render_command" as *
#import "core/gui/render_style" as *
#import "core/result" as *
#import "core/test" as *

fn draw_one %impure fn GuiSfntSimpleGlyphRenderShadowSourceSampleCursor impure fn i32 impure fn u8 GuiSfntSimpleGlyphRenderShadowSourceSampleCursor \cursor\column\expected:
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_sample_command_cursor_step cursor:
        GuiSfntSimpleGlyphRenderShadowSourceSampleCommandCursorTerminal::Command item:
            let command %RenderCommand *field::get_ref &item "command"
            match command:
                RenderCommand::FillRect draw:
                    let rect %GuiRect *field::get_ref &draw "rect"
                    let paint %GuiPaint *field::get_ref &draw "paint"
                    let color gui_paint_color &paint
                    let red %u8 cast 255
                    assert_eq red r &color
                    assert_eq expected a &color
                    assert_eq column x &rect
                    assert_eq 1 y &rect
                    assert_eq 1 width &rect
                    assert_eq 1 height &rect
                _: assert false
            gui_sfnt_simple_glyph_render_shadow_source_sample_command_cursor_command_cursor item
        GuiSfntSimpleGlyphRenderShadowSourceSampleCommandCursorTerminal::Completed early:
            gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_free early
            test_fail "expected a shadow command"

fn main %impure fn void i32 \void:
    let start unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_start test_shadow_order
    let full %u8 cast 255
    let zero %u8 cast 0
    let second draw_one start 2 full
    let end draw_one second 3 zero
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_sample_command_cursor_step end:
        GuiSfntSimpleGlyphRenderShadowSourceSampleCommandCursorTerminal::Completed done:
            gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_free done
        GuiSfntSimpleGlyphRenderShadowSourceSampleCommandCursorTerminal::Command extra:
            gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_free gui_sfnt_simple_glyph_render_shadow_source_sample_command_cursor_command_cursor extra
            assert false
    let sample gui_sfnt_simple_glyph_render_shadow_source_sample gui_point_new 7 1 3 4 test_red GuiBlendMode::Copy 0 1
    let failure unwrap_err gui_sfnt_simple_glyph_render_shadow_source_sample_render_command &sample
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderShadowSourceSampleCommandErrorKind::UnsupportedBlendMode: unit
        _: assert false
    let rejected %GuiSfntSimpleGlyphRenderShadowSourceSample *field::get_ref &failure "rejected_sample"
    assert_eq 3 *field::get_ref &rejected "alpha"
    assert_eq 4 *field::get_ref &rejected "alpha_max"
    0
```
