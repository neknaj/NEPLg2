# 同名の map を第 1 引数と関数型から選ぶ

`Option`、`Result`、`Vec`、`List` の変換関数を同時に読み込む。
型を変える変換と同じ型に戻す変換を連結し、空の入力とエラーには変換関数を適用しないことを確認する。

## map で要素の型を変える

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as *
#import "core/result" as *
#import "core/math" as *
#import "alloc/collections/vec" as *
#import "alloc/collections/list" as *

fn positive %fn i32 bool \x: gt x 0
fn score %fn bool i32 \ok: if ok 21 0
fn sum %fn i32 fn i32 i32 \a\b: add a b

fn main %impure fn void i32 \void:
    let xs %Vec i32:
        unwrap_ok new
        |> push 1 |> unwrap_ok
        |> push -1 |> unwrap_ok
    let ys %Vec i32:
        xs
        |> map @positive |> unwrap_ok
        |> map @score |> unwrap_ok
    let zs %List i32:
        unwrap_ok new
        |> push 0 |> unwrap_ok
        |> push 5 |> unwrap_ok
    let ws %List i32:
        zs
        |> map @positive |> unwrap_ok
        |> map @score |> unwrap_ok
    let result add fold &ys 0 @sum fold &ws 0 @sum
    free ys
    free ws
    result
```

## 空の入力と Err を伝播する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/list" as *
#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/result" as *
#import "core/option" as *

fn stop %fn i32 i32 \_: unwrap none
fn twice %fn i32 i32 \x: mul x 2

fn main %impure fn void i32 \void:
    let no %Option i32 none
    let error %Result i32 i32 Result::Err 2
    let empty %Vec i32 unwrap_ok new
    let values empty |> map @stop |> unwrap_ok
    let a no |> map @stop |> unwrap_or 0
    let b error |> map @stop |> unwrap_err
    let c some 20 |> map @twice |> unwrap
    let n len &values
    free values
    add add a b add c n
```

## 関数を選択してから map に渡す

同名の関数を入力型に基づいて選んだ後、条件に従ってコールバックを返す。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/result" as *
#import "core/option" as *
#import "alloc/collections/vec" as *

fn change %fn bool bool \value: not value
fn change %fn i32 i32 \value: add value 1
fn decrease %fn i32 i32 \value: sub value 1
fn choose %fn bool fn i32 i32 \up:
    if up @change @decrease

fn main %fn void i32 \void:
    let up choose true
    let down choose false
    let x some 21 |> map up |> unwrap
    let y %Result i32 i32 Result::Ok 21
    let z y |> map down |> unwrap_ok
    add x z
```
