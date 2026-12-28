# GUI font SFNT glyf outline point stream item collection raster packed mask owner

標本数は 4、アルファ値の上限は 255 とする。1 点と 4 点を被覆する画素はそれぞれ
63 と 255 になる。変換の乗算が `i32` の範囲を超える場合には入力を回収して再試行する。

source policy coverage labels:

- raster_packed_mask_config_start_ok
- raster_packed_mask_shape_raw_revalidation_ok
- raster_packed_mask_owner_invariant_ok
- raster_packed_mask_read_alpha_normalize_ok
- raster_packed_mask_push_recovery_ok
- raster_packed_mask_budget_completion_free_ok
- raster_packed_mask_no_fallback_no_render

## 被覆数の正規化と乗算の上限

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/raster" as @merge with tests
#import "core/field" as field
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let pixels test_coverage_cells 1 4
    let failure unwrap_err gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_start pixels GuiSfntSimpleGlyphRasterPackedMaskConfig 536870912
    match *field::get_ref &failure "kind":
        GuiSfntSimpleGlyphRasterPackedMaskStartErrorKind::AlphaScaleOverflow: unit
        _: assert false
    let recovered gui_sfnt_simple_glyph_raster_packed_mask_start_error_coverage_owner failure
    let pack unwrap_ok gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_start recovered GuiSfntSimpleGlyphRasterPackedMaskConfig 255
    let first unwrap_ok gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_read_coverage_cell &pack
    assert_eq 1 first
    assert_eq 63 unwrap_ok gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_normalize_alpha &pack first
    let step unwrap_ok gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_drain_to_complete_budget pack 1
    let next match step:
        GuiSfntSimpleGlyphRasterPackedMaskPackTerminal::StepBudgetExhausted saved: saved
        GuiSfntSimpleGlyphRasterPackedMaskPackTerminal::PackedMaskCompleted early:
            gui_sfnt_simple_glyph_raster_packed_mask_owner_free early
            test_fail "expected a pending alpha value"
    assert_eq 1 gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_alpha_cells_len &next
    let second unwrap_ok gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_read_coverage_cell &next
    assert_eq 4 second
    assert_eq 255 unwrap_ok gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_normalize_alpha &next second
    match unwrap_ok gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_drain_to_complete_budget next 1:
        GuiSfntSimpleGlyphRasterPackedMaskPackTerminal::PackedMaskCompleted done:
            assert_eq 2 gui_sfnt_simple_glyph_raster_packed_mask_owner_cell_count &done
            assert_eq 2 gui_sfnt_simple_glyph_raster_packed_mask_owner_alpha_cells_len &done
            gui_sfnt_simple_glyph_raster_packed_mask_owner_free done
        GuiSfntSimpleGlyphRasterPackedMaskPackTerminal::StepBudgetExhausted rest:
            gui_sfnt_simple_glyph_raster_packed_mask_pack_owner_free rest
            assert false
    0
```
