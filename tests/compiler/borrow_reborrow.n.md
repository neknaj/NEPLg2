# 参照の起点と再借用

構造体のフィールドを借用すると、そのフィールドを含む値への代入は最後の参照まで制限される。局所変数や関数を経由しても借用元は変わらない。

## 元の値から直接フィールドを借用する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Item:
    value %i32

fn main %fn void i32 \void:
    let mut data Item 2
    let p field::get_ref &data "value"
    set data Item 3
    *p
```

## 共有参照を局所変数に束縛してからフィールドを借用する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Item:
    value %i32

fn main %fn void i32 \void:
    let mut data Item 2
    let mid &data
    let p field::get_ref mid "value"
    set data Item 3
    *p
```

## 関数が返したフィールドの参照を使う前に借用元へ代入する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Item:
    value %i32

fn borrow_item %fn &Item &i32 \item:
    field::get_ref item "value"

fn main %fn void i32 \void:
    let mut data Item 2
    let p borrow_item &data
    set data Item 3
    *p
```

## 引数の参照を別の変数に束縛してから再借用して返す

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Item:
    value %i32

fn borrow_item %fn &Item &i32 \item:
    let alias item
    field::get_ref alias "value"

fn main %fn void i32 \void:
    let mut data Item 2
    let p borrow_item &data
    let r *p
    set data Item 3
    r
```

## 引数の中の参照を再借用した場合も元の値への代入を制限する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Item:
    value %i32

struct Check:
    parent %&Item

fn borrow_item %fn Check &i32 \wrapper:
    let item field::get wrapper "parent"
    field::get_ref item "value"

fn main %fn void i32 \void:
    let mut data Item 2
    let p borrow_item Check &data
    set data Item 3
    *p
```

## 構造体から取り出した参照の再借用が終われば代入できる

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Item:
    value %i32

struct Check:
    parent %&Item

fn borrow_item %fn Check &i32 \wrapper:
    let item field::get wrapper "parent"
    field::get_ref item "value"

fn main %fn void i32 \void:
    let mut data Item 2
    let p borrow_item Check &data
    let r *p
    set data Item 3
    r
```

## 局所変数への参照は関数を経由しても返せない

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Item:
    value %i32

fn borrow_item %fn &Item &i32 \item:
    field::get_ref item "value"

fn dangling %fn void &i32 \void:
    let mut data Item 2
    let p borrow_item &data
    p

fn main %fn void i32 \void:
    let r dangling
    *r
```

## 共有参照を再借用して返す

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4

fn borrow %fn &i32 &i32 \x:
    &*x

fn main %fn void i32 \void:
    let mut x 3
    let y borrow &x
    set x 9
    *y
```

## 可変参照を共有参照として再借用する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4

fn main %fn void i32 \void:
    let mut x 3
    let ptr &mut x
    let y &*ptr
    set x 9
    *y
```

## 可変参照から得た共有参照を返す

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4

fn borrow %fn &mut i32 &i32 \x:
    &*x

fn main %fn void i32 \void:
    let mut x 3
    let y borrow &mut x
    set x 9
    *y
```

## 再借用した共有参照の使用後に代入できる

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4

fn borrow %fn &mut i32 &i32 \x:
    &*x

fn main %fn void i32 \void:
    let mut x 3
    let y borrow &mut x
    let n *y
    set x 9
    n
```

## 可変参照を再借用して返す

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_unique
```neplg2
#entry main
#target core
#indent 4

fn borrow %fn &mut i32 &mut i32 \x:
    &mut *x

fn main %fn void i32 \void:
    let mut x 3
    let y borrow &mut x
    set x 9
    *y
```

## 再借用した可変参照から値を読み出せる

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4

fn borrow %fn &mut i32 &mut i32 \x:
    &mut *x

fn main %fn void i32 \void:
    let mut x 3
    let y borrow &mut x
    *y
```

## 共有参照から可変参照を返せない

neplg2:test[compile_fail]
diag_code: type.mutation.immutable
```neplg2
#entry main
#target core
#indent 4

fn borrow %fn &i32 &mut i32 \x:
    &mut *x

fn main %fn void i32 \void:
    let mut x 3
    let y borrow &x
    *y
```

## 局所変数の共有参照からも可変参照を作れない

neplg2:test[compile_fail]
diag_code: type.mutation.immutable
```neplg2
#entry main
#target core
#indent 4

fn main %fn void i32 \void:
    let mut x 3
    let ptr &x
    let y &mut *ptr
    *y
```
