# GUI font SFNT glyf outline point stream item collection render shadow source coverage scan converter

二次曲線の分割数 0 を拒否して所有者を回収する。縦線を挟む 2 画素について、
走査中に算出した被覆数と完了後に読み出した値が一致する。

source policy coverage labels:

- render_shadow_source_coverage_scan_f5ll_writer_authority_ok
- render_shadow_source_coverage_scan_config_shape_start_validation_ok
- render_shadow_source_coverage_scan_cell_bounds_ok
- render_shadow_source_coverage_scan_edge_read_revalidation_ok
- render_shadow_source_coverage_scan_line_quadratic_crossing_ok
- render_shadow_source_coverage_scan_push_recovery_ok
- render_shadow_source_coverage_scan_budget_completion_progress_ok
- render_shadow_source_coverage_scan_zero_edge_nonzero_cell_ok
- render_shadow_source_coverage_scan_no_generic_scan_packed_blur_render_platform

## 走査の再開時に 2 画素目を処理する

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
    let writer unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_start test_shadow_edges 0 0 2
    let failure unwrap_err gui_sfnt_simple_glyph_render_shadow_source_coverage_scan_owner_start writer GuiSfntSimpleGlyphRenderShadowSourceCoverageScanConfig 0
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderShadowSourceCoverageScanStartErrorKind::InvalidQuadraticSegmentCount: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_render_shadow_source_coverage_scan_start_error_writer failure
    let cursor unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_scan_owner_start recovered GuiSfntSimpleGlyphRenderShadowSourceCoverageScanConfig 1
    assert_eq 4 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_scan_owner_cell_coverage &cursor
    let partial match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_scan_owner_drain_to_complete_budget cursor 1:
        GuiSfntSimpleGlyphRenderShadowSourceCoverageScanTerminal::StepBudgetExhausted stopped: stopped
        GuiSfntSimpleGlyphRenderShadowSourceCoverageScanTerminal::CoverageScanCompleted early:
            gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_owner_free early
            test_fail "expected one pending cell"
    assert_eq 1 gui_sfnt_simple_glyph_render_shadow_source_coverage_scan_owner_writer_written_cell_count &partial
    assert_eq 0 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_scan_owner_cell_coverage &partial
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_scan_owner_drain_to_complete_budget partial 1:
        GuiSfntSimpleGlyphRenderShadowSourceCoverageScanTerminal::CoverageScanCompleted done:
            assert_eq 4 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_read_source_cell_or_zero &done 0 0
            assert_eq 0 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_read_source_cell_or_zero &done 1 0
            gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_owner_free done
        GuiSfntSimpleGlyphRenderShadowSourceCoverageScanTerminal::StepBudgetExhausted rest:
            gui_sfnt_simple_glyph_render_shadow_source_coverage_scan_owner_free rest
            assert false
    0
```
