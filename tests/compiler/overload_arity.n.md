# 前置式で引数の個数が異なる同名関数を呼び出す

## pipe_recounts_arguments_after_inner_reduction

`step 3 4` は 1 個の引数である。`choose` の第 1 引数が `i32` なので、最後の `5` は第 4 引数に属する。

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn bool fn i32 i32 \flag\x: if flag x 0
fn choose %fn i32 fn i32 fn i32 fn i32 i32 \x\y\start\end: end
fn step %fn i32 fn i32 i32 \a\b: a
fn step %fn bool fn bool bool \a\b: a
fn main %fn void i32 \void:
    1 |> choose 2 step 3 4 5 |> step 6
```

## nested_prefix_call_leaves_arguments_for_its_consumer

`choose true 8` に続く `9` と `10` は `third` の引数である。長い候補の第 1 引数は `i32` なので、`true` を受け取れない。

neplg2:test
ret: 10
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn i32 fn i32 fn i32 fn i32 i32 \x\y\start\end: end
fn choose %fn bool fn i32 i32 \flag\x: if flag x 0
fn third %fn i32 fn i32 fn i32 i32 \a\b\c: c
fn main %fn void i32 \void:
    third choose true 8 9 10
```

## matching_argument_prefixes_are_ambiguous

`.T` に `i32` を代入すると、短い候補の引数列が長い候補の先頭と一致する。

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude

fn choose <.T> %fn .T fn i32 i32 \first\second: second
fn choose %fn i32 fn i32 fn i32 i32 \first\second\third: third
fn main %fn void i32 \void:
    0
```

## 式末で引数を取らない関数を選択する

`seed` の定義に続いて 2 引数の `add` を同名で取り込む。`value` の引数には `Data` を返す候補が必要である。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
struct Data:
    id %i32
fn seed %fn void Data \void: Data 42
#import "core/math/i32/arith" as { add as seed }
fn value %fn Data i32 \x: x.id
fn main %fn void i32 \void:
    value seed
```

## 引数を取らない同名関数を戻り値の型で区別する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
fn seed %fn void i32 \void: 42
fn seed %fn void bool \void: false
fn value %fn i32 i32 \x: x
fn main %fn void i32 \void:
    value seed
```
