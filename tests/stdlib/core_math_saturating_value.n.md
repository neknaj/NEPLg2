# 値の型による飽和演算

## 通常の整数と飽和演算の併用

以下の例では、型を指定しない加算に `i32` を用いる。`Saturating` で包んだカウンタは加算の時点で上限に達し、その後に 1 を引くと上限より 1 小さくなる。

neplg2:test
ret: 2147483646
```neplg2
#entry main
#target core
#import "core/math" as *
#import "core/math/saturating/value" as *
#import "core/test" as *

fn update %fn Saturating i32 fn Saturating i32 Saturating i32 \count\step:
    sub add count step step

fn main %fn void i32 \void:
    let ordinary add 2147483647 1
    assert eq ordinary -2147483648
    let result update 2147483647 1
    result.value
```

## 変換の期待型と演算の選択

`core/cast` の数値変換と `Saturating` の構築に同じ `cast` を使う。通常の整数を取り出した後は、モジュール名で指定した演算とも比較できる。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/math/saturating/value" as *
#import "core/math/saturating" as saturating
#import "core/math" as *
#import "core/cast" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let low %Saturating i32 cast -2147483648
    let one %Saturating i32 cast 1
    let difference sub low one
    let product mul low Saturating -1
    let raw %i32 cast product
    assert eq difference.value -2147483648
    assert eq raw saturating::mul -2147483648 -1
    let wide %i64 cast 21
    let item %Saturating i64 cast wide
    let doubled %i64 cast add item item
    cast doubled
```

## 64 ビットの境界と演算の連鎖

下限と −1 の積はどちらの順でも上限になる。`0` から下限を引く場合も上限になる。同じ値を複数回使い、各演算後の型と全 64 ビットを調べる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/math/saturating/value" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let low -9223372036854775808
    let high 9223372036854775807
    let minimum Saturating low
    let maximum Saturating high
    let minus_one %Saturating i64 -1
    let zero %Saturating i64 0
    let left mul minimum minus_one
    let right mul minus_one minimum
    let difference sub zero minimum
    let sum add minimum minus_one
    let exact sub add maximum minus_one minus_one
    assert eq left.value high
    assert eq right.value high
    assert eq difference.value high
    assert eq sum.value low
    assert eq exact.value high
    0
```

## 整数リテラルの文脈

第 1 引数の型が `Saturating i32` なら、裸の `1` にも同じ型を適用できる。式全体の型を指定した場合は、入れ子の演算とパイプの各段にも整数幅が伝わる。

neplg2:test
ret: 4
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/math/saturating/value" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let count Saturating 3
    let result add count 1
    let narrow %Saturating i32 sub add 2147483647 1 1
    let wide %Saturating i64 9223372036854775807 |> add 1 |> sub 1
    assert eq narrow.value 2147483646
    assert eq wide.value 9223372036854775806
    result.value
```

## 型が確定した整数の引き渡し

`step` の型は `i32` に確定している。`Saturating i32` と組み合わせる場合は明示的な構築または変換を要する。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/math/saturating/value" as *

fn main %fn void i32 \void:
    let count Saturating 3
    let step %i32 1
    let result add count step
    result.value
```

## 異なる整数幅の混在

両方を `Saturating` で包んでも、整数幅が異なる乗算は受理しない。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/math/saturating/value" as *

fn main %fn void i32 \void:
    let small Saturating 3
    let wide %Saturating i64 2
    let result mul small wide
    result.value
```
