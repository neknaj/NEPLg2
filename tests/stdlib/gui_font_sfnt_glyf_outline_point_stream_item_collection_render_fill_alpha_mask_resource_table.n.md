# GUI font SFNT glyf outline point stream item collection render fill alpha mask resource table

表の検索結果を登録済みの資源と比較する。重複登録を拒否した後も表は 1 件のままで、
回収した予約を別の空の表に登録できる。

source policy coverage labels:

- render_fill_alpha_mask_resource_table_record_ok
- render_fill_alpha_mask_resource_table_metadata_only_ok
- render_fill_alpha_mask_resource_table_register_owner_pair_ok
- render_fill_alpha_mask_resource_table_nonzero_id_ok
- render_fill_alpha_mask_resource_table_reservation_revalidated_ok
- render_fill_alpha_mask_resource_table_metadata_match_ok
- render_fill_alpha_mask_resource_table_duplicate_reject_ok
- render_fill_alpha_mask_resource_table_lookup_metadata_ok
- render_fill_alpha_mask_resource_table_push_failure_pair_recovery_ok
- render_fill_alpha_mask_resource_table_free_ok
- render_fill_alpha_mask_resource_table_no_command_no_platform_no_fallback

## 重複した識別子の拒否と資源の回収

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/frame" as @merge with tests
#import "core/field" as field
#import "core/gui/render_command" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn retry %impure fn GuiSfntSimpleGlyphRenderFillAlphaMaskResourceTableOwner impure fn GuiSfntSimpleGlyphRenderFillAlphaMaskResourceReservationOwner i32 \table\reservation:
    assert_eq 1 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_len &table
    let existing gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_lookup &table alpha_mask_id_new 11
    match existing:
        Option::Some record:
            assert_eq 11 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_mask_raw &record
            assert_eq 2 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_cell_count &record
        Option::None: assert false
    gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_free table
    let empty unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_new 1
    let registered unwrap_ok gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_register empty reservation
    let record gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_registration_owner_record &registered
    let id gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_mask_raw &record
    gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_registration_owner_free registered
    id

fn duplicate %impure fn GuiSfntSimpleGlyphRenderFillAlphaMaskResourceTableOwner impure fn GuiSfntSimpleGlyphRenderFillAlphaMaskRegisteredResourceOwner i32 \table\resource:
    let record gui_sfnt_simple_glyph_render_fill_alpha_mask_registered_resource_owner_record &resource
    let id gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_record_mask_raw &record
    assert_eq 11 id
    assert is_none gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_lookup &table alpha_mask_id_new 12
    gui_sfnt_simple_glyph_render_fill_alpha_mask_registered_resource_owner_free resource
    let failure unwrap_err gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_register table test_reservation id
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRenderFillAlphaMaskResourceTableRegisterErrorKind::DuplicateMaskId: unit
        _: assert false
    let rejected gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_register_error_rejected failure
    gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_register_rejected_with rejected @retry

fn main %impure fn void i32 \void:
    let registration test_registration 11
    assert_eq 11 gui_sfnt_simple_glyph_render_fill_alpha_mask_resource_table_registration_owner_with registration @duplicate
    0
```
