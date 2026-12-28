# GUI font SFNT glyf outline point stream item collection render fill alpha mask software drain

幅 1 の描画先への書込みを拒否して、未変更の画素と命令を回収する。
幅を 2 にして 1 画素ずつ描画した結果について、更新領域と各画素のアルファ値を検査する。

source policy coverage labels:

- render_fill_alpha_mask_software_drain_start_cursor_owner_ok
- render_fill_alpha_mask_software_drain_no_pixel_write_yet_ok
- render_fill_alpha_mask_software_drain_paired_owner_recovery_ok
- render_fill_alpha_mask_software_drain_no_split_accessor_ok
- render_fill_alpha_mask_software_drain_private_command_validation_only_ok
- render_fill_alpha_mask_software_drain_registered_resource_revalidation_ok
- render_fill_alpha_mask_software_drain_command_payload_match_ok
- render_fill_alpha_mask_software_drain_checked_geometry_ok
- render_fill_alpha_mask_software_drain_surface_containment_ok
- render_fill_alpha_mask_software_drain_completed_owner_pair_ok
- render_fill_alpha_mask_software_drain_step_budget_exhausted_ok
- render_fill_alpha_mask_software_drain_invalid_budget_error_ok
- render_fill_alpha_mask_software_drain_alpha_cell_borrow_only_ok
- render_fill_alpha_mask_software_drain_source_over_helper_ok
- render_fill_alpha_mask_software_drain_surface_write_recovery_ok
- render_fill_alpha_mask_software_drain_advance_after_write_ok
- render_fill_alpha_mask_software_drain_completed_dirty_region_ok
- render_fill_alpha_mask_software_drain_dirty_region_checked_ok
- render_fill_alpha_mask_software_drain_dirty_failure_owner_recovery_ok
- render_fill_alpha_mask_software_drain_dirty_read_before_finish_ok
- render_fill_alpha_mask_software_drain_no_dirty_fallback_ok
- render_fill_alpha_mask_software_drain_dirty_owner_bridge_ok
- render_fill_alpha_mask_software_drain_dirty_owner_bridge_failure_recovery_ok
- render_fill_alpha_mask_software_drain_dirty_owner_bridge_no_transport_ok
- render_fill_alpha_mask_software_drain_no_old_fillrect_bridge_ok
- render_fill_alpha_mask_software_drain_no_target_platform_fallback

## 描画領域の検査と途中再開

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/frame" as @merge with tests
#import "alloc/gui/render2d" as *
#import "core/cast" as *
#import "core/field" as field
#import "core/gui/color" as *
#import "core/gui/dirty_region" as *
#import "core/gui/geometry" as *
#import "core/result" as *
#import "core/test" as *

fn recover %impure fn GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandOwner impure fn GuiRgba8888SoftwareSurfaceOwner GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandOwner \prepared\surface:
    let untouched unwrap_ok gui_rgba8888_software_surface_read_pixel &surface 0 0
    let zero %u8 cast 0
    assert_eq zero a &untouched
    unwrap_ok gui_rgba8888_software_surface_free surface
    prepared

fn main %impure fn void i32 \void:
    let small unwrap_ok gui_rgba8888_software_surface_create 1 1
    let failure unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_start test_prepared 7 small
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainErrorKind::SurfaceBoundsMismatch: unit
        _: assert false
    let rejected gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_start_error_rejected failure
    let prepared gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_rejected_with rejected @recover
    let surface unwrap_ok gui_rgba8888_software_surface_create 2 1
    let initial unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_start prepared surface
    assert_eq 0 gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_cell_index &initial
    let next match unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_to_complete_budget initial 1:
        GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainTerminal::StepBudgetExhausted partial: partial
        GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainTerminal::Completed early:
            unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_completed_owner_free early
            test_fail "unexpected end of mask"
    assert_eq 1 gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_cell_index &next
    match unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_to_complete_budget next 1:
        GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainTerminal::Completed done:
            match gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_completed_owner_dirty &done:
                DirtyRegion::Rect rect:
                    assert_eq 0 x &rect
                    assert_eq 0 y &rect
                    assert_eq 2 width &rect
                    assert_eq 1 height &rect
                _: assert false
            let pixels gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_completed_owner_finish_surface done
            let left unwrap_ok gui_rgba8888_software_surface_read_pixel &pixels 0 0
            let right unwrap_ok gui_rgba8888_software_surface_read_pixel &pixels 1 0
            let full %u8 cast 255
            let quarter %u8 cast 63
            assert_eq quarter a &left
            assert_eq full a &right
            assert_eq full r &right
            unwrap_ok gui_rgba8888_software_surface_free pixels
        GuiSfntSimpleGlyphRenderFillAlphaMaskSoftwareDrainTerminal::StepBudgetExhausted pending:
            unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_software_drain_owner_free pending
            assert false
    0
```
