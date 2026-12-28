# 入れ子の呼び出しと引数の制約

## 型構築子が等しい複数の候補

`Option` の要素型について、内側の候補は `str` と `i32`、外側の候補は `bool` と `i32` である。

neplg2:test
case: overload_intersection_generic_arguments
ret: 17
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as *

fn choose %fn i32 Option str \x: some "x"
fn choose %fn i32 Option i32 \x: some x
fn read %fn Option bool i32 \x: if unwrap x 1 0
fn read %fn Option i32 i32 \x: unwrap x
fn main %fn void i32 \void:
    read choose 17
```

## 外側の先行引数

第一引数に `i32` を渡すと、第二引数で `bool` を受け取る定義が候補から外れる。

neplg2:test
case: overload_intersection_previous_argument
ret: 17
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn i32 bool \x: true
fn choose %fn i32 i32 \x: x
fn read %fn bool fn bool i32 \flag\x: 0
fn read %fn i32 fn i32 i32 \a\x: x
fn read %fn i32 fn &i32 i32 \a\x: *x
fn main %fn void i32 \void:
    read 0 choose 17
```

## 外側の後続引数

第二引数に `i32` を渡すと、第一引数で `bool` を受け取る定義が候補から外れる。

neplg2:test
case: overload_intersection_following_argument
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
    read choose 17 0
```

## 式の結果による候補の制限

式全体の期待型は `i32` であり、`bool` を返す定義を除いた後で引数を照合する。

neplg2:test
case: overload_intersection_enclosing_result
ret: 17
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn i32 i32 \x: x
fn choose %fn i32 bool \x: true
fn read %fn bool bool \x: x
fn read %fn &i32 i32 \x: *x
fn read %fn i32 i32 \x: x
fn main %fn void i32 \void:
    read choose 17
```

## 複数の共通候補と適合しない具体型

内側の `str` を返す定義は外側に渡せない。`i32` と `bool` を返す二つの総称関数はともに適合する。

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude

fn choose <.T> %fn .T bool \x: true
fn choose <.T> %fn .T i32 \x: 17
fn choose %fn i32 str \x: "not accepted"
fn read %fn bool i32 \x: 1
fn read %fn i32 i32 \x: x
fn main %fn void i32 \void:
    read choose 17
```

## 適合する関数の effect

外側の引数型から impure 関数だけが選択可能である。pure 関数からの呼び出しを拒否する。

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn i32 bool \x: true
fn choose %impure fn i32 i32 \x: x
fn read %fn &i32 i32 \x: *x
fn read %fn i32 i32 \x: x
fn main %fn void i32 \void:
    read choose 17
```
