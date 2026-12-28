# GUI font SFNT glyf outline point stream item collection render shadow source blur mask owner

左側 1 画素の 16 標本がすべて覆われている。半径 1 のぼかしでは 9 画素の平均を切り捨て、
拡張幅 1 の場合は近傍の最大値を採用する。元の領域の外側では被覆数 0 を使う。

source policy coverage labels:

- render_shadow_source_blur_mask_f5lm_authority_ok
- render_shadow_source_blur_mask_source_owner_invariant_ok
- render_shadow_source_blur_mask_shadow_shape_derivation_ok
- render_shadow_source_blur_mask_kernel_bounds_ok
- render_shadow_source_blur_mask_spread_max_filter_ok
- render_shadow_source_blur_mask_box_blur_ok
- render_shadow_source_blur_mask_out_of_source_zero_ok
- render_shadow_source_blur_mask_push_recovery_ok
- render_shadow_source_blur_mask_completion_raw_source_free_ok
- render_shadow_source_blur_mask_budget_progress_ok
- render_shadow_source_blur_mask_no_packed_render_platform

## 拡張とぼかしによる被覆数の差

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let blurred test_shadow_coverage 1 0 4
    assert_eq 16 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_read_source_cell_or_zero &blurred 0 0
    assert_eq 0 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_read_source_cell_or_zero &blurred -1 0
    assert_eq 0 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_read_source_cell_or_zero &blurred 0 1
    assert_eq 1 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_blurred_coverage &blurred 0 0
    assert_eq 1 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_blurred_coverage &blurred 1 0
    assert_eq 0 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_blurred_coverage &blurred 2 0
    let builder unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_build_owner_start blurred
    assert_eq 12 gui_sfnt_simple_glyph_render_shadow_source_blur_mask_build_owner_cells_cap &builder
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_build_owner_drain_to_complete_budget builder 12:
        GuiSfntSimpleGlyphRenderShadowSourceBlurMaskBuildTerminal::BlurMaskCompleted done:
            let shape gui_sfnt_simple_glyph_render_shadow_source_blur_mask_owner_shadow_shape &done
            assert_eq 4 gui_sfnt_simple_glyph_raster_coverage_shape_width_px &shape
            assert_eq 3 gui_sfnt_simple_glyph_raster_coverage_shape_height_px &shape
            assert_eq -2 gui_sfnt_simple_glyph_raster_coverage_shape_origin_x2 &shape
            assert_eq -2 gui_sfnt_simple_glyph_raster_coverage_shape_origin_y2 &shape
            assert_eq 12 gui_sfnt_simple_glyph_render_shadow_source_blur_mask_owner_cells_len &done
            gui_sfnt_simple_glyph_render_shadow_source_blur_mask_owner_free done
        GuiSfntSimpleGlyphRenderShadowSourceBlurMaskBuildTerminal::StepBudgetExhausted pending:
            gui_sfnt_simple_glyph_render_shadow_source_blur_mask_build_owner_free pending
            assert false
    let expanded test_shadow_coverage 0 1 4
    assert_eq 16 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_blurred_coverage &expanded 1 0
    assert_eq 0 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_blurred_coverage &expanded 2 0
    gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_owner_free expanded
    0
```
