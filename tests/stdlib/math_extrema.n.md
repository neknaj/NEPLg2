# 整数と浮動小数点数の最小値、最大値

## 符号付き整数の上下限と関数値

上下限の差が型の範囲を超えても、直接呼び出す場合と関数値を経由する場合の結果が一致する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/cast" as *
#import "core/test" as *
#import "core/traits/copy/primitive" as *
fn main %fn void i32 \void:
    let smaller %fn i32 fn i32 i32 @min
    let larger %fn i32 fn i32 i32 @max
    assert_eq -2147483648 smaller 2147483647 -2147483648
    assert_eq 2147483647 larger -2147483648 2147483647
    assert_eq -5 min -5 -5
    assert_eq 7 max 7 7
    let first %i64 shl %i64 cast 1 %i64 cast 63
    let last %i64 sub first %i64 cast 1
    assert_eq first min last first
    assert_eq last max last first
    assert_eq last max first last
    let clamped %i32:
        -17
        |> max 0
        |> min 10
    assert_eq 0 clamped
    0
```

## 最上位ビットと符号の解釈

`u8`、`u32`、`u64` の最上位ビットが 1 の値を比較し、`Ord` の順序と照合する。`min` と `max` の戻り値を、同じ型の入力と直接比較する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as m
#import "core/traits/ord" as ord
#import "core/cast" as conv
#import "core/test" as *
#import "core/traits/copy/primitive" as *
fn main %fn void i32 \void:
    let small %u8 conv::cast 127
    let large %u8 conv::cast 128
    assert_eq small m::min large small
    assert_eq large m::max small large
    assert ord::lt small large
    let a %u32 conv::cast 2147483647
    let b %u32 conv::cast -2147483648
    assert_eq a m::min b a
    assert_eq b m::max b a
    assert m::ne a b
    assert m::eq b b
    assert ord::lt a b
    assert ord::le b b
    assert m::not ord::le b a
    let minus_one %i64 conv::cast -1
    let zero %i64 conv::cast 0
    let high %u64 conv::cast minus_one
    let low %u64 conv::cast zero
    assert_eq high m::max low high
    assert_eq low m::min high low
    assert m::ne low high
    assert m::eq high high
    assert ord::lt low high
    assert ord::ge high low
    assert m::not ord::lt high high
    0
```

## 128 ビット整数の上位と下位

`i128` と `u128` では上位 64 ビットの順序が異なる。上位が等しい場合は両方とも下位 64 ビットを符号なしで比較する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/field" as *
#import "core/traits/ord" as ord
#import "core/cast" as *
#import "core/test" as *
#import "core/traits/copy/primitive" as *
fn main %fn void i32 \void:
    let zero %i64 cast 0
    let ones %i64 cast -1
    let a i128 ones zero
    let b i128 zero ones
    let c i128 ones ones
    let d u128 ones zero
    let e u128 zero ones
    let f u128 ones ones
    let signed_min min a b
    let signed_max max a b
    let unsigned_min min d e
    let unsigned_max max d e
    assert_eq ones signed_min.hi
    assert_eq zero signed_max.hi
    assert_eq zero unsigned_min.hi
    assert_eq ones unsigned_max.hi
    assert ord::lt a b
    assert ord::lt e d
    assert ord::le f f
    let left min c a
    let right max d f
    assert_eq zero left.lo
    assert_eq ones right.lo
    0
```

## 浮動小数点数の符号付きゼロと NaN

整数と同じ関数名を使う。正負のゼロを `copysign` で区別し、NaN の位置を交換して伝播を確認する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/cast" as *
#import "core/test" as *
#import "core/traits/copy/primitive" as *
fn main %fn void i32 \void:
    let nan %f32 div 0.0 0.0
    let a %f32 min nan 1.0
    let b %f32 max 1.0 nan
    assert ne a a
    assert ne b b
    assert_eq -1.0 copysign 1.0 min 0.0 -0.0
    assert_eq 1.0 copysign 1.0 max -0.0 0.0
    let zero %f64 cast 0.0
    let neg_zero %f64 cast -0.0
    let one %f64 cast 1.0
    let bad %f64 div zero zero
    let low min one bad
    let high max bad one
    assert ne low low
    assert ne high high
    assert_eq neg one copysign one min zero neg_zero
    assert_eq one copysign one max neg_zero zero
    0
```

## 符号の異なる引数

`i32` と `u32` の順序を一意に決めるには、呼び出し側で型をそろえる必要がある。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/cast" as *
fn main %fn void i32 \void:
    let n %u32 cast 42
    min -1 n
```

## 幅の異なる等値比較

`u32` と `u64` には各型の比較がある。比較の前に一方を暗黙に拡張する操作は許可しない。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/cast" as *
fn main %fn void i32 \void:
    let a %u32 cast 42
    let b %u64 cast %i64 cast 42
    if eq a b 0 1
```
