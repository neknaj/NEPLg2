# パイプの両側の型制約

## 値と参照の入力

左辺の戻り値は `i32` または `bool` である。右辺が受け取れる `i32` と `&i32` のうち、左辺から渡せる型は `i32` だけである。

neplg2:test
case: overload_pipe_intersection_reference
ret: 17
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn i32 i32 \x: x
fn choose %fn i32 bool \x: true
fn read %fn i32 i32 \x: x
fn read %fn &i32 i32 \x: *x
fn main %fn void i32 \void:
    choose 17 |> read
```

## 後続引数による候補の制限

最後の `0` には `i32` の型がある。`read` の第二引数を確認してから第一引数と `choose` の結果を照合する。

neplg2:test
case: overload_pipe_intersection_following_argument
ret: 17
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn i32 bool \x: true
fn choose %fn i32 i32 \x: x
fn read %fn bool fn bool i32 \x\flag: 0
fn read %fn i32 fn i32 i32 \x\a: x
fn read %fn &i32 fn i32 i32 \x\a: *x
fn main %fn void i32 \void:
    17 |> choose |> read 0
```

## 複数段のパイプと総称関数

中間の `choose` は `Result` または `bool` を返す。後続の `is_ok` が受理するのは値または参照の `Result` である。

neplg2:test
case: overload_pipe_intersection_generic
ret: 17
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as plain
#import "core/result" as { Result }

fn choose <.T, .E> %fn Result .T .E bool \r: true
fn choose <.T, .E> %impure fn Result .T .E Result .T .E \r: r
fn judge <.T, .E> %impure fn Result .T .E bool \r:
    r |> choose |> plain::is_ok
fn main %impure fn void i32 \void:
    let input %Result i32 str Result::Ok 17
    if judge input 17 0
```

## 二つの共通候補

`i32` と `bool` がともに適合する場合は、パイプ内でも候補を一意に選べない。

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn i32 i32 \x: x
fn choose %fn i32 bool \x: true
fn read %fn i32 i32 \x: x
fn read %fn bool i32 \x: if x 1 0
fn main %fn void i32 \void:
    choose 17 |> read
```
