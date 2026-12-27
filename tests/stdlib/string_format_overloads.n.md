# 数値と真偽値の書式化

## 引数の型と関数値

`format` と `format_radix` を直接呼び出す場合と、関数値の型から候補を決定する場合の結果を比較する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string" as *
#import "core/result" as *
#import "core/cast" as *
#import "core/math" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let render %fn i32 str @format
    let wide %fn u128 fn i32 Result str IntegerFormatError @format_radix
    let zero %i64 cast 0
    let one %i64 cast 1
    let value u128 one zero
    assert eq "true" (format true)
    assert eq "255" (format (%u8 cast 255))
    assert eq "-31" (render -31)
    assert eq (render -31) (format -31)
    assert eq "1" (format one)
    assert eq "18446744073709551616" (format value)
    assert eq "-1" (format (i128 (%i64 cast -1) (%i64 cast -1)))
    assert eq "1.25" (format (%f32 1.25))
    assert eq "1.25" (format (%f64 cast 1.25))
    assert eq "10000000000000000" (unwrap_ok (wide value 16))
    assert eq (unwrap_ok (wide value 16)) (unwrap_ok (format_radix value 16))
    0
```

## 不正な基数の保持

0 の場合も基数を検査する。返されたエラーから元の基数を取得できる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string" as *
#import "core/result" as *
#import "core/math" as *
#import "core/test" as *

fn invalid %fn i32 i32 \base:
    match format_radix 0 base:
        Result::Ok _: 10
        Result::Err error:
            match error:
                IntegerFormatError::InvalidRadix actual: actual
                IntegerFormatError::OutOfMemory: 10

fn main %fn void i32 \void:
    assert eq -2147483648 (invalid -2147483648)
    assert eq 0 (invalid 0)
    assert eq 1 (invalid 1)
    assert eq 3 (invalid 3)
    assert eq 2147483647 (invalid 2147483647)
    0
```

## 浮動小数点数の境界

整数変換の上限、無限大、NaN と負の微小な有限値を照合する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string" as *
#import "core/result" as *
#import "core/cast" as *
#import "core/math" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let zero %f64 cast 0
    let one %f64 cast 1
    let large reinterpret_i64_to_f64 (shl (%i64 cast 1086) (%i64 cast 52))
    let inf div one zero
    let negative sub zero inf
    let tiny sub zero (reinterpret_i64_to_f64 (%i64 cast 1))
    assert eq "9223372036854775808" (format large)
    assert eq "-9223372036854775808" (format (sub zero large))
    assert eq "inf" (format inf)
    assert eq "-inf" (format (%f32 cast negative))
    assert eq "-inf" (unwrap_ok (try_format negative))
    assert eq "nan" (format (div zero zero))
    assert eq "-0" (format tiny)
    0
```

## 桁数と数字の検査

小数部の桁数や各桁が範囲外なら書き込み前に失敗する。整数部は既存の文字列を受け取る。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string" as *
#import "core/result" as *
#import "core/test" as *

fn main %fn void i32 \void:
    assert (is_err (format_fixed false "0" -1 0 0 0 0 0 0))
    assert (is_err (format_fixed true "0" 2147483647 1 2 3 4 5 6))
    assert (is_err (format_fixed false "0" 6 -1 0 0 0 0 0))
    assert (is_err (format_fixed false "0" 6 0 0 0 0 0 10))
    assert eq "-7.000001" (unwrap_ok (format_fixed true "7" 6 0 0 0 0 0 1))
    0
```
