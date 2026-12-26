# 整数リテラルの基数と範囲

## binary_and_octal_arguments

2 進と 8 進のリテラルを同じ前置式に渡す。

neplg2:test
ret: 20
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
fn main %fn void i32 \void:
    add 0b1010 0o12
```

## binary_and_octal_match_patterns

符号と接頭辞の大文字・小文字を問わず、値を比較する。

neplg2:test
ret: 29
```neplg2
#entry main
#target core
#no_prelude
fn main %fn void i32 \void:
    match -0B101:
        -0O5:
            0X1d
        _:
            0
```

## negative_hex_limit

`i32` の最小値は正の絶対値を `i32` で表現できない。

neplg2:test
ret: -2147483648
```neplg2
#entry main
#target core
#no_prelude
fn main %fn void i32 \void:
    -0X80000000
```

## binary_maximum

neplg2:test
ret: 2147483647
```neplg2
#entry main
#target core
#no_prelude
fn main %fn void i32 \void:
    0b1111111111111111111111111111111
```

## binary_digit_cannot_supply_the_next_argument

neplg2:test[compile_fail]
diag_code: type.literal.int_invalid
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
fn main %fn void i32 \void:
    add 0b102
```

## octal_digit_cannot_supply_the_next_argument

neplg2:test[compile_fail]
diag_code: type.literal.int_invalid
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
fn main %fn void i32 \void:
    add 0o18
```

## missing_digits

neplg2:test[compile_fail]
diag_code: type.literal.int_invalid
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
fn main %fn void i32 \void:
    0B
```

## invalid_hexadecimal_digit

neplg2:test[compile_fail]
diag_code: type.literal.int_invalid
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
fn main %fn void i32 \void:
    0XabcZ
```

## binary_overflow

neplg2:test[compile_fail]
diag_code: type.literal.int_invalid
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
fn main %fn void i32 \void:
    0B10000000000000000000000000000000
```

## octal_underflow

neplg2:test[compile_fail]
diag_code: type.literal.int_invalid
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
fn main %fn void i32 \void:
    -0o20000000001
```

## invalid_pattern

neplg2:test[compile_fail]
diag_code: type.literal.int_invalid
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
fn main %fn void i32 \void:
    match 0:
        0o99:
            1
        _:
            2
```
