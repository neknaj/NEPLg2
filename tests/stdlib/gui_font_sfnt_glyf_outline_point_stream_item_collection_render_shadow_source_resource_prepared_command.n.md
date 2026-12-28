# GUI font SFNT glyf outline point stream item collection render shadow source resource prepared command

同じ識別子、矩形、色、画素数を持つ資源記録でも、合成順だけが異なる場合は命令を生成できない。
一致する場合には影の移動量を反映した矩形を受け取る。

source policy coverage labels:

- render_shadow_source_resource_prepared_command_owner_pair_ok
- render_shadow_source_resource_prepared_command_no_raw_command_escape_ok
- render_shadow_source_resource_prepared_command_lower_order_evidence_ok
- render_shadow_source_resource_prepared_command_record_revalidation_ok
- render_shadow_source_resource_prepared_command_record_equality_ok
- render_shadow_source_resource_prepared_command_order_metadata_ok
- render_shadow_source_resource_prepared_command_source_over_inherited_ok
- render_shadow_source_resource_prepared_command_record_mismatch_fail_closed_ok
- render_shadow_source_resource_prepared_command_error_recovery_ok
- render_shadow_source_resource_prepared_command_free_ok
- render_shadow_source_resource_prepared_command_no_stream_platform_compositor

## 影の合成順を含む資源記録の照合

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
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let prepared test_shadow_prepared 9
    let record gui_sfnt_simple_glyph_render_shadow_source_resource_prepared_command_owner_record &prepared
    assert_eq 9 gui_sfnt_simple_glyph_render_shadow_source_resource_record_mask_raw &record
    assert_eq 0 gui_sfnt_simple_glyph_render_shadow_source_resource_record_shadow_order &record
    assert_eq 1 gui_sfnt_simple_glyph_render_shadow_source_resource_record_source_order &record
    let command %RenderCommand *field::get_ref &prepared "command"
    match command:
        RenderCommand::AlphaMaskRect mask:
            let id alpha_mask_rect_command_mask_id &mask
            let rect alpha_mask_rect_command_rect &mask
            assert_eq 9 alpha_mask_id_raw &id
            assert_eq 2 x &rect
            assert_eq 1 y &rect
            assert_eq 2 width &rect
            assert_eq 1 height &rect
        _: assert false
    gui_sfnt_simple_glyph_render_shadow_source_resource_prepared_command_owner_free prepared
    let id gui_sfnt_simple_glyph_render_shadow_source_resource_record_mask_id &record
    let rect gui_sfnt_simple_glyph_render_shadow_source_resource_record_rect &record
    let paint gui_sfnt_simple_glyph_render_shadow_source_resource_record_paint &record
    let reversed gui_sfnt_simple_glyph_render_shadow_source_resource_record id rect paint 2 1 2 255 1 0
    let resource gui_sfnt_simple_glyph_render_shadow_source_registered_resource_owner test_shadow_reservation 9 reversed
    let failure unwrap_err gui_sfnt_simple_glyph_render_shadow_source_registered_resource_prepare_command resource
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderShadowSourceResourcePreparedCommandErrorKind::ResourceRecordMismatch: unit
        _: assert false
    gui_sfnt_simple_glyph_render_shadow_source_resource_prepared_command_error_free failure
    0
```
