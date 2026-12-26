# 同名の整数演算を引数と期待型で選択する

## 同じ数値を u8 と i32 で加算する

`u8` の 255 と 1 の和は下位 8 ビットに収まり 0 になる。`i32` の和は 256 になる。両方の `add` を同一の式から参照する。

neplg2:test
ret: 256
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math/u8" as *
#import "core/math/i32" as *

fn main %fn void i32 \void:
    let high %u8 cast 255
    let one %u8 cast 1
    let small high |> add one
    let wide add 255 1
    add wide cast small
```

## 宣言の参照順を逆転し、関数値を経由する

`@add` の型注釈で `u8` の加算を選択する。積は 254、差は 255 となる。除算と剰余の結果から元の値を復元する。

neplg2:test
ret: 255
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math/i32" as *
#import "core/math/u8" as *

fn main %fn void i32 \void:
    let combine %fn u8 fn u8 u8 @add
    let a %u8 cast 255
    let two %u8 cast 2
    let n combine (mul a two) (sub two (cast 1))
    let q n |> div_u two
    let r n |> rem_u two
    cast (add (mul q two) r)
```

## 符号なし比較の上端と等号を検査する

大小関係が逆転すると 0 を返す。等値比較、境界を含む順序比較、境界を含まない順序比較を区別する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let x %u8 cast 255
    let y %u8 cast 0
    let same and (eq x x) (ne x y)
    let strict and (lt_u y x) (gt_u x y)
    let inclusive and (le_u x x) (ge_u y y)
    let boundary and (not (lt_u x x)) (not (gt_u y y))
    if and (and same strict) (and inclusive boundary) 1 0
```

## 異なる型の整数を暗黙に加算できない

`u8` と `i32` が混在する場合、どちらの演算にも一意に変換できない。両方を同じ型にしてから加算する必要がある。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math/u8" as *
#import "core/math/i32" as *

fn main %fn void i32 \void:
    let x %u8 cast 1
    let y %i32 2
    add x y
```

## 全入力の結果を i32 の演算と照合する

各組の和、差、積は 256 を法として比較する。比較演算は真偽値を個別に検査する。除数が 0 の場合は別のテストで検査する。

neplg2:test
ret: 65536
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math" as *
#import "core/test" as *

fn check_pair %fn i32 fn i32 unit \x\y:
    let a %u8 cast x
    let b %u8 cast y
    assert eq (rem_u (add x y) 256) (cast (add a b))
    assert eq (rem_u (sub x y) 256) (cast (sub a b))
    assert eq (rem_u (mul x y) 256) (cast (mul a b))
    assert eq (eq x y) (eq a b)
    assert eq (ne x y) (ne a b)
    assert eq (lt_u x y) (lt_u a b)
    assert eq (le_u x y) (le_u a b)
    assert eq (gt_u x y) (gt_u a b)
    assert eq (ge_u x y) (ge_u a b)
    if ne y 0:
        then:
            assert eq (div_u x y) (cast (div_u a b))
            assert eq (rem_u x y) (cast (rem_u a b))
        else:
            unit

fn main %fn void i32 \void:
    let mut i 0
    while lt i 65536:
        do:
            check_pair (div_u i 256) (rem_u i 256)
            set i add i 1
    i
```

## u8 のゼロ除算はトラップを生じる

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let zero %u8 cast 0
    cast (div_u zero zero)
```

## u8 の剰余演算も除数が 0 の場合はトラップを生じる

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let one %u8 cast 1
    cast (rem_u one (sub one one))
```
