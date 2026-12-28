# core/gui no_alloc substrate

`core/gui` の座標と色成分を、借用する値の型から選択する。直接呼び出しと関数値の結果を比較する。

## geometry arithmetic

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_core_geometry_arithmetic\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"return value\" expected=\"0\" actual=\"0\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/gui" as *
#import "core/test" as *
#import "std/test" as test

fn run_case %fn void i32 \void:
    let p %GuiPoint gui_point_new 2 3
    let delta %GuiPoint gui_point_new 5 -1
    let moved %GuiPoint gui_point_add p delta
    let back %GuiPoint gui_point_sub moved delta
    assert_eq 7 x &moved
    assert_eq 2 y &moved
    assert_eq 2 x &back
    assert_eq 3 y &back
    let rect %GuiRect gui_rect_new 10 20 30 40
    let shifted %GuiRect gui_rect_translate rect delta
    assert_eq 15 x &shifted
    assert_eq 19 y &shifted
    let read_point %fn &GuiPoint i32 x
    let read_rect %fn &GuiRect i32 x
    assert_eq 7 read_point &moved
    assert_eq 15 read_rect &shifted
    let size gui_size_new 17 9
    let read_size %fn &GuiSize i32 width
    let read_extent %fn &GuiRect i32 width
    assert_eq 17 read_size &size
    assert_eq 30 read_extent &shifted
    assert_eq 17 width &size
    assert_eq 9 height &size
    assert_eq 30 width &shifted
    assert_eq 40 height &shifted
    assert_eq 45 gui_rect_right &shifted
    assert_eq 59 gui_rect_bottom &shifted
    assert gui_rect_contains_point &shifted gui_point_new 20 20
    0

fn main %impure fn void i32 \void:
    let actual %i32 run_case
    let report:
        test::test_report_new "gui_core_geometry_arithmetic"
        |> test::test_report_push test::assert_eq "return value" 0 actual
    let shown test::test_report_print_stdout report
    test::test_report_exit_code shown
```

## color constructor

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_core_color_constructor\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"return value\" expected=\"0\" actual=\"0\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "core/test" as *
#import "std/test" as test

fn run_case %fn void i32 \void:
    let red %fn &Rgb888 u8 r
    let red_with_alpha %fn &Rgba8888 u8 r
    let r %u8 cast 12
    let g %u8 cast 34
    let b %u8 cast 56
    let a %u8 cast 200
    let rgb %Rgb888 rgb888_new r g b
    let rgba %Rgba8888 rgba8888_from_rgb rgb a
    assert_eq 12 cast red &rgb
    assert_eq 12 cast red_with_alpha &rgba
    assert_eq 12 cast r &rgb
    assert_eq 34 cast g &rgb
    assert_eq 56 cast b &rgb
    assert_eq 12 cast r &rgba
    assert_eq 34 cast g &rgba
    assert_eq 56 cast b &rgba
    assert_eq 200 cast a &rgba
    0

fn main %impure fn void i32 \void:
    let actual %i32 run_case
    let report:
        test::test_report_new "gui_core_color_constructor"
        |> test::test_report_push test::assert_eq "return value" 0 actual
    let shown test::test_report_print_stdout report
    test::test_report_exit_code shown
```

## text grid capability and lifecycle event smoke

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_core_text_grid_capability_and_lifecycle_event_smoke\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"return value\" expected=\"0\" actual=\"0\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/gui" as *
#import "core/test" as *
#import "std/test" as test

fn lifecycle_code %fn GuiEvent i32 \event:
    match event:
        GuiEvent::Lifecycle lifecycle:
            match lifecycle:
                LifecycleEvent::Started:
                    0
                _:
                    1
        _:
            2

fn run_case %fn void i32 \void:
    let caps %GuiCapabilities gui_capabilities_text_grid
    assert surface_kind_is_text_grid gui_capabilities_surface_kind &caps
    assert gui_capabilities_requires_flush &caps
    let event %GuiEvent gui_event_lifecycle LifecycleEvent::Started
    assert_eq 0 lifecycle_code event
    0

fn main %impure fn void i32 \void:
    let actual %i32 run_case
    let report:
        test::test_report_new "gui_core_text_grid_capability_and_lifecycle_event_smoke"
        |> test::test_report_push test::assert_eq "return value" 0 actual
    let shown test::test_report_print_stdout report
    test::test_report_exit_code shown
```

## event constructors keep platform data typed

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_core_event_constructors_keep_platform_data_typed\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"return value\" expected=\"0\" actual=\"0\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/gui" as *
#import "core/test" as *
#import "std/test" as test

fn pointer_code %fn GuiEvent i32 \event:
    match event:
        GuiEvent::Pointer pointer:
            match pointer_event_kind &pointer:
                PointerEventKind::Down:
                    pointer_event_pointer_id &pointer
                _:
                    1
        _:
            2

fn run_case %fn void i32 \void:
    let point %GuiPoint gui_point_new 1200 3400
    let pointer %PointerEvent pointer_event_new PointerEventKind::Down 7 point PointerButton::Primary
    let position %GuiPoint pointer_event_position &pointer
    assert_eq 1200 x &position
    assert_eq 3400 y &position
    match pointer_event_button &pointer:
        PointerButton::Primary:
            unit
        _:
            test_fail "unexpected pointer button"
    assert_eq 7 pointer_code gui_event_pointer pointer
    0

fn main %impure fn void i32 \void:
    let actual %i32 run_case
    let report:
        test::test_report_new "gui_core_event_constructors_keep_platform_data_typed"
        |> test::test_report_push test::assert_eq "return value" 0 actual
    let shown test::test_report_print_stdout report
    test::test_report_exit_code shown
```

## text measurement mock

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_core_text_measurement_mock\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"return value\" expected=\"0\" actual=\"0\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/gui" as *
#import "core/result" as *
#import "core/test" as *
#import "std/test" as test

fn run_case %fn void i32 \void:
    let measurer %MockTextMeasurer mock_text_measurer_new 8 16 12
    let request %TextMeasureRequest text_measure_request_new text_run_id_new 4 font_id_new 1 200 5
    match measure_text &measurer request:
        Result::Ok metrics:
            assert_eq 40 text_measure_result_width &metrics
            assert_eq 16 text_measure_result_height &metrics
            assert_eq 12 text_measure_result_baseline &metrics
            0
        Result::Err _e:
            1

fn main %impure fn void i32 \void:
    let actual %i32 run_case
    let report:
        test::test_report_new "gui_core_text_measurement_mock"
        |> test::test_report_push test::assert_eq "return value" 0 actual
    let shown test::test_report_print_stdout report
    test::test_report_exit_code shown
```

## keyboard and text input constructors keep input typed

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_core_keyboard_and_text_input_constructors_keep_input_typed\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"return value\" expected=\"0\" actual=\"0\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast/char" as *
#import "core/gui" as *
#import "core/test" as *
#import "std/test" as test

fn keyboard_kind_code %fn GuiEvent i32 \event:
    match event:
        GuiEvent::Keyboard keyboard:
            match keyboard_event_kind &keyboard:
                KeyboardEventKind::KeyDown:
                    10
                KeyboardEventKind::KeyUp:
                    11
        _:
            12

fn run_case %fn void i32 \void:
    let modifiers %KeyModifiers key_modifiers_new 5
    let keyboard %KeyboardEvent keyboard_event_new KeyboardEventKind::KeyDown 1001 modifiers
    assert_eq 5 key_modifiers_bits &modifiers
    assert_eq 10 keyboard_kind_code gui_event_keyboard keyboard
    let text %TextInputEvent text_input_event_new '\u{3042}'
    assert_eq 0x3042 cast text_input_event_value &text
    0

fn main %impure fn void i32 \void:
    let actual %i32 run_case
    let report:
        test::test_report_new "gui_core_keyboard_and_text_input_constructors_keep_input_typed"
        |> test::test_report_push test::assert_eq "return value" 0 actual
    let shown test::test_report_print_stdout report
    test::test_report_exit_code shown
```

## draw target mock and flush separation

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_core_draw_target_mock_and_flush_separation\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"return value\" expected=\"0\" actual=\"0\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "core/result" as *
#import "core/test" as *
#import "std/test" as test

fn run_case %fn void i32 \void:
    let r %u8 cast 1
    let g %u8 cast 2
    let b %u8 cast 3
    let a %u8 cast 255
    let color %Rgba8888 rgba8888_new r g b a
    let target0 %MockDrawTarget mock_draw_target_new 4 4
    let inside_point %GuiPoint gui_point_new 1 1
    let outside_point %GuiPoint gui_point_new 10 10
    let inside %Pixel Rgba8888 pixel_new inside_point color
    let outside %Pixel Rgba8888 pixel_new outside_point color
    match draw_pixel target0 inside:
        Result::Ok target1:
            match draw_pixel target1 outside:
                Result::Ok target2:
                    match fill_solid target2 gui_rect_new 0 0 2 2 color:
                        Result::Ok target3:
                            match clear target3 color:
                                Result::Ok target4:
                                    match flush target4:
                                        Result::Ok target5:
                                            assert_eq 1 mock_draw_target_pixel_count &target5
                                            assert_eq 1 mock_draw_target_fill_count &target5
                                            assert_eq 1 mock_draw_target_clear_count &target5
                                            assert_eq 1 mock_draw_target_flush_count &target5
                                            0
                                        Result::Err _e:
                                            1
                                Result::Err _e:
                                    1
                        Result::Err _e:
                            1
                Result::Err _e:
                    1
        Result::Err _e:
            1

fn main %impure fn void i32 \void:
    let actual %i32 run_case
    let report:
        test::test_report_new "gui_core_draw_target_mock_and_flush_separation"
        |> test::test_report_push test::assert_eq "return value" 0 actual
    let shown test::test_report_print_stdout report
    test::test_report_exit_code shown
```

## render target mock command stream

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_core_render_target_mock_command_stream\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"return value\" expected=\"0\" actual=\"0\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "core/result" as *
#import "core/test" as *
#import "std/test" as test

fn run_case %fn void i32 \void:
    let zero %u8 cast 0
    let full %u8 cast 255
    let fg %Rgba8888 rgba8888_new full full full full
    let bg %Rgba8888 rgba8888_new zero zero zero full
    let style %TextCellStyle text_cell_style_new fg bg
    let point %TextGridPoint text_grid_point_new 2 3
    let run_id %TextRunId text_run_id_new 7
    let run %TextCellRun text_cell_run_new point run_id 5 style
    let command %RenderCommand render_command_text_cell_run run
    match render_one mock_render_target_new command:
        Result::Ok target:
            assert_eq 1 mock_render_target_command_count &target
            assert_eq 1 mock_render_target_text_cell_count &target
            0
        Result::Err _e:
            1

fn main %impure fn void i32 \void:
    let actual %i32 run_case
    let report:
        test::test_report_new "gui_core_render_target_mock_command_stream"
        |> test::test_report_push test::assert_eq "return value" 0 actual
    let shown test::test_report_print_stdout report
    test::test_report_exit_code shown
```

## font metrics and glyph paint contract

neplg2:test[stdio, normalize_newlines]
stdout: "test_report name=\"gui_core_font_metrics_and_glyph_paint_contract\" count=10 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"face id\" expected=\"1\" actual=\"1\" message=\"\"\nassertion index=1 status=ok kind=eq_i32 label=\"glyph id\" expected=\"2\" actual=\"2\" message=\"\"\nassertion index=2 status=ok kind=eq_i32 label=\"font size denominator\" expected=\"10\" actual=\"10\" message=\"\"\nassertion index=3 status=ok kind=bool label=\"invalid size rejected\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=4 status=ok kind=eq_i32 label=\"glyph advance\" expected=\"8\" actual=\"8\" message=\"\"\nassertion index=5 status=ok kind=eq_i32 label=\"ink x\" expected=\"-1\" actual=\"-1\" message=\"\"\nassertion index=6 status=ok kind=eq_i32 label=\"baseline\" expected=\"12\" actual=\"12\" message=\"\"\nassertion index=7 status=ok kind=eq_i32 label=\"shadow run\" expected=\"3\" actual=\"3\" message=\"\"\nassertion index=8 status=ok kind=bool label=\"invalid shadow rejected\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=9 status=ok kind=bool label=\"empty glyph paint rejected\" expected=\"true\" actual=\"true\" message=\"\"\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "std/test" as test

fn invalid_size_rejected %fn void bool \void:
    match gui_font_size_result 16 0:
        Result::Err error:
            match error:
                GuiError::InvalidCommand:
                    true
                _:
                    false
        Result::Ok _size:
            false

fn invalid_shadow_rejected %fn GuiPaint bool \paint:
    let offset %GuiPoint gui_point_new 1 2
    let negative %i32 sub 0 1
    match gui_shadow_result offset negative 0 paint:
        Result::Err error:
            match error:
                GuiError::InvalidCommand:
                    true
                _:
                    false
        Result::Ok _shadow:
            false

fn empty_glyph_paint_rejected %fn void bool \void:
    let no_fill %Option GuiPaint none
    let no_stroke %Option GuiStroke none
    match gui_glyph_paint_result no_fill no_stroke gui_shadow_ref_none GuiBlendMode::SourceOver:
        Result::Err error:
            match error:
                GuiError::InvalidCommand:
                    true
                _:
                    false
        Result::Ok _paint:
            false

fn main %impure fn void i32 \void:
    let zero %u8 cast 0
    let full %u8 cast 255
    let color %Rgba8888 rgba8888_new full zero zero full
    let fill %GuiPaint gui_paint_solid color
    let face %GuiFontFaceId unwrap_ok gui_font_face_id_result 1
    let glyph %GuiGlyphId unwrap_ok gui_glyph_id_result 2
    let size %GuiFontSize unwrap_ok gui_font_size_result 160 10
    let neg_one %i32 sub 0 1
    let neg_two %i32 sub 0 2
    let ink %GuiRect gui_rect_new neg_one neg_two 9 12
    let allocation %GuiRect gui_rect_new 0 0 10 16
    let glyph_metrics %GuiGlyphMetrics gui_glyph_metrics glyph 8 0 ink allocation
    let rendered %GuiRenderedTextMetrics gui_rendered_text_metrics allocation ink allocation 12
    let shadow_run %GuiShadowRunId unwrap_ok gui_shadow_run_id_result 3
    let stroke_none %Option GuiStroke none
    let fill_some %Option GuiPaint some fill
    let glyph_paint %GuiGlyphPaint unwrap_ok gui_glyph_paint_result fill_some stroke_none gui_shadow_ref_run shadow_run GuiBlendMode::SourceOver
    let shadow_ref %GuiShadowRef gui_glyph_paint_shadows &glyph_paint
    let shadow_run_raw %i32 match shadow_ref:
        GuiShadowRef::ShadowRun id:
            gui_shadow_run_id_raw &id
        _:
            0
    let glyph_ink %GuiRect gui_glyph_metrics_ink_bounds &glyph_metrics
    let invalid_size_ok %bool invalid_size_rejected
    let invalid_shadow_ok %bool invalid_shadow_rejected fill
    let empty_paint_ok %bool empty_glyph_paint_rejected
    let check0 test::assert_eq "face id" 1 gui_font_face_id_raw &face
    let check1 test::assert_eq "glyph id" 2 gui_glyph_id_raw &glyph
    let check2 test::assert_eq "font size denominator" 10 gui_font_size_px_den &size
    let check3 test::assert "invalid size rejected" invalid_size_ok
    let check4 test::assert_eq "glyph advance" 8 gui_glyph_metrics_advance_x &glyph_metrics
    let check5 test::assert_eq "ink x" neg_one x &glyph_ink
    let check6 test::assert_eq "baseline" 12 gui_rendered_text_metrics_baseline &rendered
    let check7 test::assert_eq "shadow run" 3 shadow_run_raw
    let check8 test::assert "invalid shadow rejected" invalid_shadow_ok
    let check9 test::assert "empty glyph paint rejected" empty_paint_ok
    let checks:
        test::test_report_new "gui_core_font_metrics_and_glyph_paint_contract"
        |> test::test_report_push check0
        |> test::test_report_push check1
        |> test::test_report_push check2
        |> test::test_report_push check3
        |> test::test_report_push check4
        |> test::test_report_push check5
        |> test::test_report_push check6
        |> test::test_report_push check7
        |> test::test_report_push check8
        |> test::test_report_push check9
    let shown test::test_report_print_stdout checks
    test::test_report_exit_code shown
```
