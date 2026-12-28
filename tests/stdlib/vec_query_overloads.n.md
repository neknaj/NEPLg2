# Vec の述語と借用

## `Copy` 型では述語の引数型に従って値または参照を渡す

neplg2:test
ret: 41
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *
#import "alloc/collections/vec" as *

fn is_zero %fn i32 bool \v:
    eq v 0

fn is_negative %fn &i32 bool \v:
    lt *v 0

fn main %impure fn void i32 \void:
    let data %Vec i32 unwrap_ok filled 3 0
    assert_eq 3 count &data @is_zero
    assert_eq 0 count &data @is_negative
    assert any &data @is_zero
    assert not any &data @is_negative
    assert all &data @is_zero
    assert not all &data @is_negative
    assert is_none find_index &data @is_negative
    assert_eq 0 unwrap get &data 1
    assert is_none get &data -1
    assert is_none get &data 3
    free data
    41
```

## 同名の述語は関数型の注釈で区別できる

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn positive %fn i32 bool \x:
    gt x 0

fn positive %fn &i32 bool \x:
    ge *x 0

fn main %impure fn void i32 \void:
    let data %Vec i32 unwrap_ok filled 3 0
    let by_ref %fn &i32 bool @positive
    let by_value %fn i32 bool @positive
    let n &data |> count by_ref
    assert_eq 0 count &data by_value
    assert_eq 3 n
    assert all &data %fn &i32 bool @positive
    assert not any &data %fn i32 bool @positive
    free data
    n
```

## 値と参照の両方を受理する場合は曖昧性を診断する

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn positive %fn i32 bool \x:
    gt x 0

fn positive %fn &i32 bool \x:
    ge *x 0

fn main %impure fn void i32 \void:
    let data %Vec i32 unwrap_ok filled 3 0
    let n count &data @positive
    free data
    n
```

## `Drop` のみを実装した要素では同名の述語から借用を選択する

空の配列には参照できる要素が存在しない。要素を追加した後は、述語が一致する添字と要素数を検査する。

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

fn positive %fn Item bool \_:
    false

fn positive %fn &Item bool \item:
    gt *field::get_ref item "rank" 0

fn main %impure fn void i32 \void:
    let empty %Vec Item unwrap_ok new
    assert_eq 0 count &empty @positive
    assert not any &empty @positive
    assert all &empty @positive
    assert is_none find_index &empty @positive
    let data empty |> push Item 0 |> unwrap_ok |> push Item 2 |> unwrap_ok
    assert_eq 1 count &data @positive
    assert any &data @positive
    assert not all &data @positive
    assert_eq 1 unwrap find_index &data @positive
    assert_eq 2 len &data
    free data
    42
```

## `contains` は引数型で配列と集合を区別する

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "alloc/collections/btreeset" as *
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let initial %Vec i32 empty
    assert not contains &initial 5
    let values initial |> push 5 |> unwrap_ok |> push 5 |> unwrap_ok
    let keys %BTreeSet i32:
        unwrap_ok new
        |> insert 8 |> unwrap_ok
    let present &values |> contains 5
    assert present
    assert not contains &values 8
    assert contains &keys 8
    let absent &keys |> contains 5
    assert not absent
    let n add len &values len &keys
    free keys
    free values
    n
```

## `contains` は構造体の `Eq` 実装を使用する

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *
#import "core/field" as *
#import "core/traits/copy" as *
#import "core/traits/eq" as *

struct Entry:
    index %i32
    note %i32
impl Clone for Entry:
    fn clone %fn &Entry Entry \v: *v
impl Copy for Entry:
    fn copy_mark %fn Entry Entry \v: v
impl Eq for Entry:
    fn eq %fn Entry fn Entry bool \a\b:
        eq a.index b.index

fn main %impure fn void i32 \void:
    let values %Vec Entry:
        unwrap_ok new
        |> push Entry 1 7 |> unwrap_ok
        |> push Entry 2 8 |> unwrap_ok
    let has %fn &Vec Entry fn Entry bool @contains
    assert has &values Entry 2 9
    assert not has &values Entry 3 7
    let n len &values
    free values
    n
```
