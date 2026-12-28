# GUI font SFNT glyf outline point stream item collection render shadow source packed mask owner

上限 0 と積が i32 を超える上限をそれぞれ拒否し、同じ被覆領域を回収する。
上限 255 の場合は、被覆数 4 と 0 が各画素のアルファ値 255 と 0 に対応する。

source policy coverage labels:

- render_shadow_source_packed_mask_f5ln_authority_ok
- render_shadow_source_packed_mask_config_alpha_ok
- render_shadow_source_packed_mask_blur_owner_invariant_ok
- render_shadow_source_packed_mask_exact_alpha_allocation_ok
- render_shadow_source_packed_mask_raw_cell_read_ok
- render_shadow_source_packed_mask_alpha_scale_ok
- render_shadow_source_packed_mask_push_recovery_ok
- render_shadow_source_packed_mask_completion_raw_blur_free_ok
- render_shadow_source_packed_mask_completed_invariant_ok
- render_shadow_source_packed_mask_budget_progress_ok
- render_shadow_source_packed_mask_no_generic_stroke_render_platform

## アルファ値の上限と 2 画素の正規化

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "core/field" as field
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let invalid unwrap_err gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_start test_unblurred GuiSfntSimpleGlyphRenderShadowSourcePackedMaskConfig 0
    match *field::get_ref &invalid "kind":
        GuiSfntSimpleGlyphRenderShadowSourcePackedMaskStartErrorKind::InvalidAlphaMax: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_render_shadow_source_packed_mask_start_error_blur_owner invalid
    let overflow unwrap_err gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_start recovered GuiSfntSimpleGlyphRenderShadowSourcePackedMaskConfig 2147483647
    match *field::get_ref &overflow "kind":
        GuiSfntSimpleGlyphRenderShadowSourcePackedMaskStartErrorKind::AlphaScaleOverflow: unit
        _: assert false
    let source gui_sfnt_simple_glyph_render_shadow_source_packed_mask_start_error_blur_owner overflow
    let initial unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_start source GuiSfntSimpleGlyphRenderShadowSourcePackedMaskConfig 255
    let left unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_read_coverage_cell &initial
    assert_eq 4 left
    assert_eq 255 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_normalize_alpha &initial left
    let next unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_step initial
    let right unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_read_coverage_cell &next
    assert_eq 0 right
    assert_eq 0 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_normalize_alpha &next right
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_drain_to_complete_budget next 1:
        GuiSfntSimpleGlyphRenderShadowSourcePackedMaskPackTerminal::PackedMaskCompleted done:
            assert_eq 2 gui_sfnt_simple_glyph_render_shadow_source_packed_mask_owner_alpha_cells_len &done
            assert_eq 2 gui_sfnt_simple_glyph_render_shadow_source_packed_mask_owner_cell_count &done
            gui_sfnt_simple_glyph_render_shadow_source_packed_mask_owner_free done
        GuiSfntSimpleGlyphRenderShadowSourcePackedMaskPackTerminal::StepBudgetExhausted partial:
            gui_sfnt_simple_glyph_render_shadow_source_packed_mask_pack_owner_free partial
            assert false
    0
```
