# platforms/gui/web stdout protocol

Web Playground backend の stdout fallback が、drawing と input hit target を typed helper から安定した順序で出力することを確認する。

## button helper emits fill label and action target

[目的/もくてき]:
- `GuiWebButtonConfig` が button の geometry、action、label、色、text layout offset を 1 つの struct として保持することを確認します。
- `gui_web_stdout_button` が `fill_rect -> text_run -> action_rect` の順序を example 側へ重複させずに出力することを確認します。

neplg2:test[stdio, normalize_newlines]
stdout: "NEPLG2_GUI_FILL_RECT 1 2 30 12 10 20 30 255\nNEPLG2_GUI_TEXT_RUN 16 5 11 center 200 210 220 255 Run\nNEPLG2_GUI_ACTION_RECT 1 2 30 12 7\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "core/math" as *
#import "core/result" as *
#import "platforms/gui/web" as *

fn rgba %fn i32 fn i32 fn i32 Rgba8888 \r\g\b:
    let red %u8 cast r
    let green %u8 cast g
    let blue %u8 cast b
    let alpha %u8 cast 255
    rgba8888_new red green blue alpha

fn main %impure fn void i32 \void:
    let rect %GuiRect gui_rect_new 1 2 30 12
    let action %ActionId action_id_new 7
    let fill %Rgba8888 rgba 10 20 30
    let ink %Rgba8888 rgba 200 210 220
    let config %GuiWebButtonConfig gui_web_button_config rect action "Run" fill ink 11 3
    match gui_web_stdout_button config:
        Result::Ok _:
            0
        Result::Err _:
            1
```

## 横書きと縦書きの文字列と整数

`text` は末尾の値の型から文字列と整数を区別する。書字方向を省略した呼び出しと `HorizontalLtr` は同じ命令を出力する。`VerticalRl` は縦書きの命令で同じ順序の引数を渡す。

neplg2:test[stdio, normalize_newlines]
stdout: "NEPLG2_GUI_TEXT_RUN 1 2 12 left 41 41 41 255 vertical-rl  本文\nNEPLG2_GUI_TEXT_RUN 1 2 12 left 41 41 41 255 横書き\nNEPLG2_GUI_VERTICAL_TEXT_RUN 1 2 12 left 41 41 41 255 春　夏\nNEPLG2_GUI_TEXT_RUN 1 2 12 left 41 41 41 255 3\nNEPLG2_GUI_VERTICAL_TEXT_RUN 1 2 12 left 41 41 41 255 -7\n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "core/math" as *
#import "core/result" as *
#import "platforms/gui/web/stdout_protocol" as *

fn main %impure fn void i32 \void:
    let point gui_point_new 1 2
    let channel %u8 cast 41
    let alpha %u8 cast 255
    let color rgba8888_new channel channel channel alpha
    let align GuiWebTextAlign::Left
    let plain text point 12 align color "vertical-rl  本文"
    let horizontal text point 12 GuiWritingMode::HorizontalLtr align color "横書き"
    let vertical text point 12 GuiWritingMode::VerticalRl align color "春　夏"
    let number text point 12 align color 3
    let digits text point 12 GuiWritingMode::VerticalRl align color -7
    let text_ok and is_ok plain and is_ok horizontal is_ok vertical
    let digits_ok and is_ok number is_ok digits
    if and text_ok digits_ok 0 1
```

## 複数行の本文と従来の単一行の区別

LF の数に 1 を足した行数を送り、空行、末尾の改行、CR と文字としての逆斜線を保つ。
本文中に現れる `NEPLG2_GUI_FRAME_END` も描画する文字列である。空文字列と改行を含まない本文は従来の命令を使う。

neplg2:test[stdio]
stdout: "NEPLG2_GUI_VERTICAL_TEXT_LINES 70 5 16 right 255 255 255 255 5\n  甲\\n乙\r\nNEPLG2_GUI_FRAME_END\n\n末尾　 \n\nNEPLG2_GUI_TEXT_LINES 10 6 12 left 255 255 255 255 1\n先頭\r末尾\r\nNEPLG2_GUI_TEXT_RUN 10 6 12 left 255 255 255 255 \nNEPLG2_GUI_TEXT_RUN 10 6 12 left 255 255 255 255  \\n  \n"
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "core/math" as *
#import "core/result" as *
#import "platforms/gui/web/stdout_protocol" as *

fn main %impure fn void i32 \void:
    let white %u8 cast 255
    let color rgba8888_new white white white white
    let vertical text gui_point_new 70 5 16 GuiWritingMode::VerticalRl GuiWebTextAlign::Right color "  甲\\n乙\r\nNEPLG2_GUI_FRAME_END\n\n末尾　 \n"
    let point gui_point_new 10 6
    let horizontal text point 12 GuiWebTextAlign::Left color "先頭\r末尾\r"
    let empty text point 12 GuiWebTextAlign::Left color ""
    let literal text point 12 GuiWebTextAlign::Left color " \\n  "
    let blocks and is_ok vertical is_ok horizontal
    let singles and is_ok empty is_ok literal
    if and blocks singles 0 1
```

## 対応外の書字方向の拒否

右から左への横書きと左から右へ列を進める縦書きでは `GuiError::Unsupported` を返す。命令の一部も出力しない。

neplg2:test[stdio, normalize_newlines]
stdout: ""
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "core/math" as *
#import "core/result" as *
#import "platforms/gui/web/stdout_protocol" as *

fn unsupported %fn Result unit GuiError bool \result:
    match result:
        Result::Err error: gui_error_is_unsupported error
        Result::Ok _: false

fn main %impure fn void i32 \void:
    let point gui_point_new 1 2
    let white %u8 cast 255
    let color rgba8888_new white white white white
    let first text point 12 GuiWritingMode::HorizontalRtl GuiWebTextAlign::Left color "本文"
    let second text point 12 GuiWritingMode::VerticalLr GuiWebTextAlign::Left color 5
    if and unsupported first unsupported second 0 1
```

## 標準入出力から独立した文字配置

`core` の描画器は配置の型だけを読み込み、同じ値を複数の引数に渡せる。

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#indent 4
#no_prelude

#import "platforms/gui/web/text_align" as *

fn position %fn GuiWebTextAlign i32 \align:
    match align:
        GuiWebTextAlign::Left: 1
        GuiWebTextAlign::Center: 2
        GuiWebTextAlign::Right: 3

fn main %fn void i32 \void:
    let align GuiWebTextAlign::Center
    let _ position align
    position align
```

## 描画できない値の型の拒否

`text` の末尾には文字列または整数を渡す。真偽値に一致する定義はない。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "platforms/gui/web/stdout_protocol" as *

fn main %impure fn void i32 \void:
    let point gui_point_new 1 2
    let white %u8 cast 255
    let color rgba8888_new white white white white
    let _ text point 12 GuiWebTextAlign::Left color true
    0
```

## button helper rejects invalid config before stdout output

[目的/もくてき]:
- invalid rect、invalid action id、invalid text size が `GuiError::InvalidGeometry` になることを確認します。
- error 時に button の一部だけが stdout protocol へ出ないことを、空 stdout で確認します。

neplg2:test[stdio, normalize_newlines]
stdout: ""
exit_code: 0
```neplg2
#entry main
#target std
#indent 4

#import "core/cast" as *
#import "core/gui" as *
#import "core/math" as *
#import "core/result" as *
#import "platforms/gui/web" as *

fn rgba %fn i32 fn i32 fn i32 Rgba8888 \r\g\b:
    let red %u8 cast r
    let green %u8 cast g
    let blue %u8 cast b
    let alpha %u8 cast 255
    rgba8888_new red green blue alpha

fn is_invalid_geometry %fn Result unit GuiError bool \result:
    match result:
        Result::Ok _:
            false
        Result::Err error:
            match error:
                GuiError::InvalidGeometry:
                    true
                _:
                    false

fn main %impure fn void i32 \void:
    let rect %GuiRect gui_rect_new 1 2 30 12
    let invalid_rect %GuiRect gui_rect_new 1 2 -1 12
    let action %ActionId action_id_new 7
    let invalid_action %ActionId action_id_new 0
    let fill %Rgba8888 rgba 10 20 30
    let ink %Rgba8888 rgba 200 210 220
    let invalid_rect_config %GuiWebButtonConfig gui_web_button_config invalid_rect action "Run" fill ink 11 3
    let invalid_action_config %GuiWebButtonConfig gui_web_button_config rect invalid_action "Run" fill ink 11 3
    let invalid_text_config %GuiWebButtonConfig gui_web_button_config rect action "Run" fill ink 0 3
    let invalid_rect_result %Result unit GuiError gui_web_stdout_button invalid_rect_config
    let invalid_action_result %Result unit GuiError gui_web_stdout_button invalid_action_config
    let invalid_text_result %Result unit GuiError gui_web_stdout_button invalid_text_config
    let rect_ok %bool is_invalid_geometry invalid_rect_result
    let action_ok %bool is_invalid_geometry invalid_action_result
    let text_ok %bool is_invalid_geometry invalid_text_result
    let action_and_text_ok %bool and action_ok text_ok
    if:
        and rect_ok action_and_text_ok
        then:
            0
        else:
            1
```
