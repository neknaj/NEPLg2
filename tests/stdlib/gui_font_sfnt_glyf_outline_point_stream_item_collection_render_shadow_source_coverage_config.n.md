# GUI font SFNT glyf outline point stream item collection render shadow source coverage config

2 画素の領域で画素数の上限だけを 1 とし、元の被覆計算のエラー種別を確認する。
上限が 2 なら、原点と移動量の和が i32 の範囲を超えた場合を別に識別できる。

source policy coverage labels:

- render_shadow_source_coverage_config_ok
- render_shadow_source_coverage_shape_validation_ok
- render_shadow_source_coverage_lower_error_mapping_ok
- render_shadow_source_coverage_source_metadata_revalidated_ok
- render_shadow_source_coverage_canonical_source_shape_ok
- render_shadow_source_coverage_source_placement_origin_checked_ok
- render_shadow_source_coverage_shadow_extent_stored_ok
- render_shadow_source_coverage_recovery_free_ok
- render_shadow_source_coverage_no_mask_resource_platform_compositor

## 画素数の上限と影の配置

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "core/field" as field
#import "core/gui/geometry" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let request test_shadow_request gui_point_new 1 0 0 0
    let limited GuiSfntSimpleGlyphRenderShadowSourceCoverageConfig gui_sfnt_simple_glyph_raster_coverage_config 0 0 2 1 2 1
    let failure unwrap_err gui_sfnt_simple_glyph_render_shadow_source_coverage_owner_start request limited
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderShadowSourceCoverageStartErrorKind::CoverageCellCountLimitExceeded: unit
        _: assert false
    let lower %Option GuiSfntSimpleGlyphRasterCoverageStartErrorKind *field::get_ref &failure "coverage_error"
    match lower:
        Option::Some cause:
            match cause:
                GuiSfntSimpleGlyphRasterCoverageStartErrorKind::CellCountLimitExceeded: unit
                _: assert false
        Option::None: assert false
    gui_sfnt_simple_glyph_render_shadow_source_coverage_start_error_free failure
    let edge test_shadow_request gui_point_new 2147483647 0 0 0
    let config GuiSfntSimpleGlyphRenderShadowSourceCoverageConfig gui_sfnt_simple_glyph_raster_coverage_config 0 0 2 1 2 2
    let overflow unwrap_err gui_sfnt_simple_glyph_render_shadow_source_coverage_owner_start edge config
    match *field::get_ref &overflow "kind":
        GuiSfntSimpleGlyphRenderShadowSourceCoverageStartErrorKind::ShadowOffsetXOverflow: unit
        _: assert false
    let shape %Option GuiSfntSimpleGlyphRasterCoverageShape *field::get_ref &overflow "source_shape"
    assert is_some shape
    gui_sfnt_simple_glyph_render_shadow_source_coverage_start_error_free overflow
    let valid test_shadow_source 1 2 2
    let point %GuiPoint *field::get_ref &valid "source_placement_origin"
    assert_eq 2 x &point
    assert_eq 1 y &point
    assert_eq 3 *field::get_ref &valid "shadow_extent"
    gui_sfnt_simple_glyph_render_shadow_source_coverage_owner_free valid
    0
```
