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
