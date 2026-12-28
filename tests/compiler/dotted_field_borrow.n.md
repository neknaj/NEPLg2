# フィールドへの共有参照と所有権

## 共有借用の最終使用後に全体を移動できる

`Arena` は `Copy` を実装しない。`used` が参照を使用した後に `finish` へ構造体全体を渡す。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math/i32" as *

struct Arena:
    used %i32

struct State:
    arena %Arena
    tag %i32

fn used %fn &Arena i32 \arena:
    *field::get_ref arena "used"

fn finish %fn State i32 \state:
    state.tag

fn main %fn void i32 \void:
    let state State Arena 35 7
    let current used &state.arena
    add current finish state
```

## 入れ子のフィールドも元の構造体から借用する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math/i32" as *

struct Arena:
    used %i32

struct State:
    arena %Arena
    tag %i32

fn used %fn &Arena i32 \arena:
    *field::get_ref arena "used"

fn finish %fn State i32 \state:
    state.tag

fn main %fn void i32 \void:
    let state State Arena 35 7
    let current &state.arena.used
    let n *current
    add n finish state
```

## 同じフィールドを指定する get にも共有借用を適用する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math/i32" as *

struct Arena:
    used %i32

struct State:
    arena %Arena
    tag %i32

fn used %fn &Arena i32 \arena:
    *field::get_ref arena "used"

fn finish %fn State i32 \state:
    state.tag

fn main %fn void i32 \void:
    let state State Arena 35 7
    let current used &field::get state "arena"
    add current finish state
```

## 配列の長さを取得してから構造体ごと解放処理に渡す

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *

struct Table:
    values %Vec i32

fn release %impure fn Table unit \table:
    v::free table.values

fn main %impure fn void i32 \void:
    let empty %Vec i32 unwrap_ok v::new
    let table Table unwrap_ok v::push empty 31
    let count v::len &table.values
    release table
    count
```

## 共有参照の使用前には全体を移動できない

neplg2:test[compile_fail]
diag_code: resource.borrow.move_from_shared
```neplg2
#entry main
#target core
#no_prelude
#import "core/traits/copy/primitive" as *
#import "core/field" as field

struct Arena:
    used %i32

struct State:
    arena %Arena
    tag %i32

fn used %fn &Arena i32 \arena:
    *field::get_ref arena "used"

fn finish %fn State i32 \state:
    state.tag

fn main %fn void i32 \void:
    let state State Arena 35 7
    let saved &state.arena
    let _ finish state
    used saved
```

## スカラーの共有参照を使用中は元の構造体への代入を拒否する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#no_prelude
#import "core/traits/copy/primitive" as *
struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut cell Cell 11
    let saved &cell.value
    set cell Cell 33
    *saved
```

## 局所変数のフィールドへの参照を返せない

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#no_prelude
struct Cell:
    value %i32

fn leak %fn void &i32 \void:
    let cell Cell 11
    &cell.value

fn main %fn void i32 \void:
    let _ leak
    0
```

## 値として取り出すと所有権は移動する

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "core/traits/copy/primitive" as *
#import "core/field" as field

struct Arena:
    used %i32

struct State:
    arena %Arena
    tag %i32

fn used %fn &Arena i32 \arena:
    *field::get_ref arena "used"

fn finish %fn State i32 \state:
    state.tag

fn main %fn void i32 \void:
    let state State Arena 35 7
    let saved state.arena
    let _ used &saved
    finish state
```

## リテラルの添字で選択したタプルの要素を借用する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#no_prelude
#import "core/traits/copy/primitive" as *
#import "core/field" as field

fn main %fn void i32 \void:
    let pair Tuple:
        3
        37
    let selected &field::get pair 1
    *selected
```

## 実行時の添字では共有参照を生成できない

neplg2:test[compile_fail]
diag_code: type.field.invalid_access
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field

fn main %fn void i32 \void:
    let pair Tuple:
        3
        37
    let index 1
    let selected &field::get pair index
    *selected
```

## 領域トークンを含むフィールドの公開制限を共有借用でも維持する

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.field_access_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *

struct Holder:
    data %Result RegionToken i32 i32

fn expose %fn Holder unit \holder:
    let _ &holder.data
    unit

fn main %fn void i32 \void:
    0
```

## 再帰型に格納した共有参照を順にたどる

各段で `Option` から共有参照を取り出し、数値と次の参照を読み出す。参照先の構造体は移動しない。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as *
#import "core/field" as field
#import "core/math/i32" as *

struct Chain:
    value %i32
    parents %Option &Chain

fn sum %fn Option &Chain fn i32 i32 \parents\total:
    match parents:
        Option::None:
            total
        Option::Some layer:
            let value *field::get_ref layer "value"
            let earlier *field::get_ref layer "parents"
            sum earlier add total value

fn main %fn void i32 \void:
    let root Chain 11 Option::None
    let middle Chain 13 some &root
    let tip Chain 18 some &middle
    sum some &tip 0
```

## 共有参照の使用前に参照先への代入を拒否する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as *
#import "core/field" as field

struct Chain:
    value %i32
    parents %Option &Chain

fn main %fn void i32 \void:
    let mut root Chain 37 Option::None
    let child Chain 1 some &root
    match child.parents:
        Option::None:
            0
        Option::Some prior:
            set root Chain 5 Option::None
            *field::get_ref prior "value"
```

## 共有参照の最終使用後に参照先へ代入できる

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as *
#import "core/field" as field
#import "core/math/i32" as *

struct Chain:
    value %i32
    parents %Option &Chain

fn main %fn void i32 \void:
    let mut root Chain 37 Option::None
    let child Chain 1 some &root
    let n match child.parents:
        Option::None:
            0
        Option::Some prior:
            *field::get_ref prior "value"
    set root Chain 5 Option::None
    add n root.value
```
