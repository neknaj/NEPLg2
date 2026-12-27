# Vec の容量拡張と初期化済み要素の管理

## `Copy` 型の要素は容量拡張後も元の位置から取得できる

neplg2:test
ret: 41
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/math" as *
#import "core/test" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let empty %Vec i32 unwrap_ok with_capacity 0
    let data empty |> push 3 |> unwrap_ok |> push 7 |> unwrap_ok
    assert_eq 2 len &data
    assert_eq 2 cap &data
    assert_eq 3 unwrap get &data 0
    replace &data 1 41
    let last pop data
    assert_eq 41 unwrap item &last
    let kept into_owner last
    assert_eq 3 unwrap get &kept 0
    let removed drop_last kept
    assert_eq 0 len &removed
    let cleared removed |> push 4 |> unwrap_ok |> clear
    assert_eq 0 len &cleared
    assert_eq 2 cap &cleared
    free cleared
    41
```

## `Drop` 型の要素は置換、末尾の取り出し、破棄の後にも残存要素を参照できる

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "core/field" as field
#import "core/traits/drop" as *

struct Item:
    rank %i32

impl Drop for Item:
    fn drop %impure fn &Item unit \_:
        unit

fn is_first %fn &Item bool \item:
    eq (*field::get_ref item "rank") 3

fn verify %impure fn Vec Item impure fn Option Item i32 \v\last:
    assert_eq 1 len &v
    assert all &v @is_first
    let removed drop_last v
    assert is_empty &removed
    let cleared removed |> push (Item 5) |> unwrap_ok |> clear
    assert is_empty &cleared
    free cleared
    match last:
        Option::Some item:
            *field::get_ref &item "rank"
        Option::None:
            -1

fn main %impure fn void i32 \void:
    let empty %Vec Item unwrap_ok with_capacity 0
    let data empty |> push (Item 3) |> unwrap_ok |> push (Item 7) |> unwrap_ok
    assert any &data @is_first
    let updated data |> replace 1 (Item 42) |> unwrap_ok
    pop updated |> with_item @verify
```

## 所有権を渡す `replace` は失敗時に `Copy` 型の要素と元の配列を返す

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn recover %impure fn Vec i32 impure fn i32 i32 \original\unused:
    assert_eq 2 len &original
    assert_eq 7 unwrap get &original 0
    assert_eq 9 unwrap get &original 1
    free original
    unused

fn main %impure fn void i32 \void:
    let update %impure fn Vec i32 impure fn i32 impure fn i32 Result Vec i32 VecReplaceError i32 @replace
    let input %Vec i32 unwrap_ok filled 2 7
    let updated input |> update 1 9 |> unwrap_ok
    let err unwrap_err replace updated 2 42
    err |> into_rejected |> with_rejected @recover
```

## 所有権を移動した元の `Vec` は再利用できない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let original %Vec i32 unwrap_ok filled 2 7
    let updated unwrap_ok replace original 1 9
    free original
    free updated
    0
```
