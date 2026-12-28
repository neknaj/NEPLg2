# GUI font SFNT glyf outline point stream item collection render shadow source coverage mask writer

1 画素当たりの標本数を 4 とし、被覆数 5 を拒否した時点の所有者を回収する。
1 画素だけの状態では完了せず、2 画素目を書き込むと指定した値を両方取得できる。

source policy coverage labels:

- render_shadow_source_coverage_mask_writer_f5lk_authority_ok
- render_shadow_source_coverage_mask_writer_no_second_config_ok
- render_shadow_source_coverage_mask_writer_edge_plan_revalidation_ok
- render_shadow_source_coverage_mask_writer_exact_cell_allocation_ok
- render_shadow_source_coverage_mask_writer_push_recovery_ok
- render_shadow_source_coverage_mask_writer_exact_completion_ok
- render_shadow_source_coverage_mask_writer_zero_edge_nonzero_cell_ok
- render_shadow_source_coverage_mask_writer_no_scan_blur_packed_render_platform

## 被覆数の範囲と書込みの再開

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
    let writer unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_start test_shadow_edges 0 0 2
    assert_eq 2 gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_cells_cap &writer
    let invalid unwrap_err gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_push_cell writer 5
    match gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_push_error_kind &invalid:
        GuiSfntSimpleGlyphRenderShadowSourceCoverageMaskErrorKind::CoverageExceedsMax: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_push_error_owner invalid
    assert_eq 0 gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_cells_len &recovered
    let first unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_push_cell recovered 3
    let next match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_complete first:
        GuiSfntSimpleGlyphRenderShadowSourceCoverageMaskCompletionTerminal::CoverageMaskIncomplete partial: partial
        GuiSfntSimpleGlyphRenderShadowSourceCoverageMaskCompletionTerminal::CoverageMaskCompleted early:
            gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_owner_free early
            test_fail "expected the second cell"
    let both unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_push_cell next 1
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_complete both:
        GuiSfntSimpleGlyphRenderShadowSourceCoverageMaskCompletionTerminal::CoverageMaskCompleted done:
            assert_eq 2 gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_owner_cells_len &done
            assert_eq 3 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_read_source_cell_or_zero &done 0 0
            assert_eq 1 unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_blur_mask_read_source_cell_or_zero &done 1 0
            gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_owner_free done
        GuiSfntSimpleGlyphRenderShadowSourceCoverageMaskCompletionTerminal::CoverageMaskIncomplete partial:
            gui_sfnt_simple_glyph_render_shadow_source_coverage_mask_writer_owner_free partial
            assert false
    0
```
