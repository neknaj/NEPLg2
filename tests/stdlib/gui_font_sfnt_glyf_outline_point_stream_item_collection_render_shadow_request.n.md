# GUI font SFNT glyf outline point stream item collection render shadow request

影を指定しなかった場合と、複数の影を表す識別子を指定した場合を区別する。
単一の影を指定した場合は、元の字形の位置と影の半径、拡張幅を個別に確認する。

source policy coverage labels:

- render_shadow_request_config_ok
- render_shadow_request_common_writer_authority_ok
- render_shadow_request_single_shadow_ok
- render_shadow_request_reject_shadow_run_ok
- render_shadow_request_source_metadata_ok
- render_shadow_request_stroke_width_revalidation_ok
- render_shadow_request_source_over_ok
- render_shadow_request_recovery_free_ok
- render_shadow_request_no_mask_resource_platform_compositor

## 影の個数と描画方法

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/gui/font/sfnt/test/shadow" as @merge with tests
#import "core/field" as field
#import "core/gui/geometry" as *
#import "core/gui/render_style" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn reject %impure fn GuiShadowRef GuiSfntSimpleGlyphRenderShadowRequestStartErrorKind \reference:
    let paint unwrap_ok gui_glyph_paint_result some test_red none reference GuiBlendMode::SourceOver
    let config GuiSfntSimpleGlyphRenderShadowRequestConfig gui_point_new 0 0 paint
    let failure unwrap_err gui_sfnt_simple_glyph_render_shadow_request_owner_start test_line_writer 2 0 2 2 config
    let kind %GuiSfntSimpleGlyphRenderShadowRequestStartErrorKind *field::get_ref &failure "kind"
    gui_sfnt_simple_glyph_render_shadow_request_start_error_free failure
    kind

fn main %impure fn void i32 \void:
    match reject gui_shadow_ref_none:
        GuiSfntSimpleGlyphRenderShadowRequestStartErrorKind::MissingShadowPaint: unit
        _: assert false
    let id unwrap_ok gui_shadow_run_id_result 1
    match reject gui_shadow_ref_run id:
        GuiSfntSimpleGlyphRenderShadowRequestStartErrorKind::UnsupportedShadowRun: unit
        _: assert false
    let request test_shadow_request gui_point_new -2 5 1 3
    let origin gui_sfnt_simple_glyph_render_shadow_request_owner_origin &request
    let shadow gui_sfnt_simple_glyph_render_shadow_request_owner_shadow &request
    assert_eq -2 x &origin
    assert_eq 5 y &origin
    assert_eq 1 gui_shadow_blur_radius &shadow
    assert_eq 3 gui_shadow_spread &shadow
    assert is_some gui_sfnt_simple_glyph_render_shadow_request_owner_fill &request
    assert is_none gui_sfnt_simple_glyph_render_shadow_request_owner_stroke &request
    gui_sfnt_simple_glyph_render_shadow_request_owner_free request
    0
```
