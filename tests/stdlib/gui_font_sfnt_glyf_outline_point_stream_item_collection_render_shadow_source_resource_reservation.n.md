# GUI font SFNT glyf outline point stream item collection render shadow source resource reservation

無効な識別子を拒否してから同じ影を再予約する。
合成順が不正な場合は予約処理のエラーと、元の順序検査で得た理由をともに保持する。

source policy coverage labels:

- render_shadow_source_resource_reservation_f5lp_authority_ok
- render_shadow_source_resource_reservation_config_owner_error_ok
- render_shadow_source_resource_reservation_mask_id_checked_ok
- render_shadow_source_resource_reservation_order_error_evidence_ok
- render_shadow_source_resource_reservation_shadow_storage_ok
- render_shadow_source_resource_reservation_source_over_only_ok
- render_shadow_source_resource_reservation_rect_checked_ok
- render_shadow_source_resource_reservation_paint_order_metadata_ok
- render_shadow_source_resource_reservation_recovery_free_ok
- render_shadow_source_resource_reservation_no_command_table_platform_compositor

## 予約の識別子と合成順の不一致

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "core/field" as field
#import "core/gui/geometry" as *
#import "core/gui/render_command" as *
#import "core/gui/render_style" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let invalid GuiSfntSimpleGlyphRenderShadowSourceResourceReservationConfig alpha_mask_id_new 0
    let failure unwrap_err gui_sfnt_simple_glyph_render_shadow_source_resource_reservation_owner_start test_shadow_order invalid
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderShadowSourceResourceReservationStartErrorKind::InvalidMaskId: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_render_shadow_source_resource_reservation_start_error_owner failure
    let config GuiSfntSimpleGlyphRenderShadowSourceResourceReservationConfig alpha_mask_id_new 3
    let reservation unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_resource_reservation_owner_start recovered config
    let id gui_sfnt_simple_glyph_render_shadow_source_resource_reservation_owner_mask_id &reservation
    assert_eq 3 alpha_mask_id_raw &id
    gui_sfnt_simple_glyph_render_shadow_source_resource_reservation_owner_free reservation
    let origin gui_point_new 2 1
    let offset gui_point_new 1 1
    let wrong gui_sfnt_simple_glyph_render_shadow_source_composition_order_owner test_shadow_mask origin offset 0 test_red GuiBlendMode::SourceOver 0 0
    let rejected unwrap_err gui_sfnt_simple_glyph_render_shadow_source_resource_reservation_owner_start wrong config
    match *field::get_ref &rejected "kind":
        GuiSfntSimpleGlyphRenderShadowSourceResourceReservationStartErrorKind::CompositionOrderInvariantFailed: unit
        _: assert false
    let lower %Option GuiSfntSimpleGlyphRenderShadowSourceCompositionOrderStartErrorKind *field::get_ref &rejected "order_error"
    match lower:
        Option::Some kind:
            match kind:
                GuiSfntSimpleGlyphRenderShadowSourceCompositionOrderStartErrorKind::SourceOrderMismatch: unit
                _: assert false
        Option::None: assert false
    gui_sfnt_simple_glyph_render_shadow_source_resource_reservation_start_error_free rejected
    0
```
