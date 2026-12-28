# 並べ替えにおける値の保持

## 同順位の構造体を区別する

各項目の `key` だけを比較する。`flag` は項目ごとに異なる 1 ビットを持つ。
同じ順位の項目の順序を指定せず、各順位に含まれる全項目を照合する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/field" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "core/math/i32/compare" as cmp
#import "core/math/i32/bitwise/binary" as bits
#import "core/traits/copy" as *
#import "core/traits/ord" as *

struct Entry:
    key %i32
    flag %i32

impl Clone for Entry:
    fn clone %fn &Entry Entry \self: *self

impl Copy for Entry:
    fn copy_mark %fn Entry Entry \self: self

impl Ord for Entry:
    fn lt %fn Entry fn Entry bool \a\b: cmp::lt a.key b.key
    fn le %fn Entry fn Entry bool \a\b: cmp::le a.key b.key

fn sample %impure fn void Vec Entry \void:
    let values %Vec Entry:
        unwrap_ok v::new
        |> v::push Entry 2 1 |> unwrap_ok
        |> v::push Entry 1 2 |> unwrap_ok
        |> v::push Entry 2 4 |> unwrap_ok
        |> v::push Entry 0 8 |> unwrap_ok
        |> v::push Entry 1 16 |> unwrap_ok
        |> v::push Entry 1 32 |> unwrap_ok
    values

fn check %impure fn &Vec Entry unit \values:
    assert_eq 6 v::len values
    assert v::is_sorted values
    let a unwrap v::get values 0
    let b unwrap v::get values 1
    let c unwrap v::get values 2
    let d unwrap v::get values 3
    let e unwrap v::get values 4
    let f unwrap v::get values 5
    assert_eq 0 a.key
    assert_eq 8 a.flag
    assert_eq 1 b.key
    assert_eq 1 c.key
    assert_eq 1 d.key
    assert_eq 50 bits::or b.flag bits::or c.flag d.flag
    assert_eq 2 e.key
    assert_eq 2 f.key
    assert_eq 5 bits::or e.flag f.flag

fn main %impure fn void i32 \void:
    let quick sample
    unwrap_ok v::sort_quick &quick
    check &quick
    v::free quick
    let heap unwrap_ok v::sort_heap sample
    check &heap
    v::free heap
    0
```

## 最上位ビットを含む符号なし整数

`u32` の符号付き整数との境界と、下位 32 ビットがすべて同じ `u64` を含む。
各要素の型を維持したまま `Ord` で順序を検査し、`Eq` で位置ごとの値を照合する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *
#import "core/cast" as *
#import "core/math/i64/bitwise/shift" as *
#import "core/traits/copy/primitive" as *

fn main %impure fn void i32 \void:
    let low %u32 cast 2147483647
    let high %u32 cast -2147483648
    let last %u32 cast -1
    let words %Vec u32:
        unwrap_ok v::new
        |> v::push high |> unwrap_ok
        |> v::push last |> unwrap_ok
        |> v::push low |> unwrap_ok
        |> v::push high |> unwrap_ok
    unwrap_ok v::sort_heap &words
    assert v::is_sorted &words
    assert_eq low unwrap v::get &words 0
    assert_eq high unwrap v::get &words 1
    assert_eq high unwrap v::get &words 2
    assert_eq last unwrap v::get &words 3
    v::free words
    let zero %u64 cast %i64 cast 0
    let middle %u64 cast shl %i64 cast 1 %i64 cast 32
    let top %u64 cast shl %i64 cast 1 %i64 cast 63
    let input %Vec u64:
        unwrap_ok v::new
        |> v::push top |> unwrap_ok
        |> v::push zero |> unwrap_ok
        |> v::push middle |> unwrap_ok
    let wide unwrap_ok v::sort_quick input
    assert v::is_sorted &wide
    assert_eq zero unwrap v::get &wide 0
    assert_eq middle unwrap v::get &wide 1
    assert_eq top unwrap v::get &wide 2
    v::free wide
    0
```
