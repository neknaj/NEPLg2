# GUI font SFNT glyf outline point stream item collection raster coverage scan converter

各画素の 4 標本から右に伸ばした半直線と、画素境界の縦線との交差回数を求める。
左側の 4 標本には交差があり、右側からは交差しない。途中で停止しても次の画素から再開する。

source policy coverage labels:

- raster_coverage_scan_start_validation_ok
- raster_coverage_scan_shape_revalidation_ok
- raster_coverage_scan_cell_index_bounds_ok
- raster_coverage_scan_line_crossing_ok
- raster_coverage_scan_quadratic_segment_policy_ok
- raster_coverage_scan_cell_sampling_ok
- raster_coverage_scan_push_budget_completion_ok
- raster_coverage_scan_no_fallback_no_render

## 境界の両側にある 2 画素を走査する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/raster" as @merge with tests
#import "core/field" as field
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let error unwrap_err gui_sfnt_simple_glyph_raster_coverage_scan_owner_start test_coverage_writer GuiSfntSimpleGlyphRasterCoverageScanConfig 0
    match *field::get_ref &error "kind":
        GuiSfntSimpleGlyphRasterCoverageScanStartErrorKind::InvalidQuadraticSegmentCount: unit
        _: assert false
    let writer gui_sfnt_simple_glyph_raster_coverage_scan_start_error_writer error
    let scan unwrap_ok gui_sfnt_simple_glyph_raster_coverage_scan_owner_start writer GuiSfntSimpleGlyphRasterCoverageScanConfig 1
    match unwrap_err gui_sfnt_simple_glyph_raster_coverage_scan_owner_read_edge &scan 1:
        GuiSfntSimpleGlyphRasterCoverageScanErrorKind::EdgeIndexOutOfRange: unit
        _: assert false
    assert_eq 4 unwrap_ok gui_sfnt_simple_glyph_raster_coverage_scan_owner_cell_coverage &scan
    let first unwrap_ok gui_sfnt_simple_glyph_raster_coverage_scan_owner_drain_to_complete_budget scan 1
    let partial match first:
        GuiSfntSimpleGlyphRasterCoverageScanTerminal::StepBudgetExhausted saved: saved
        GuiSfntSimpleGlyphRasterCoverageScanTerminal::CoverageScanCompleted unexpected:
            gui_sfnt_simple_glyph_raster_coverage_mask_owner_free unexpected
            test_fail "expected the second pixel"
    assert_eq 1 gui_sfnt_simple_glyph_raster_coverage_scan_owner_writer_written_cell_count &partial
    assert_eq 0 unwrap_ok gui_sfnt_simple_glyph_raster_coverage_scan_owner_cell_coverage &partial
    match unwrap_ok gui_sfnt_simple_glyph_raster_coverage_scan_owner_drain_to_complete_budget partial 1:
        GuiSfntSimpleGlyphRasterCoverageScanTerminal::CoverageScanCompleted done:
            assert_eq 2 gui_sfnt_simple_glyph_raster_coverage_mask_owner_cells_len &done
            gui_sfnt_simple_glyph_raster_coverage_mask_owner_free done
        GuiSfntSimpleGlyphRasterCoverageScanTerminal::StepBudgetExhausted rest:
            gui_sfnt_simple_glyph_raster_coverage_scan_owner_free rest
            assert false
    0
```
