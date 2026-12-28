# core/str

## core_str_uses_utf8_bytes_and_exact_equality

neplg2:test
ret: 11
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/str" as *
#import "core/option" as *
#import "core/test" as *
#import "core/traits/copy" as *
#import "core/traits/eq" as *
fn main %fn void i32 \void:
    let s "a\x00あいう"
    assert eq 11 len s
    assert eq s "a\x00あいう"
    assert Eq::eq s "a\x00あいう"
    let size s |> len
    assert eq 11 size
    assert Eq::eq 11 len s
    assert not eq s "a\x00あいえ"
    assert not eq s "a"
    assert not eq "é" "é"
    assert eq "" ""
    assert eq 0 unwrap_or byte_at s 1 -1
    assert eq 227 unwrap_or byte_at s 2 -1
    assert is_none byte_at s -1
    assert is_none byte_at s len s
    assert is_none byte_at s 2147483647
    assert eq 0 byte_at_or s 1 -1
    let last s |> byte_at_or 3 256
    assert eq 129 last
    assert eq 256 byte_at_or s len s 256
    assert eq 77 byte_at_or "" 0 77
    assert eq -1 byte_at_or s 2147483647 -1
    assert eq 256 byte_at_or s -2147483648 256
    len s
```

## core_str_returns_byte_offsets_without_rebuilding_the_string

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "core/str" as *
#import "core/math" as *
#import "core/test" as *
#import "core/option" as *
#import "core/traits/copy" as *
fn main %fn void i32 \void:
    let s "あいあい"
    assert eq 0 unwrap_or find "" "" -1
    assert eq 0 unwrap_or find s "" -1
    assert eq 0 unwrap_or find s "あ" -1
    assert is_none find "" s
    assert is_none find s "え"
    assert starts_with s "あい"
    assert ends_with s "い"
    assert not ends_with s "あ"
    assert ends_with "" ""
    assert not ends_with "" s
    assert starts_with_at s 3 "いあ"
    assert starts_with_at s 12 ""
    assert not starts_with_at s 13 ""
    assert not starts_with_at s 2147483647 "あ"
    assert not starts_with_at s -1 "あ"
    assert range_eq s 3 9 "いあ"
    assert range_eq s 12 12 ""
    assert not range_eq s 4 9 "いあ"
    assert not range_eq s -1 2 "あ"
    assert not range_eq s 9 3 "あい"
    assert not range_eq s 9 2147483647 ""
    s |> find "いあ" |> unwrap_or -1
```

## core_str_recognizes_character_boundaries_and_ascii_whitespace

neplg2:test
ret: 8
```neplg2
#entry main
#target core
#no_prelude
#import "core/str" as *
#import "core/test" as *
#import "core/math" as *
#import "core/traits/copy" as *
fn main %fn void i32 \void:
    let s "A漢𠮷"
    assert is_char_boundary s 0
    assert is_char_boundary s 1
    assert not is_char_boundary s 2
    assert not is_char_boundary s 3
    assert is_char_boundary s 4
    assert not is_char_boundary s 5
    assert not is_char_boundary s 6
    assert not is_char_boundary s 7
    assert is_char_boundary s 8
    assert not is_char_boundary s -1
    assert not is_char_boundary s 9
    assert is_char_boundary "" 0
    assert is_ascii_space_at " " 0
    assert is_ascii_space_at "\t" 0
    assert is_ascii_space_at "\r" 0
    assert is_ascii_space_at "\n" 0
    assert not is_ascii_space_at " " -1
    assert not is_ascii_space_at " " 1
    assert not is_ascii_space_at "　" 0
    len s
```

## eq_and_ne_select_bool_and_str_by_argument_type

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/str" as *
#import "core/option" as *
#import "core/test" as *
#import "core/traits/copy" as *
#import "core/traits/eq" as *
fn main %fn void i32 \void:
    assert eq true true
    assert eq false false
    assert ne true false
    assert ne false true
    assert not ne true true
    assert not ne false false
    assert not eq true false
    assert not eq false true
    assert Eq::eq true true
    assert not Eq::eq false true
    let different false |> ne true
    assert eq true different
    assert ne "あ" "い"
    assert not ne "あ" "あ"
    assert not Eq::eq "a\x00" "a"
    let same "a" |> eq "a"
    if same then 1 else 0
```
