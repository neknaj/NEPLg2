# 構造体に格納した Vec の所有権

## 定義元で長さを読み、所有者を一度だけ取り出す

neplg2:test
ret: 1
```neplg2
#entry main
#target std
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/field" as field
struct Holder:
    values %Vec i32
fn main %impure fn void i32 \void:
    let v %Vec i32:
        unwrap_ok new
        |> push 42 |> unwrap_ok
    let h Holder v
    let n len field::get_ref &h "values"
    free field::get h "values"
    n
```

## 同じ Vec を二度格納できない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target std
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/field" as field
struct Holder:
    values %Vec i32
fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok new
    let h Holder v
    let k Holder v
    free field::get h "values"
    free field::get k "values"
    0
```

## 借用した値から解放の権限を取得できない

neplg2:test[compile_fail]
diag_code: resource.owner.no_free_obligation
```neplg2
#entry main
#target std
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/field" as field
struct Holder:
    values %Vec i32
fn steal %fn &Holder Vec i32 \h:
    *field::get_ref h "values"
fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok new
    let h Holder v
    let k steal &h
    free k
    free field::get h "values"
    0
```

## Vec を包んだ型に Copy を実装できない

neplg2:test[compile_fail]
diag_code: type.copy_impl.target_not_copy
```neplg2
#entry main
#target std
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/field" as field
struct Holder:
    values %Vec i32
impl Clone for Holder:
    fn clone %fn &Holder Holder \x:
        *x
impl Copy for Holder:
    fn copy_mark %fn Holder Holder \x:
        x
fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok new
    let h Holder v
    let k h
    free field::get h "values"
    free field::get k "values"
    0
```

## 型引数と列挙型を介して所有者を保持する場合も Copy を実装できない

neplg2:test[compile_fail]
diag_code: type.copy_impl.target_not_copy
```neplg2
#entry main
#target std
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/field" as field
struct Envelope<.T>:
    item %.T
enum Holder:
    Some %Envelope Vec i32
    Empty
impl Clone for Holder:
    fn clone %fn &Holder Holder \x:
        *x
impl Copy for Holder:
    fn copy_mark %fn Holder Holder \x:
        x
fn main %impure fn void i32 \void:
    0
```
