# フィールドの更新と借用の有効範囲

## 可変変数のフィールドを更新する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    put c "value" 37
    get c "value"
```

## 借用式を直接渡す

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    put &mut c "value" 37
    get c "value"
```

## 同じ可変参照を二度使用する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let r &mut c
    put r "value" 11
    put r "value" 37
    get c "value"
```

## 再借用を介して元の変数を更新する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let r &mut c
    put &mut *r "value" 37
    get c "value"
```

## 呼び出し元の値を impure 関数で更新する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn replace %impure fn &mut Cell unit \c:
    put c "value" 37

fn main %impure fn void i32 \void:
    let mut c Cell 23
    replace &mut c
    get c "value"
```

## 複製した値は更新前の値を保持する

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

#import "core/traits/copy" as *

struct Cell:
    value %i32

impl Clone for Cell:
    fn clone %fn &Cell Cell \x:
        *x

impl Copy for Cell:
    fn copy_mark %fn Cell Cell \x:
        x

fn main %fn void i32 \void:
    let mut c Cell 23
    let a c
    put c "value" 37
    get a "value"
```

## 二度の更新の間に複製した値は最初の更新結果を保持する

neplg2:test
ret: 31
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

#import "core/traits/copy" as *

struct Cell:
    value %i32

impl Clone for Cell:
    fn clone %fn &Cell Cell \x:
        *x

impl Copy for Cell:
    fn copy_mark %fn Cell Cell \x:
        x

fn main %fn void i32 \void:
    let mut c Cell 23
    put c "value" 31
    let a c
    put c "value" 37
    get a "value"
```

## 関数に渡した可変参照を介しても複製元は変化しない

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

#import "core/traits/copy" as *

struct Cell:
    value %i32

impl Clone for Cell:
    fn clone %fn &Cell Cell \x:
        *x

impl Copy for Cell:
    fn copy_mark %fn Cell Cell \x:
        x

fn replace %impure fn &mut Cell unit \c:
    put c "value" 37

fn main %impure fn void i32 \void:
    let mut c Cell 23
    let a c
    replace &mut c
    get a "value"
```

## 可変参照は分離した格納領域を指す

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

#import "core/traits/copy" as *

struct Cell:
    value %i32

impl Clone for Cell:
    fn clone %fn &Cell Cell \x:
        *x

impl Copy for Cell:
    fn copy_mark %fn Cell Cell \x:
        x

fn main %fn void i32 \void:
    let mut c Cell 23
    let r &mut c
    put r "value" 37
    get c "value"
```

## 移動したフィールドと別のフィールドを順に初期化する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

struct Pair:
    cell %Cell
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let mut a Pair c 7
    let old get a "cell"
    put a "value" 19
    put a "cell" Cell 37
    get get a "cell" "value"
```

## 別のフィールドを借用中に集成型のフィールドを更新する

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

struct Pair:
    cell %Cell
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let mut a Pair c 7
    let r get_ref &a "value"
    put a "cell" Cell 37
    *r
```

## 型引数の推論後に更新先の型が決まる

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell<.T>:
    value %.T

fn main %fn void i32 \void:
    let mut c %Cell . Cell 23
    put c "value" 37
    get c "value"
```

## unit の更新は隣のフィールドに書き込まない

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    a %unit
    value %i32

fn main %fn void i32 \void:
    let mut c Cell unit 23
    put c "a" unit
    get c "value"
```

## 組み込み命令にも同じ更新規則を適用する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    #intrinsic "set_field" <> (c,"value",37)
    get c "value"
```

## 不変変数を暗黙に可変借用できない

neplg2:test[compile_fail]
diag_code: type.mutation.immutable
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let c Cell 23
    put c "value" 37
    get c "value"
```

## 不変変数を明示的に可変借用できない

neplg2:test[compile_fail]
diag_code: type.mutation.immutable
```neplg2
#entry main
#target core
#indent 4

fn main %fn void i32 \void:
    let x 3
    let p &mut x
    *p
```

## 同名の内側の束縛の可変性を参照する

neplg2:test[compile_fail]
diag_code: type.mutation.immutable
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let c Cell 11
    put c "value" 9
    get c "value"
```

## 共有参照を介した更新を拒否する

neplg2:test[compile_fail]
diag_code: type.mutation.immutable
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    put &c "value" 37
    get c "value"
```

## フィールドの型と値の型が一致しない

neplg2:test[compile_fail]
diag_code: type.assignment.mismatch
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    put c "value" true
    get c "value"
```

## 組み込み命令にも代入の型検査を適用する

neplg2:test[compile_fail]
diag_code: type.assignment.mismatch
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    #intrinsic "set_field" <> (c,"value",true)
    get c "value"
```

## 更新するフィールドは静的に指定する

neplg2:test[compile_fail]
diag_code: type.field.invalid_access
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let i 0
    put c i 37
    get c "value"
```

## 一時値を代入先に指定できない

neplg2:test[compile_fail]
diag_code: type.field.invalid_access
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    put (Cell 22) "value" 37
    get c "value"
```

## 所有権を移した後の変数に書き込めない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let d c
    put c "value" 37
    get d "value"
```

## 所有権を移した後の可変参照に書き込めない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let r &mut c
    let s r
    put r "value" 37
    get c "value"
```

## 共有借用中のフィールドを更新できない

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let p &c
    put c "value" 37
    let q get_ref p "value"
    *q
```

## 再借用の使用中に親の参照から更新できない

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut c Cell 23
    let r &mut c
    let s &*r
    put r "value" 37
    let q get_ref s "value"
    *q
```

## 可変借用中は元の変数を複製できない

neplg2:test[compile_fail]
diag_code: resource.borrow.use_during_unique
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

#import "core/traits/copy" as *

struct Cell:
    value %i32

impl Clone for Cell:
    fn clone %fn &Cell Cell \x:
        *x

impl Copy for Cell:
    fn copy_mark %fn Cell Cell \x:
        x

fn main %fn void i32 \void:
    let mut c Cell 23
    let r &mut c
    let a c
    put r "value" 37
    get a "value"
```

## 局所変数への参照を呼び出し元のフィールドに保存できない

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn replace %impure fn &mut Cell unit \c:
    let v 37
    put c "value" &v

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    replace &mut c
    let r get c "value"
    *r
```

## 純粋関数が仮引数の参照先を更新する

neplg2:test[compile_fail]
diag_code: effect.pure.mutates_input
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn replace %fn &mut Cell unit \c:
    put c "value" 37

fn main %fn void i32 \void:
    let mut c Cell 23
    replace &mut c
    get c "value"
```

## 引数を移動しても更新対象は呼び出し元に属する

neplg2:test[compile_fail]
diag_code: effect.pure.mutates_input
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn replace %fn &mut Cell unit \c:
    let p c
    put p "value" 37

fn main %fn void i32 \void:
    let mut c Cell 23
    replace &mut c
    get c "value"
```

## 再借用を二度経由しても引数に対する更新を検出する

neplg2:test[compile_fail]
diag_code: effect.pure.mutates_input
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn replace %fn &mut Cell unit \c:
    let p &mut *c
    let q &mut *p
    put q "value" 37

fn main %fn void i32 \void:
    let mut c Cell 23
    replace &mut c
    get c "value"
```

## 別の関数から返された参照を介した更新を検出する

neplg2:test[compile_fail]
diag_code: effect.pure.mutates_input
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn own_ref %fn &mut Cell &mut Cell \r:
    r

fn replace %fn &mut Cell unit \c:
    let b own_ref c
    put b "value" 37

fn main %fn void i32 \void:
    let mut c Cell 23
    replace &mut c
    get c "value"
```

## 更新を行う impure 関数を純粋関数から呼び出す

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %i32

fn replace %impure fn &mut Cell unit \c:
    put c "value" 37

fn main %fn void i32 \void:
    let mut c Cell 23
    replace &mut c
    get c "value"
```
