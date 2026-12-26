# Eq と Ord の[選択/せんたく]

## [目的/もくてき]

- `core/traits/eq`
- `core/traits/ord`
- `alloc/collections/vec/sort`

の[接続/せつぞく]が stdlib [側/がわ]で[一貫/いっかん]していることを[確/たし]かめます。

## [何/なに]を[確/たし]かめるか

- `Eq` trait [経由/けいゆ]の[等値比較/とうちひかく]が[基本型/きほんがた]で[使/つか]えること
- `Ord` trait [経由/けいゆ]の[順序比較/じゅんじょひかく]が[基本型/きほんがた]で[使/つか]えること
- `vec/sort` が[局所/きょくしょ] trait ではなく `core/traits/ord` を[使/つか]って[整列/せいれつ]できること

## Eq trait [経由/けいゆ]で[等値比較/とうちひかく]できる

neplg2:test
ret: 1
```neplg2
#entry main
#target core

#import "core/traits/eq" as *
#import "core/math/bool" as *

fn main %fn void i32 \void:
    if and eq 42 42 ne 42 7 then 1 else 0
```

## Ord trait [経由/けいゆ]で[順序比較/じゅんじょひかく]できる

neplg2:test
ret: 1
```neplg2
#entry main
#target core

#import "core/traits/ord" as *
#import "core/math/bool" as *

fn main %fn void i32 \void:
    if and lt 2 3 ge 3 3 then 1 else 0
```

## vec sort は core/traits/ord を[使/つか]って[昇順/しょうじゅん]に[整列/せいれつ]する

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#target std

#import "std/test" as *
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/option" as *
#import "core/field" as *
#import "core/math" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok push v0 4;
    let v2 %Vec i32 unwrap_ok push v1 1;
    let v3 %Vec i32 unwrap_ok push v2 3;
    let v4 %Vec i32 unwrap_ok push v3 2;
    let s %Vec i32 unwrap_ok sort_quick v4;
    let b0 %bool match get &s 0:
        Option::Some x:
            eq x 1
        Option::None:
            false
    let b1 %bool match get &s 1:
        Option::Some x:
            eq x 2
        Option::None:
            false
    let b2 %bool match get &s 2:
        Option::Some x:
            eq x 3
        Option::None:
            false
    let b3 %bool match get &s 3:
        Option::Some x:
            eq x 4
        Option::None:
            false
    let checks:
        checks_new
        |> checks_push assert b0
        |> checks_push assert b1
        |> checks_push assert b2
        |> checks_push assert b3
    free s;
    let shown checks_print_report checks
    checks_exit_code shown
```

## 同じ値の大小関係と同値関係を利用者定義型の実装から選択する

neplg2:test
ret: 19
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/field" as *
#import "core/test" as *
#import "core/traits/eq" as *
#import "core/traits/ord" as *

struct Priority:
    rank %i32

impl Ord for Priority:
    fn lt %fn Priority fn Priority bool \a\b:
        gt (get a "rank") (get b "rank")
    fn le %fn Priority fn Priority bool \a\b:
        ge (get a "rank") (get b "rank")

impl Eq for Priority:
    fn eq %fn Priority fn Priority bool \a\b:
        eq (get a "rank") (get b "rank")

fn before <.T: Ord> %fn .T fn .T bool \a\b:
    a |> lt b

fn different <.T: Eq> %fn .T fn .T bool \a\b:
    ne a b

fn main %fn void i32 \void:
    assert lt 2 5
    assert before 2 5
    assert before (Priority 5) (Priority 2)
    assert lt (Priority 5) (Priority 2)
    assert le (Priority 5) (Priority 5)
    assert gt (Priority 2) (Priority 5)
    assert ge (Priority 2) (Priority 2)
    assert eq (Priority 3) (Priority 3)
    assert ne (Priority 3) (Priority 4)
    assert different (Priority 2) (Priority 5)
    let earlier %fn Priority fn Priority bool @lt
    if earlier (Priority 5) (Priority 2) 19 0
```

## Eq と Ord の型引数を基本型の一方だけに固定しない

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude
#import "core/traits/ord" as *
#import "core/traits/eq" as *
#import "core/test" as *
#import "core/cast" as *

fn main %fn void i32 \void:
    let low %u8 cast 0
    let high %u8 cast 255
    assert lt false true
    assert gt true false
    assert lt low high
    assert ge high high
    assert ne low high
    assert eq "AあB" "AあB"
    assert ne "AあB" "AB"
    if le 5 5 7 0
```

## 比較不能な値と同順位の値を区別する

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as math
#import "core/traits/ord" as ord
#import "core/test" as *

fn ascending <.T: Ord> %fn .T fn .T bool \a\b:
    ord::le a b

fn descending <.T: Ord> %fn .T fn .T bool \a\b:
    a |> ord::ge b

fn main %fn void i32 \void:
    let x math::reinterpret_i32_to_f32 0x7fc00000
    let y math::promote_f32_to_f64 x
    let n math::reinterpret_i32_to_f32 -2147483648
    let p math::reinterpret_i32_to_f32 0
    let z math::promote_f32_to_f64 p
    assert math::not ord::lt x x
    assert math::not ord::gt x x
    assert math::not ord::le x x
    assert math::not ord::ge x x
    assert math::not ascending x p
    assert math::not ascending p x
    assert math::not descending x p
    assert math::not descending p x
    assert math::not ascending y z
    assert math::not ascending z y
    assert math::not descending y z
    assert math::not descending z y
    assert ascending n p
    assert descending p n
    assert ascending z z
    assert descending z z
    23
```
