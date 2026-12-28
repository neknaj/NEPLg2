# GUI font SFNT glyf outline point stream item collection render glyph paint binding

塗り専用の経路に影を含む設定を渡すと未対応の影を識別できる。
回収したマスクの原点と合成方法を指定して、同じ画素を再利用する。

source policy coverage labels:

- render_glyph_paint_config_ok
- render_glyph_paint_accept_fill_only_ok
- render_glyph_paint_reject_stroke_before_missing_fill_ok
- render_glyph_paint_reject_shadow_before_missing_fill_ok
- render_glyph_paint_reject_missing_fill_ok
- render_glyph_paint_lower_error_recovery_ok
- render_glyph_paint_no_platform_no_command

## 影を含む設定から塗りだけの設定へ変更

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/frame" as @merge with tests
#import "core/field" as field
#import "core/gui/geometry" as *
#import "core/gui/render_command" as *
#import "core/gui/render_style" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let origin gui_point_new 2 5
    let shade unwrap_ok gui_shadow_result gui_point_new 1 1 0 0 test_red
    let shadows gui_shadow_ref_single shade
    let layered unwrap_ok gui_glyph_paint_result some test_red none shadows GuiBlendMode::SourceOver
    let packed test_packed_cells 1 4
    let failure unwrap_err gui_sfnt_simple_glyph_render_glyph_paint_owner_start packed GuiSfntSimpleGlyphRenderGlyphPaintConfig origin layered
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderGlyphPaintStartErrorKind::UnsupportedShadowPaint: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_render_glyph_paint_start_error_packed_owner failure
    let paint unwrap_ok gui_glyph_paint_result some test_red none gui_shadow_ref_none GuiBlendMode::Copy
    let fill unwrap_ok gui_sfnt_simple_glyph_render_glyph_paint_owner_start recovered GuiSfntSimpleGlyphRenderGlyphPaintConfig origin paint
    let point gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_origin &fill
    assert_eq 2 x &point
    assert_eq 5 y &point
    assert_eq 2 gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_cell_count &fill
    match gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_blend &fill:
        GuiBlendMode::Copy: unit
        _: assert false
    gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_free fill
    0
```
