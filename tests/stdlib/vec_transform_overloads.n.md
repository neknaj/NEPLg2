# Vec の変換と分割結果の所有権

## 空の入力と全要素が同じ群に属する入力の分割

neplg2:test
ret: 44
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

fn is_even %fn i32 bool \x:
    eq rem_s x 2 0

fn main %impure fn void i32 \void:
    let initial %Vec i32 unwrap_ok new
    let zero initial |> partition @is_even |> unwrap_ok
    assert_eq_i32 0 cap matched &zero
    assert_eq_i32 0 cap rest &zero
    assert is_none get (rest &zero) 0
    free zero
    let evens %Vec i32:
        unwrap_ok new
        |> push 2 |> unwrap_ok
        |> push 6 |> unwrap_ok
    let yes evens |> partition @is_even |> unwrap_ok
    assert_eq_i32 2 cap matched &yes
    assert_eq_i32 6 unwrap get (matched &yes) 1
    assert_eq_i32 0 cap rest &yes
    free yes
    let odds %Vec i32:
        unwrap_ok new
        |> push 5 |> unwrap_ok
        |> push 3 |> unwrap_ok
    let no odds |> partition @is_even |> unwrap_ok
    assert_eq_i32 0 cap matched &no
    assert_eq_i32 2 cap rest &no
    assert_eq_i32 5 unwrap get (rest &no) 0
    assert_eq_i32 3 unwrap get (rest &no) 1
    assert is_none get (rest &no) 2
    free no
    44
```

## `Drop` 型の要素を持つ分割結果の参照と一括解放

neplg2:test
ret: 43
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/traits/drop" as *
#import "core/field" as field
#import "core/math" as *

struct Item:
    rank %i32

impl Drop for Item:
    fn drop %impure fn &Item unit \_:
        unit

fn greater_5 %fn &Item bool \item:
    gt (*field::get_ref item "rank") 5

fn main %impure fn void i32 \void:
    let left %Vec Item:
        unwrap_ok with_capacity 1
        |> push (Item 7) |> unwrap_ok
    let right %Vec Item:
        unwrap_ok with_capacity 1
        |> push (Item 2) |> unwrap_ok
        |> push (Item 3) |> unwrap_ok
    let parts vec_partition_from_parts left right
    assert_eq_i32 1 len matched &parts
    assert_eq_i32 2 len rest &parts
    assert all (matched &parts) @greater_5
    assert not any (rest &parts) @greater_5
    free parts
    43
```

## 異なる出力型を持つ `map` と空の入力の変換

neplg2:test
ret: 45
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn is_even %fn i32 bool \x:
    eq rem_s x 2 0

fn main %impure fn void i32 \void:
    let data %Vec i32:
        unwrap_ok new
        |> push 1 |> unwrap_ok
        |> push 4 |> unwrap_ok
        |> push 5 |> unwrap_ok
    let flags %Vec bool:
        unwrap_ok try_clone &data
        |> map @is_even |> unwrap_ok
    assert_eq_i32 3 cap &flags
    assert not unwrap get &flags 0
    assert unwrap get &flags 1
    assert not unwrap get &flags 2
    free flags
    let selected data |> filter @is_even |> unwrap_ok
    assert_eq_i32 1 cap &selected
    assert_eq_i32 4 unwrap get &selected 0
    free selected
    let nothing %Vec i32 unwrap_ok new
    let empty nothing |> filter @is_even |> unwrap_ok |> map @is_even |> unwrap_ok
    assert_eq_i32 0 cap &empty
    free empty
    45
```

## `matched` の参照を使用中に分割結果を解放するとエラーになる

neplg2:test[compile_fail]
diag_code: resource.borrow.move_from_shared
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

fn is_even %fn i32 bool \x:
    eq rem_s x 2 0

fn main %impure fn void i32 \void:
    let data %Vec i32:
        unwrap_ok new
        |> push 2 |> unwrap_ok
        |> push 3 |> unwrap_ok
        |> push 6 |> unwrap_ok
    let parts unwrap_ok partition data @is_even
    let borrowed matched &parts
    free parts
    len borrowed
```

## `matched` の参照から `Vec` の所有権を移すとエラーになる

neplg2:test[compile_fail]
diag_code: resource.borrow.move_from_shared
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

fn is_even %fn i32 bool \x:
    eq rem_s x 2 0

fn main %impure fn void i32 \void:
    let data %Vec i32:
        unwrap_ok new
        |> push 2 |> unwrap_ok
        |> push 3 |> unwrap_ok
        |> push 6 |> unwrap_ok
    let parts unwrap_ok partition data @is_even
    let stolen *matched &parts
    free stolen
    free parts
    42
```

## 同じ分割結果を 2 回解放するとエラーになる

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

fn is_even %fn i32 bool \x:
    eq rem_s x 2 0

fn main %impure fn void i32 \void:
    let data %Vec i32:
        unwrap_ok new
        |> push 2 |> unwrap_ok
        |> push 3 |> unwrap_ok
        |> push 6 |> unwrap_ok
    let parts unwrap_ok partition data @is_even
    free parts
    free parts
    42
```
