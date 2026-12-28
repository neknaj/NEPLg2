# GUI font SFNT glyf outline point stream item collection render fill alpha mask resource prepared command

登録後に表を解放しても、命令の識別子と矩形は資源の記録と一致する。
別の識別子を持つ記録を組み合わせた場合は、命令生成を拒否し、資源を回収できる。

source policy coverage labels:

- render_fill_alpha_mask_resource_prepared_command_owner_pair_ok
- render_fill_alpha_mask_resource_prepared_command_no_raw_command_escape_ok
- render_fill_alpha_mask_resource_prepared_command_record_revalidation_ok
- render_fill_alpha_mask_resource_prepared_command_record_equality_ok
- render_fill_alpha_mask_resource_prepared_command_source_over_inherited_ok
- render_fill_alpha_mask_resource_prepared_command_record_mismatch_fail_closed_ok
- render_fill_alpha_mask_resource_prepared_command_error_recovery_ok
- render_fill_alpha_mask_resource_prepared_command_free_ok
- render_fill_alpha_mask_resource_prepared_command_no_stream_no_platform_no_fallback

## 記録と描画命令の対応

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/frame" as @merge with tests
#import "core/field" as field
#import "core/gui/geometry" as *
#import "core/gui/render_command" as *
#import "core/result" as *
#import "core/test" as *

fn release_rejected %impure fn GuiSfntSimpleGlyphRenderFillAlphaMaskRegisteredResourceOwner i32 \resource:
    let record gui_sfnt_simple_glyph_render_fill_alpha_mask_registered_resource_owner_record &resource
    let id gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_mask_raw &record
    gui_sfnt_simple_glyph_render_fill_alpha_mask_registered_resource_owner_free resource
    id

fn main %impure fn void i32 \void:
    let prepared test_prepared 17
    let record gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_prepared_command_owner_record &prepared
    assert_eq 17 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_mask_raw &record
    assert_eq 2 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_width_px &record
    assert_eq 1 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_height_px &record
    assert_eq 2 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_cell_count &record
    assert_eq 255 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_alpha_max &record
    let command %RenderCommand *field::get_ref &prepared "command"
    match command:
        RenderCommand::AlphaMaskRect draw:
            let id alpha_mask_rect_command_mask_id &draw
            let rect alpha_mask_rect_command_rect &draw
            assert_eq 17 alpha_mask_id_raw &id
            assert_eq 2 width &rect
            assert_eq 1 height &rect
        _: assert false
    gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_prepared_command_owner_free prepared
    let mismatch gui_sfnt_simple_glyph_render_fill_alpha_mask_registered_resource_owner test_reservation 18 record
    let failure unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_registered_resource_prepare_command mismatch
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderFillAlphaMaskResourcePreparedCommandErrorKind::ResourceRecordMismatch: unit
        _: assert false
    let rejected gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_prepared_command_error_rejected failure
    assert_eq 17 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_prepared_command_rejected_with rejected @release_rejected
    0
```
