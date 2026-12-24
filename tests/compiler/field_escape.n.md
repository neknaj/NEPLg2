# フィールドの更新と借用元の寿命

## 内側のブロックで借用した値を外側のフィールドに保存できない

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            put c "value" &y
        else:
            unit
    let v get c "value"
    *v
```

## 可変参照を経由しても保存先の寿命を検査する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            let r &mut c
            put r "value" &y
        else:
            unit
    let v get c "value"
    *v
```

## 分岐で選択する参照先を両方とも検査する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    let mut d Cell &x
    if:
        true
        then:
            let y 37
            let r if true &mut c &mut d
            put r "value" &y
        else:
            unit
    let v get c "value"
    *v
```

## 再借用を経由した代入の保存先を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            let r &mut c
            let s &mut *r
            put s "value" &y
        else:
            unit
    let v get c "value"
    *v
```

## 借用元と保存先がともに外側にある場合は更新できる

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    let y 37
    if:
        true
        then:
            let r &mut c
            put r "value" &y
        else:
            unit
    let v get c "value"
    *v
```

## 戻り値が unit の関数が保存した参照を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    put cell "value" source

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            write &mut c &y
        else:
            unit
    let v get c "value"
    *v
```

## 二段階の関数呼び出しを介した代入を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    put cell "value" source

fn pass %impure fn &mut Cell impure fn &i32 unit \cell\source:
    write cell source

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            pass &mut c &y
        else:
            unit
    let v get c "value"
    *v
```

## 関数値を介した代入を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    put cell "value" source

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            let f %impure fn &mut Cell impure fn &i32 unit @write
            f &mut c &y
        else:
            unit
    let v get c "value"
    *v
```

## 呼び出し先で可変参照を再借用した場合も保存先を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    let r &mut *cell
    put r "value" source

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            write &mut c &y
        else:
            unit
    let v get c "value"
    *v
```

## 呼び出し元に残る変数の参照は保存できる

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    put cell "value" source

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    let y 37
    if:
        true
        then:
            write &mut c &y
        else:
            unit
    let v get c "value"
    *v
```

## すべての経路で参照を置換すれば古い借用を終了する

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    put cell "value" source

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            put c "value" &y
            write &mut c &x
        else:
            unit
    let v get c "value"
    *v
```

## 書き込まない経路があれば元の借用を維持する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    if false then put cell "value" source else unit

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            put c "value" &y
            write &mut c &x
        else:
            unit
    let v get c "value"
    *v
```

## 書き込む経路があれば新たな借用を検査する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    if true then put cell "value" source else unit

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            write &mut c &y
        else:
            unit
    let v get c "value"
    *v
```

## 可変参照を経由してスコープの終了前に参照先を置換できる

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            let r &mut c
            put r "value" &y
            put r "value" &x
        else:
            unit
    let v get c "value"
    *v
```

## 上書き前の参照先には再代入できる

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    put cell "value" source

fn main %impure fn void i32 \void:
    let mut x 23
    let mut c Cell &x
    let y 37
    write &mut c &y
    set x 53
    let v get c "value"
    *v
```

## 上書き後の参照先は最後の使用まで変更できない

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    put cell "value" source

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    let mut y 37
    write &mut c &y
    set y 53
    let v get c "value"
    *v
```

## 逆参照した構造体から抽出した参照を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            let mut d Cell &y
            let r &mut d
            let z get *r "value"
            put c "value" z
        else:
            unit
    let v get c "value"
    *v
```

## get_ref の戻り値を逆参照して抽出した参照を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            let mut d Cell &y
            let r get_ref &d "value"
            let z *r
            put c "value" z
        else:
            unit
    let v get c "value"
    *v
```

## 仮引数の参照先から読み出したフィールドの借用元を検査する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn select %fn &Cell &i32 \cell:
    get *cell "value"

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            let mut d Cell &y
            let z select &d
            put c "value" z
        else:
            unit
    let v get c "value"
    *v
```

## フィールドの参照先が有効なら構造体の寿命を越えて使用できる

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn select %fn &Cell &i32 \cell:
    get *cell "value"

fn main %fn void i32 \void:
    let x 23
    let mut c Cell &x
    let y 37
    if:
        true
        then:
            let mut d Cell &y
            let z select &d
            put c "value" z
        else:
            unit
    let v get c "value"
    *v
```

## 同じ参照を再び保存しても借用元は変わらない

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    let current get *cell "value"
    put cell "value" current

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x
    if:
        true
        then:
            let y 37
            put c "value" &y
            write &mut c &x
        else:
            unit
    let v get c "value"
    *v
```

## フィールドの交換後もそれぞれの借用元を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.return_escape
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

struct Cell:
    value %&i32
    other %&i32

fn write %impure fn &mut Cell impure fn &i32 unit \cell\source:
    let current get *cell "value"
    let other get *cell "other"
    put cell "value" other
    put cell "other" current

fn main %impure fn void i32 \void:
    let x 23
    let mut c Cell &x &x
    if:
        true
        then:
            let y 37
            put c "value" &y
            write &mut c &x
        else:
            unit
    let v get c "other"
    *v
```
