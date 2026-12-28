# GUI font SFNT glyf outline point stream item collection render shadow source composition order

影の配置座標には元の字形の原点と影の移動量を加算する。
影と字形の順番を逆にした場合は、影の順番の不一致を識別する。

source policy coverage labels:

- render_shadow_source_composition_order_f5lo_authority_ok
- render_shadow_source_composition_order_context_metadata_ok
- render_shadow_source_composition_order_packed_invariant_ok
- render_shadow_source_composition_order_edge_error_evidence_ok
- render_shadow_source_composition_order_source_over_ok
- render_shadow_source_composition_order_shadow_before_source_ok
- render_shadow_source_composition_order_completed_invariant_ok
- render_shadow_source_composition_order_recovery_free_ok
- render_shadow_source_composition_order_no_fill_stroke_render_platform

## 影と元の字形の合成順

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "core/gui/geometry" as *
#import "core/gui/render_style" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let valid test_shadow_order
    unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_invariants &valid
    let point gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_source_placement_origin &valid
    assert_eq 2 x &point
    assert_eq 1 y &point
    assert_eq 0 gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_shadow_extent &valid
    assert_eq 0 gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_shadow_order &valid
    assert_eq 1 gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_source_order &valid
    gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_free valid
    let offset gui_point_new 1 1
    let reversed gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner test_shadow_mask point offset 0 test_red GuiBlendMode::SourceOver 1 0
    match unwrap_err gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_invariants &reversed:
        GuiSfntSimpleGlyphRenderShadowSourceCompositionOrderStartErrorKind::ShadowOrderMismatch: unit
        _: assert false
    gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner_free reversed
    0
```
