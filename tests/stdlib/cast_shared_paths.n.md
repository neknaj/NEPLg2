# 幅と符号の異なる整数の変換

## 座標の整数値を単精度に丸める

`i32` の上下限、`f32` で全整数を正確に表現できる境界とその前後を検査する。
`i32` からの直接変換と `i64` への符号拡張を経由する変換を、それぞれ既知のビット列と照合する。
中間値を丸める方向は、最下位ビットが偶数になる側である。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/test" as *
#import "core/traits/copy/primitive" as *

fn verify %fn i32 fn i32 unit \value\bits:
    let direct %f32 cast value
    let widened %i64 cast value
    let via_i64 %f32 cast widened
    assert_eq bits bitcast direct
    assert_eq bits bitcast via_i64

fn main %fn void i32 \void:
    verify 0 0
    verify -1 -1082130432
    verify -2147483648 -822083584
    verify 2147483647 1325400064
    verify 16777215 1266679807
    verify 16777216 1266679808
    verify 16777217 1266679808
    verify 16777219 1266679810
    verify -16777217 -880803840
    verify -16777219 -880803838
    0
```

## 同じ幅の整数の符号変換

`core/cast/signedness` だけを変換のために読み込み、pure 関数から呼び出す。
関数値と直接呼出しを併用し、各方向の変換で最上位ビットを保持することを検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast/signedness" as *
#import "core/math/convert/width" as { extend_s }
#import "core/test" as *
#import "core/traits/copy/primitive" as *

fn main %fn void i32 \void:
    let as_unsigned %fn i32 u32 @cast
    let as_signed %fn u64 i64 @cast
    let high %u32 as_unsigned -2147483648
    assert_eq -2147483648 cast high
    let all %i64 extend_s -1
    let bits %u64 cast all
    assert_eq all as_signed bits
    0
```

## 128 ビット整数の符号変換

上位と下位で異なる値を使用し、両方向の変換で各 64 ビットの値と順序を検査する。
直接呼び出しと関数値の呼び出しで同じ結果を要求する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math/int128/types" as *
#import "core/math/i64/bitwise/shift" as { shl }
#import "core/test" as *
#import "core/traits/copy/primitive" as *

fn verify %fn i64 fn i64 unit \high\low:
    let signed i128 high low
    let bits %u128 cast signed
    assert_eq high bits.hi
    assert_eq low bits.lo
    let restored cast bits
    assert_eq high restored.hi
    assert_eq low restored.lo
    let as_signed %fn u128 i128 @cast
    let as_unsigned %fn i128 u128 @cast
    let signed_again as_signed bits
    assert_eq high signed_again.hi
    assert_eq low signed_again.lo
    let unsigned_again as_unsigned signed
    assert_eq high unsigned_again.hi
    assert_eq low unsigned_again.lo

fn main %fn void i32 \void:
    verify shl %i64 cast 1 %i64 cast 63 %i64 cast 0
    verify %i64 cast -1 %i64 cast 7
    verify %i64 cast -1 %i64 cast -1
    verify %i64 cast 0 %i64 cast -1
    verify %i64 cast 123 %i64 cast -456
    0
```
