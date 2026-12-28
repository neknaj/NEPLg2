# ASCII の文字種判定

## 1 バイトで表せるすべての値を、文字集合による判定と照合する

整数のまま渡した場合と、同じ符号位置を持つ文字に変換した場合を比較する。
期待値は ASCII の文字集合を走査して求める。
既存の文字用およびバイト用の公開関数にも同じ入力を渡す。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/ascii" as *
#import "core/cast/char" as *
#import "core/char" as *
#import "core/math/bool" as *
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/str" as text
#import "core/test" as *
#import "alloc/string/scanner" as scanner

fn listed %fn str fn i32 bool \members\code:
    let size text::len members
    let mut found false
    let mut pos 0
    while and lt pos size not found:
        do:
            set found eq code text::byte_at_or members pos -1
            set pos add pos 1
    found

fn check %fn str fn i32 fn bool fn bool fn bool fn bool unit \members\code\byte\letter\scanned\character:
    let expected listed members code
    assert_eq expected byte
    assert_eq expected letter
    assert_eq expected scanned
    assert_eq expected character

fn main %fn void i32 \void:
    let mut code %i32 0
    while lt code 256:
        do:
            let c %char cast code
            let ascii lt code 128
            assert_eq ascii is_ascii code
            assert_eq ascii is_ascii c
            assert_eq ascii char_is_ascii c
            check "0123456789" code is_ascii_digit code is_ascii_digit c scanner::str_byte_is_ascii_digit code char_is_ascii_digit c
            check "ABCDEFGHIJKLMNOPQRSTUVWXYZ" code is_ascii_upper code is_ascii_upper c scanner::str_byte_is_ascii_upper code char_is_ascii_upper c
            check "abcdefghijklmnopqrstuvwxyz" code is_ascii_lower code is_ascii_lower c scanner::str_byte_is_ascii_lower code char_is_ascii_lower c
            check "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz" code is_ascii_alpha code is_ascii_alpha c scanner::str_byte_is_ascii_alpha code char_is_ascii_alpha c
            check "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789" code is_ascii_alnum code is_ascii_alnum c scanner::str_byte_is_ascii_alnum code char_is_ascii_alnum c
            check "0123456789ABCDEFabcdef" code is_ascii_hex_digit code is_ascii_hex_digit c scanner::str_byte_is_ascii_hex_digit code char_is_ascii_hex_digit c
            set code add code 1
    0
```

## 引数と変数の期待型を使って判定関数を選ぶ

字句解析で文字列のバイトを走査する場合と、文字を直接判定する場合に同じ関数名を使う。
選択して取り込んだ名前から、関数値の引数型に合う定義を取得する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/ascii" as { is_ascii_digit }
#import "core/str" as text
#import "core/test" as *

fn accepts_at %fn str fn i32 fn fn i32 bool bool \source\offset\accept:
    accept text::byte_at_or source offset -1

fn main %fn void i32 \void:
    let accept %fn char bool is_ascii_digit
    assert accept '3'
    assert_eq false accept '３'
    assert accepts_at "x3" 1 is_ascii_digit
    assert_eq false accepts_at "x3" 2 is_ascii_digit
    0
```

## 真偽値を引数とする関数値には変換できない

判定の結果型が一致しても、引数に `bool` を取る候補は存在しない。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "core/ascii" as { is_ascii_digit }

fn consume %fn fn bool bool i32 \accept:
    if accept true 1 0

fn main %fn void i32 \void:
    consume @is_ascii_digit
```
