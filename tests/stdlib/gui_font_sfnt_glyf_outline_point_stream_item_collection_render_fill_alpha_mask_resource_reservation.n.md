# GUI font SFNT glyf outline point stream item collection render fill alpha mask resource reservation

識別子 0 を拒否した後に同じマスクを回収し、正の識別子で予約する。
同じ識別子でも Copy 合成を指定すると、合成方法を理由に拒否する。

source policy coverage labels:

- render_fill_alpha_mask_resource_reservation_config_ok
- render_fill_alpha_mask_resource_reservation_internal_owner_ok
- render_fill_alpha_mask_resource_reservation_mask_id_checked_ok
- render_fill_alpha_mask_resource_reservation_owner_invariant_ok
- render_fill_alpha_mask_resource_reservation_source_over_only_ok
- render_fill_alpha_mask_resource_reservation_rect_paint_metadata_ok
- render_fill_alpha_mask_resource_reservation_recovery_ok
- render_fill_alpha_mask_resource_reservation_free_ok
- render_fill_alpha_mask_resource_reservation_no_command_no_platform_no_fallback

## 識別子と合成方法の検査

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/frame" as @merge with tests
#import "core/field" as field
#import "core/gui/render_command" as *
#import "core/gui/render_style" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let mask test_fill GuiBlendMode::SourceOver
    let zero GuiSfntSimpleGlyphRenderFillAlphaMaskResourceReservationConfig alpha_mask_id_new 0
    let invalid unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_reservation_owner_start mask zero
    match *field::get_ref &invalid "kind":
        GuiSfntSimpleGlyphRenderFillAlphaMaskResourceReservationStartErrorKind::InvalidMaskId: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_reservation_start_error_owner invalid
    let config GuiSfntSimpleGlyphRenderFillAlphaMaskResourceReservationConfig alpha_mask_id_new 1
    let valid unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_reservation_owner_start recovered config
    let id gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_reservation_owner_mask_id &valid
    assert_eq 1 alpha_mask_id_raw &id
    gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_reservation_owner_free valid
    let copy test_fill GuiBlendMode::Copy
    let rejected unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_reservation_owner_start copy config
    match *field::get_ref &rejected "kind":
        GuiSfntSimpleGlyphRenderFillAlphaMaskResourceReservationStartErrorKind::UnsupportedBlendMode: unit
        _: assert false
    gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_reservation_start_error_free rejected
    0
```
