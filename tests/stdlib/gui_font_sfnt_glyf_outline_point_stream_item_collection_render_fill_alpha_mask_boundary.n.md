# GUI font SFNT glyf outline point stream item collection render fill alpha mask boundary

画素数に合う長さと容量の領域を用意し、アルファ値の上限だけを 0 とする。
失敗した入力を回収して 2 画素の格納を確認する。正常時には原点、寸法、色、合成方法を比較する。

source policy coverage labels:

- render_fill_alpha_mask_config_ok
- render_fill_alpha_mask_shape_alpha_revalidation_ok
- render_fill_alpha_mask_fill_paint_blend_preserved_ok
- render_fill_alpha_mask_owner_handoff_ok
- render_fill_alpha_mask_recovery_ok
- render_fill_alpha_mask_free_ok
- render_fill_alpha_mask_no_platform_no_command

## マスクの整合性と塗りの引継ぎ

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as vec
#import "alloc/gui/font/sfnt/test/frame" as @merge with tests
#import "core/cast" as *
#import "core/gui/color" as *
#import "core/gui/geometry" as *
#import "core/gui/render_command" as *
#import "core/gui/render_style" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/collections/vec" as { Vec }

fn main %impure fn void i32 \void:
    let shape gui_sfnt_simple_glyph_raster_coverage_shape 0 0 2 1 2 4 2
    let cells %Vec i32 unwrap_ok vec::with_capacity 2
    let first unwrap_ok vec::push cells 0
    let both unwrap_ok vec::push first 0
    let invalid gui_sfnt_simple_glyph_raster_packed_mask_owner test_vertical_edges shape both 2 0
    let origin gui_point_new 3 7
    let config gui_sfnt_simple_glyph_render_fill_alpha_mask_config origin test_red GuiBlendMode::Copy
    let failure unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_start invalid config
    match gui_sfnt_simple_glyph_render_fill_alpha_mask_start_error_kind &failure:
        GuiSfntSimpleGlyphRenderFillAlphaMaskStartErrorKind::InvalidAlphaMax: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_render_fill_alpha_mask_start_error_packed_owner failure
    assert_eq 2 gui_sfnt_simple_glyph_raster_packed_mask_owner_alpha_cells_len &recovered
    gui_sfnt_simple_glyph_raster_packed_mask_owner_free recovered
    let mask unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_start test_packed_cells 1 4 config
    let point gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_origin &mask
    let size gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_size &mask
    assert_eq 3 x &point
    assert_eq 7 y &point
    assert_eq 2 width &size
    assert_eq 1 height &size
    assert_eq 2 gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_cell_count &mask
    assert_eq 2 gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_alpha_cells_len &mask
    assert_eq 255 gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_alpha_max &mask
    match gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_blend &mask:
        GuiBlendMode::Copy: unit
        _: assert false
    let paint gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_fill_paint &mask
    let color gui_paint_color &paint
    let full %u8 cast 255
    let zero %u8 cast 0
    assert_eq full r &color
    assert_eq zero g &color
    assert_eq full a &color
    gui_sfnt_simple_glyph_render_fill_alpha_mask_owner_free mask
    0
```
