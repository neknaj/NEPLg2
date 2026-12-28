# 文字列変換の trait と領域の確保

## 真偽値と独自型は core の実装だけで処理できる

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/test" as *
#import "core/str" as *
#import "core/traits/debug" as *
#import "core/traits/stringify" as *
#import "core/traits/serialize" as *

struct Name:
    text %str

impl Stringify for Name:
    fn stringify %fn Name str \name:
        name.text

impl Debug for Name:
    fn debug_string %fn Name str \name:
        "Name"

impl Serialize for Name:
    fn serialize %fn Name str \name:
        "固定"

fn main %fn void i32 \void:
    assert eq "true" stringify true
    assert eq "false" serialize false
    assert eq "true" debug_string true
    assert eq "東" stringify Name "東"
    assert eq "Name" debug_string Name "東"
    assert eq "固定" serialize Name "東"
    0
```

## 復元先の型、数値の上限、不正な入力を照合する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/test" as *
#import "core/cast" as *
#import "core/result" as *
#import "core/traits/eq" as *
#import "core/traits/deserialize" as *
#import "core/math/int128/types" as { i128 }
#import "core/math/i64/bitwise/shift" as { shl }

fn main %fn void i32 \void:
    let zero %Result u8 StdErrorKind deserialize "-0"
    let high %Result u8 StdErrorKind deserialize "255"
    let over %Result u8 StdErrorKind deserialize "256"
    let low %Result u8 StdErrorKind deserialize "-1"
    let sign %Result i32 StdErrorKind deserialize "-2147483648"
    let signed %Result i64 StdErrorKind deserialize "-9223372036854775808"
    let wide unwrap_ok %Result i128 StdErrorKind deserialize "9223372036854775808"
    let signed_over %Result i64 StdErrorKind deserialize "9223372036854775808"
    let wide_over %Result i128 StdErrorKind deserialize "-170141183460469231731687303715884105729"
    let upper %Result bool StdErrorKind deserialize "TRUE"
    let value %Result f64 StdErrorKind deserialize "-1.25e1"
    let suffix %Result f32 StdErrorKind deserialize "1.2字"
    assert eq %u8 cast 0 unwrap_ok zero
    assert eq %u8 cast 255 unwrap_ok high
    assert eq StdErrorKind::ParseError unwrap_err over
    assert eq StdErrorKind::ParseError unwrap_err low
    assert eq -2147483648 unwrap_ok sign
    assert eq unwrap_ok signed shl %i64 cast 1 %i64 cast 63
    assert eq unwrap_ok signed wide.lo
    assert eq wide.hi %i64 cast 0
    assert eq StdErrorKind::ParseError unwrap_err signed_over
    assert eq StdErrorKind::ParseError unwrap_err wide_over
    assert eq StdErrorKind::ParseError unwrap_err upper
    assert eq %f64 cast -12.5 unwrap_ok value
    assert eq StdErrorKind::ParseError unwrap_err suffix
    0
```

## 確保を伴う標準実装を明示する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#import "core/test" as *
#import "core/cast" as *
#import "core/str" as *
#import "alloc/traits/debug" as *
#import "alloc/traits/serialize" as *
#import "alloc/traits/stringify" as *

fn main %fn void i32 \void:
    assert eq "-2147483648" stringify -2147483648
    assert eq "255" serialize %u8 cast 255
    assert eq "42" debug_string %i64 cast 42
    assert eq "\"東\"" debug_string "東"
    assert eq "東" serialize "東"
    assert eq "東" stringify "東"
    0
```

## core の `stringify` は `i32` に確保を伴う実装を暗黙に追加しない

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#target core
#indent 4
#import "core/traits/stringify" as *

fn main %fn void str \void:
    stringify 42
```

## core の `serialize` は `i32` に確保を伴う実装を暗黙に追加しない

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#target core
#indent 4
#import "core/traits/serialize" as *

fn main %fn void str \void:
    serialize 42
```

## core の `debug_string` は `str` に確保を伴う実装を暗黙に追加しない

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#target core
#indent 4
#import "core/traits/debug" as *

fn main %fn void str \void:
    debug_string "東"
```
