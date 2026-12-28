# GUI font SFNT glyf outline point stream item collection render shadow source sample cursor

字形の原点から右下へ 1 画素移した影を走査する。先頭の参照と取得は同じ値を返す。
末尾では次の標本の参照を拒否し、完了処理で元の合成順の所有者を返す。

source policy coverage labels:

- render_shadow_source_sample_cursor_f5lp_authority_ok
- render_shadow_source_sample_cursor_order_error_evidence_ok
- render_shadow_source_sample_cursor_shadow_shape_storage_ok
- render_shadow_source_sample_cursor_position_checked_ok
- render_shadow_source_sample_cursor_read_alpha_ok
- render_shadow_source_sample_cursor_order_metadata_ok
- render_shadow_source_sample_cursor_step_terminal_ok
- render_shadow_source_sample_cursor_recovery_free_ok
- render_shadow_source_sample_cursor_no_command_resource_platform

## 影の標本に保持する描画位置と順序

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "core/field" as field
#import "core/gui/geometry" as *
#import "core/result" as *
#import "core/test" as *

fn take_sample %impure fn GuiSfntSimpleGlyphRenderShadowSourceSampleCursor impure fn i32 impure fn i32 GuiSfntSimpleGlyphRenderShadowSourceSampleCursor \cursor\column\alpha:
    let preview unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_read &cursor
    let point gui_sfnt_simple_glyph_render_shadow_source_sample_position &preview
    assert_eq column x &point
    assert_eq 1 y &point
    assert_eq alpha *field::get_ref &preview "alpha"
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_step cursor:
        GuiSfntSimpleGlyphRenderShadowSourceSampleCursorTerminal::Sampled item:
            let sample %GuiSfntSimpleGlyphRenderShadowSourceSample *field::get_ref &item "sample"
            assert_eq alpha *field::get_ref &sample "alpha"
            assert_eq 255 *field::get_ref &sample "alpha_max"
            assert_eq 0 *field::get_ref &sample "shadow_order"
            assert_eq 1 *field::get_ref &sample "source_order"
            gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_sampled_cursor item
        GuiSfntSimpleGlyphRenderShadowSourceSampleCursorTerminal::Completed early:
            gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_free early
            test_fail "expected another sample"

fn main %impure fn void i32 \void:
    let cursor unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_start test_shadow_order
    let second take_sample cursor 2 255
    let end take_sample second 3 0
    match unwrap_err gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_read &end:
        GuiSfntSimpleGlyphRenderShadowSourceSampleCursorErrorKind::CellIndexOutOfRange: unit
        _: assert false
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_step end:
        GuiSfntSimpleGlyphRenderShadowSourceSampleCursorTerminal::Completed order:
            unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_invariants &order
            gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_free order
        GuiSfntSimpleGlyphRenderShadowSourceSampleCursorTerminal::Sampled extra:
            gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_free gui_sfnt_simple_glyph_render_shadow_source_sample_cursor_sampled_cursor extra
            assert false
    0
```
