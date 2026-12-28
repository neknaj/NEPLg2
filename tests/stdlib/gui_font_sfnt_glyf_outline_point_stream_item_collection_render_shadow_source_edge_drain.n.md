# GUI font SFNT glyf outline point stream item collection render shadow source edge drain

最初の 3 個の値から現在位置を復元する。移動だけでは辺は増えず、
残りの 3 個の値を読んだ時点で 1 本の直線が登録される。

source policy coverage labels:

- render_shadow_source_edge_context_ok
- render_shadow_source_edge_no_double_writer_owner_ok
- render_shadow_source_edge_revalidates_context_ok
- render_shadow_source_edge_shape_arithmetic_ok
- render_shadow_source_edge_path_sink_scalar_drain_ok
- render_shadow_source_edge_skip_tag_rejected_ok
- render_shadow_source_edge_empty_owner_ok
- render_shadow_source_edge_recovery_free_ok
- render_shadow_source_edge_no_mask_scan_blur_resource_platform_compositor

## 移動命令と線分命令の境界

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
    let initial unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_edge_owner_start test_shadow_source 0 0 2
    let first unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_edge_drain_to_complete_budget initial 1
    let partial match first:
        GuiSfntSimpleGlyphRenderShadowSourceEdgeDrainTerminal::StepBudgetExhausted pending: pending
        GuiSfntSimpleGlyphRenderShadowSourceEdgeDrainTerminal::Completed early:
            gui_sfnt_simple_glyph_render_shadow_source_edge_owner_free early
            test_fail "expected a line after move"
    assert_eq 3 *field::get_ref &partial "scalar_index"
    assert_eq 1 *field::get_ref &partial "move_to_count"
    assert_eq 0 *field::get_ref &partial "edge_count"
    assert_eq 2 *field::get_ref &partial "current_x2"
    assert_eq 0 *field::get_ref &partial "current_y2"
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_edge_drain_to_complete_budget partial 1:
        GuiSfntSimpleGlyphRenderShadowSourceEdgeDrainTerminal::Completed done:
            assert_eq 6 *field::get_ref &done "scalar_count"
            assert_eq 1 gui_sfnt_simple_glyph_render_shadow_source_edge_owner_edge_count &done
            assert_eq 1 gui_sfnt_simple_glyph_render_shadow_source_edge_owner_edges_len &done
            assert_eq 1 gui_sfnt_simple_glyph_render_shadow_source_edge_owner_edges_cap &done
            assert_eq 1 *field::get_ref &done "line_edge_count"
            assert_eq 0 *field::get_ref &done "quadratic_edge_count"
            gui_sfnt_simple_glyph_render_shadow_source_edge_owner_free done
        GuiSfntSimpleGlyphRenderShadowSourceEdgeDrainTerminal::StepBudgetExhausted pending:
            gui_sfnt_simple_glyph_render_shadow_source_edge_drain_owner_free pending
            assert false
    0
```
