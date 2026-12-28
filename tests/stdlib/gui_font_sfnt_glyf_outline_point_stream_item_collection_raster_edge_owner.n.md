# GUI font SFNT glyf outline point stream item collection raster edge owner

垂直な線分を 1 本記録した領域を受け取る。処理回数が 0 の場合は読み進めず、
再開時には 5 個の値から両端の座標を復元する。

source policy coverage labels:

- raster_edge_owner_types_ok
- raster_edge_owner_start_validation_order_ok
- raster_edge_owner_error_recovery_ok
- raster_edge_owner_scalar_read_contract_ok
- raster_edge_owner_record_parsing_ok
- raster_edge_owner_budget_progress_guard_ok
- raster_edge_owner_push_failure_recovery_ok
- raster_edge_owner_free_contract_ok
- raster_edge_owner_no_fallback_no_byte_backed_no_traversal_no_render

## 辺の復元と中断位置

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
    let initial unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_edge_drain_owner_start test_vertical_writer
    let suspended unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_edge_drain_to_complete_budget initial 0
    let retry match suspended:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionRasterEdgeDrainTerminal::StepBudgetExhausted held: held
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionRasterEdgeDrainTerminal::RasterEdgesCompleted unexpected:
            gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_edge_owner_free unexpected
            test_fail "expected an unconsumed edge"
    assert_eq 0 *field::get_ref &retry "scalar_index"
    assert_eq 0 *field::get_ref &retry "edge_count"
    match unwrap_ok gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_edge_drain_to_complete_budget retry 1:
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionRasterEdgeDrainTerminal::RasterEdgesCompleted owner:
            assert_eq 5 *field::get_ref &owner "scalar_count"
            assert_eq 1 *field::get_ref &owner "line_edge_count"
            assert_eq 0 *field::get_ref &owner "quadratic_edge_count"
            assert_eq 1 gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_edge_owner_edges_len &owner
            let writer unwrap_ok gui_sfnt_simple_glyph_raster_coverage_mask_writer_owner_start owner gui_sfnt_simple_glyph_raster_coverage_config 0 0 2 1 2 2
            let scan unwrap_ok gui_sfnt_simple_glyph_raster_coverage_scan_owner_start writer GuiSfntSimpleGlyphRasterCoverageScanConfig 1
            match unwrap_ok gui_sfnt_simple_glyph_raster_coverage_scan_owner_read_edge &scan 0:
                GuiSfntSimpleGlyphRasterEdge::Line segment:
                    assert_eq 2 *field::get_ref &segment "start_x2"
                    assert_eq 0 *field::get_ref &segment "start_y2"
                    assert_eq 2 *field::get_ref &segment "end_x2"
                    assert_eq 2 *field::get_ref &segment "end_y2"
                _: assert false
            match unwrap_err gui_sfnt_simple_glyph_raster_coverage_scan_owner_read_edge &scan 1:
                GuiSfntSimpleGlyphRasterCoverageScanErrorKind::EdgeIndexOutOfRange: unit
                _: assert false
            gui_sfnt_simple_glyph_raster_coverage_scan_owner_free scan
        GuiSfntSimpleGlyphOutlinePointStreamItemCollectionRasterEdgeDrainTerminal::StepBudgetExhausted unfinished:
            gui_sfnt_simple_glyph_outline_point_stream_item_collection_raster_edge_drain_owner_free unfinished
            assert false
    0
```
