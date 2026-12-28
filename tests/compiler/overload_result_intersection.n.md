# 入れ子の呼び出しの共通候補

## 値と参照の引数

内側の呼び出しは `i32` または `bool` を返す。外側が受け取る `i32` と `&i32` に適合するのは `i32` だけである。

neplg2:test
case: overload_intersection_reference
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
    read choose 17
```

## 戻り値と引数の異なる候補集合

宣言順を反転し、外側の別候補を `str` とする。共通の型は依然として `i32` である。

neplg2:test
case: overload_intersection_distinct
ret: 17
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn i32 bool \x: true
fn choose %fn i32 i32 \x: x
fn read %fn str i32 \x: 1
fn read %fn i32 i32 \x: x
fn main %fn void i32 \void:
    read choose 17
```

## 総称関数の値と参照

`Result` を消費する定義と借用する定義のうち、内側の関数の戻り値に適合するのは値を受け取る定義だけである。

neplg2:test
case: overload_intersection_generic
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
    plain::is_ok choose r
fn main %impure fn void i32 \void:
    let input %Result i32 str Result::Ok 17
    if judge input 17 0
```

## 二つの共通候補

`i32` と `bool` のいずれも両方の呼び出しに適合する。外側の戻り値が `i32` に定まっても、引数型は確定しない。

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
    read choose 17
```
