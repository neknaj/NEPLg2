# GUI font SFNT glyf outline point stream item collection render shadow source software drain

影が右端から 1 画素はみ出す描画先を拒否する。右端が一致する描画先では、
影の左上と透明な隣の画素、影の外側の画素を読み戻す。

source policy coverage labels:

- render_shadow_source_software_drain_start_cursor_owner_ok
- render_shadow_source_software_drain_no_pixel_write_yet_ok
- render_shadow_source_software_drain_paired_owner_recovery_ok
- render_shadow_source_software_drain_no_split_accessor_ok
- render_shadow_source_software_drain_private_command_validation_only_ok
- render_shadow_source_software_drain_lower_order_evidence_ok
- render_shadow_source_software_drain_registered_resource_revalidation_ok
- render_shadow_source_software_drain_command_payload_match_ok
- render_shadow_source_software_drain_checked_geometry_ok
- render_shadow_source_software_drain_surface_containment_ok
- render_shadow_source_software_drain_free_ok
- render_shadow_source_software_drain_completed_owner_pair_ok
- render_shadow_source_software_drain_step_budget_exhausted_ok
- render_shadow_source_software_drain_invalid_budget_error_ok
- render_shadow_source_software_drain_alpha_cell_borrow_only_ok
- render_shadow_source_software_drain_source_over_helper_ok
- render_shadow_source_software_drain_surface_write_recovery_ok
- render_shadow_source_software_drain_advance_after_write_ok
- render_shadow_source_software_drain_step_lower_order_evidence_ok
- render_shadow_source_software_drain_completed_dirty_region_ok
- render_shadow_source_software_drain_dirty_region_checked_ok
- render_shadow_source_software_drain_dirty_failure_owner_recovery_ok
- render_shadow_source_software_drain_dirty_read_before_finish_ok
- render_shadow_source_software_drain_no_dirty_fallback_ok
- render_shadow_source_software_drain_dirty_owner_bridge_ok
- render_shadow_source_software_drain_dirty_owner_bridge_failure_recovery_ok
- render_shadow_source_software_drain_dirty_owner_bridge_no_transport_ok
- render_shadow_source_software_drain_no_old_shadow_bridge_ok
- render_shadow_source_software_drain_no_target_platform_fallback

## 描画先の境界、更新領域、影の画素

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "alloc/gui/render2d" as *
#import "core/cast" as *
#import "core/field" as field
#import "core/gui/color" as *
#import "core/gui/dirty_region" as *
#import "core/gui/geometry" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let small unwrap_ok gui_rgba8888_software_surface_create 3 2
    let failure unwrap_err gui_sfnt_simple_glyph_render_shadow_source_software_drain_start test_shadow_prepared 6 small
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainErrorKind::SurfaceBoundsMismatch: unit
        _: assert false
    unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_software_drain_start_error_free failure
    let surface unwrap_ok gui_rgba8888_software_surface_create 4 2
    let initial unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_software_drain_start test_shadow_prepared 6 surface
    let next match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_software_drain_to_complete_budget initial 1:
        GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainTerminal::StepBudgetExhausted pending: pending
        GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainTerminal::Completed early:
            unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_software_drain_completed_owner_free early
            test_fail "expected a second pixel"
    assert_eq 1 gui_sfnt_simple_glyph_render_shadow_source_software_drain_cell_index &next
    match unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_software_drain_to_complete_budget next 1:
        GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainTerminal::Completed done:
            match gui_sfnt_simple_glyph_render_shadow_source_software_drain_completed_owner_dirty &done:
                DirtyRegion::Rect rect:
                    assert_eq 2 x &rect
                    assert_eq 1 y &rect
                    assert_eq 2 width &rect
                    assert_eq 1 height &rect
                _: assert false
            let pixels gui_sfnt_simple_glyph_render_shadow_source_software_drain_completed_owner_finish_surface done
            let outside unwrap_ok gui_rgba8888_software_surface_read_pixel &pixels 1 1
            let left unwrap_ok gui_rgba8888_software_surface_read_pixel &pixels 2 1
            let right unwrap_ok gui_rgba8888_software_surface_read_pixel &pixels 3 1
            let zero %u8 cast 0
            let full %u8 cast 255
            assert_eq zero a &outside
            assert_eq full a &left
            assert_eq full r &left
            assert_eq zero a &right
            unwrap_ok gui_rgba8888_software_surface_free pixels
        GuiSfntSimpleGlyphRenderShadowSourceSoftwareDrainTerminal::StepBudgetExhausted pending:
            unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_software_drain_owner_free pending
            assert false
    0
```
