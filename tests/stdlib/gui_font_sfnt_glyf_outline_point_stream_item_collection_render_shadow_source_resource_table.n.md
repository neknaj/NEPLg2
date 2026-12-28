# GUI font SFNT glyf outline point stream item collection render shadow source resource table

容量 1 の表に 2 個の異なる識別子で影を登録する。
先に登録した資源を解放した後も記録を検索でき、その識別子の再登録を拒否する。

source policy coverage labels:

- render_shadow_source_resource_table_record_ok
- render_shadow_source_resource_table_metadata_only_ok
- render_shadow_source_resource_table_register_owner_pair_ok
- render_shadow_source_resource_table_lower_order_evidence_ok
- render_shadow_source_resource_table_nonzero_id_ok
- render_shadow_source_resource_table_reservation_revalidated_ok
- render_shadow_source_resource_table_metadata_match_ok
- render_shadow_source_resource_table_duplicate_reject_ok
- render_shadow_source_resource_table_lookup_metadata_ok
- render_shadow_source_resource_table_push_failure_pair_recovery_ok
- render_shadow_source_resource_table_free_ok
- render_shadow_source_resource_table_no_command_platform_compositor

## 資源表を拡張した後の検索と重複拒否

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "core/field" as field
#import "core/gui/render_command" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn inspect %impure fn GuiSfntSimpleGlyphRenderShadowSourceResourceTableOwner impure fn GuiSfntSimpleGlyphRenderShadowSourceRegisteredResourceOwner i32 \table\resource:
    assert_eq 2 gui_sfnt_simple_glyph_render_shadow_source_resource_table_len &table
    let second gui_sfnt_simple_glyph_render_shadow_source_registered_resource_owner_record &resource
    assert_eq 8 gui_sfnt_simple_glyph_render_shadow_source_resource_record_mask_raw &second
    match gui_sfnt_simple_glyph_render_shadow_source_resource_table_lookup &table alpha_mask_id_new 7:
        Option::Some record:
            assert_eq 7 gui_sfnt_simple_glyph_render_shadow_source_resource_record_mask_raw &record
            assert_eq 2 gui_sfnt_simple_glyph_render_shadow_source_resource_record_cell_count &record
            assert_eq 0 gui_sfnt_simple_glyph_render_shadow_source_resource_record_shadow_order &record
            assert_eq 1 gui_sfnt_simple_glyph_render_shadow_source_resource_record_source_order &record
        Option::None: assert false
    gui_sfnt_simple_glyph_render_shadow_source_registered_resource_owner_free resource
    let failure unwrap_err gui_sfnt_simple_glyph_render_shadow_source_resource_table_register table test_shadow_reservation 7
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderShadowSourceResourceTableRegisterErrorKind::DuplicateMaskId: unit
        _: assert false
    gui_sfnt_simple_glyph_render_shadow_source_resource_table_register_error_free failure
    0

fn extend %impure fn GuiSfntSimpleGlyphRenderShadowSourceResourceTableOwner impure fn GuiSfntSimpleGlyphRenderShadowSourceRegisteredResourceOwner i32 \table\resource:
    assert_eq 1 gui_sfnt_simple_glyph_render_shadow_source_resource_table_len &table
    gui_sfnt_simple_glyph_render_shadow_source_registered_resource_owner_free resource
    let second unwrap_ok gui_sfnt_simple_glyph_render_shadow_source_resource_table_register table test_shadow_reservation 8
    gui_sfnt_simple_glyph_render_shadow_source_resource_table_registration_owner_with second @inspect

fn main %impure fn void i32 \void:
    gui_sfnt_simple_glyph_render_shadow_source_resource_table_registration_owner_with test_shadow_registration 7 @extend
```
