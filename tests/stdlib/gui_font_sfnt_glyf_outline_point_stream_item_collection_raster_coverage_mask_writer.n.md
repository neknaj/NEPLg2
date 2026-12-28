# GUI font SFNT glyf outline point stream item collection raster coverage mask writer

画素数と画素あたりの標本数を別に検査する。設定の不備と被覆数の上限超過で所有者を回収し、
記録済みの画素を保持したまま残りを確定する。

source policy coverage labels:

- raster_coverage_config_shape_ok
- raster_coverage_shape_validation_order_ok
- raster_coverage_start_validation_order_ok
- raster_coverage_edge_storage_revalidation_ok
- raster_coverage_owner_recovery_ok
- raster_coverage_push_validation_order_ok
- raster_coverage_completion_free_ok
- raster_coverage_no_fallback_no_scan_no_render

## 標本数の上限と範囲外の被覆数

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
    let large gui_sfnt_simple_glyph_raster_coverage_config 0 0 1 1 46341 1
    match unwrap_err gui_sfnt_simple_glyph_raster_coverage_shape_from_config &large:
        GuiSfntSimpleGlyphRasterCoverageStartErrorKind::CoverageMaxOverflow: unit
        _: assert false
    let valid gui_sfnt_simple_glyph_raster_coverage_config 0 0 1 1 46340 1
    let bound unwrap_ok gui_sfnt_simple_glyph_raster_coverage_shape_from_config &valid
    assert_eq 2147395600 gui_sfnt_simple_glyph_raster_coverage_shape_coverage_max &bound
    let budget gui_sfnt_simple_glyph_raster_coverage_config 0 0 2 1 2 1
    let denied unwrap_err gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_start test_vertical_edges budget
    match *field::get_ref &denied "kind":
        GuiSfntSimpleGlyphRasterCoverageStartErrorKind::CellCountLimitExceeded: unit
        _: assert false
    let edges gui_sfnt_simple_glyph_raster_coverage_start_error_edge_owner denied
    let initial unwrap_ok gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_start edges gui_sfnt_simple_glyph_raster_coverage_config 0 0 2 1 2 2
    let left unwrap_ok gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_push_cell initial 0
    let rejected unwrap_err gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_push_cell left 5
    match *field::get_ref &rejected "kind":
        GuiSfntSimpleGlyphRasterCoveragePushErrorKind::CoverageExceedsMax: unit
        _: assert false
    let retry gui_sfnt_simple_glyph_raster_coverage_push_error_owner rejected
    assert_eq 1 gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_cells_len &retry
    let full unwrap_ok gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_push_cell retry 4
    let extra unwrap_err gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_push_cell full 1
    match *field::get_ref &extra "kind":
        GuiSfntSimpleGlyphRasterCoveragePushErrorKind::MaskFull: unit
        _: assert false
    match unwrap_ok gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_complete gui_sfnt_simple_glyph_raster_coverage_push_error_owner extra:
        GuiSfntSimpleGlyphRasterCoverageCompletionTerminal::CoverageMaskCompleted done:
            assert_eq 2 gui_sfnt_simple_glyph_raster_coverage_mask_owner_cells_len &done
            gui_sfnt_simple_glyph_raster_coverage_mask_owner_free done
        GuiSfntSimpleGlyphRasterCoverageCompletionTerminal::CoverageMaskIncomplete partial:
            gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_free partial
            assert false
    0
```
