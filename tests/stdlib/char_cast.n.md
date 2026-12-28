# 文字と整数の変換

## core/char から変換する際にサロゲートと範囲外の整数を拒否する

Unicode スカラー値の両端とサロゲートの前後で、変換の成否と整数に戻した値を照合する。
1 バイトに収まるかを検査する `char_to_u8_result` では、`255` と `256` の境界も確認する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast/char" as *
#import "core/char" as *
#import "core/result" as *
#import "core/math/i32/compare" as *
#import "core/test" as *

fn roundtrip %fn i32 bool \n:
    eq n cast unwrap_ok char_from_i32_result n

fn main %fn void i32 \void:
    assert is_err char_from_i32_result -1
    assert roundtrip 0
    assert roundtrip 0xD7FF
    assert is_err char_from_i32_result 0xD800
    assert is_err char_from_i32_result 0xDFFF
    assert roundtrip 0xE000
    assert roundtrip 0x10FFFF
    assert is_err char_from_i32_result 0x110000
    assert eq 0xFF unwrap_ok char_to_u8_result '\u{FF}'
    assert is_err char_to_u8_result '\u{100}'
    assert eq 0x100 cast %char '\u{100}'
    0
```

## core/cast から文字の変換を期待型と関数値の型で選択する

同じ `i32` 引数に対して、結果の型に従い `char`、`u8`、`i64` への変換を選択する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math/i32/compare" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let to_char %fn i32 char cast
    let to_code %fn char i32 cast
    let code 0x1F642
    let letter %char cast code
    let byte %u8 cast code
    let wide %i64 cast code
    let via_pipe:
        letter
        |> cast
    assert eq code via_pipe
    assert eq code cast letter
    assert eq 0x3042 cast %char 'あ'
    assert eq code cast %char cast code
    assert eq code to_code to_char code
    assert eq 0x42 %i32 cast byte
    assert eq code %i32 cast wide
    0
```

## 文字型を明示したリテラルには整数からバイトへの変換を適用できない

`%char 'A'` の型は `char` に確定する。`u8` という結果の期待型があっても、`i32` を受け取る変換は選択できない。

neplg2:test[compile_fail]
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *

fn main %fn void i32 \void:
    let byte %u8 cast %char 'A'
    cast byte
```

## core/char の従来の公開関数を選択して取り込める

既存のコードが使用する `char_to_i32` を `char` から `i32` への関数値として取得し、補助平面の文字で確認する。

neplg2:test
ret: 128578
```neplg2
#entry main
#target core
#no_prelude
#import "core/char" as { char_to_i32 }

fn main %fn void i32 \void:
    let convert %fn char i32 char_to_i32
    convert '\u{1F642}'
```
