# 型注釈に残る型変数と入れ子の候補

## 匿名ラベルへの引数型の伝播

`%.` がある場合も、値と参照の二つの引数型に適合する結果は `i32` だけである。

neplg2:test
case: overload_intersection_anonymous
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
    read %. choose 17
```

## 型構築子の引数の推論

`%Option .` の要素型は、`choose` が返す型と `read` が受け取る型の両方から確定する。

neplg2:test
case: overload_intersection_partial_type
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
    read %Option . choose 17
```

## 後続引数と匿名ラベル

第二引数が `i32` であるため、第一引数で `bool` を受け取る定義は適合しない。

neplg2:test
case: overload_intersection_later_label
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
    read %. choose 17 0
```

## 具体的な型注釈と仮引数の不一致

`%bool` は `choose` の戻り値を固定する。外側の `read` に適合させるために `i32` を選ぶことはできない。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn i32 i32 \x: x
fn choose %fn i32 bool \x: true
fn read %fn i32 i32 \x: x
fn read %fn &i32 i32 \x: *x
fn main %fn void i32 \void:
    read %bool choose 17
```
