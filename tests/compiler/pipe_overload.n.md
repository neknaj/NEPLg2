# パイプと前置呼び出しのオーバーロード解決

## pipe_consumer_selects_producer_without_annotation

`take` の第一引数は `i32` なので、`read` の結果は `i32` に決まる。

neplg2:test
ret: 41
```neplg2
#entry main
#target core
#no_prelude

fn read %fn i32 bool \x: false
fn read %fn i32 i32 \x: 41
fn take %fn i32 i32 \x: x

fn main %fn void i32 \void:
    let v read 1 |> take
    v
```

## prefix_result_selects_consumer_and_producer

結果の型注釈が `take` を選び、その第一引数の型が `read` を選ぶ。

neplg2:test
ret: 41
```neplg2
#entry main
#target core
#no_prelude

fn read %fn i32 bool \x: false
fn read %fn i32 i32 \x: 41
fn take %fn bool bool \x: x
fn take %fn i32 i32 \x: x

fn main %fn void i32 \void:
    let v %i32 take read 1
    v
```

## pipe_result_selects_consumer_and_producer

パイプで第一引数を渡しても、前置呼び出しと同じ定義を選ぶ。

neplg2:test
ret: 41
```neplg2
#entry main
#target core
#no_prelude

fn read %fn i32 bool \x: false
fn read %fn i32 i32 \x: 41
fn take %fn bool bool \x: x
fn take %fn i32 i32 \x: x

fn main %fn void i32 \void:
    let v %i32 read 1 |> take
    v
```

## pipe_result_leaves_two_candidates

どちらの `take` も `i32` を返すため、結果の型注釈だけでは `read` の結果型が決まらない。

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude

fn read %fn i32 bool \x: false
fn read %fn i32 i32 \x: 41
fn take %fn bool i32 \x: 0
fn take %fn i32 i32 \x: x

fn main %fn void i32 \void:
    let v %i32 read 1 |> take
    v
```
