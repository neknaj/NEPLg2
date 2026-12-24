# 引数の参照と戻り値の対応

`pair &a &b` は二つの参照を別々のフィールドに格納する。呼び出し後に右側だけを使う場合、`b` の借用は続き、`a` の借用は終了する。

## 右側を参照するとき右側の借用元に代入できない

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Pair:
    left %&i32
    right %&i32

fn pair %fn &i32 fn &i32 Pair \a\b:
    Pair a b

fn first %fn Pair &i32 \p:
    field::get p "left"

fn main %fn void i32 \void:
    let mut a 1
    let mut b 2
    let p pair &a &b
    set b 9
    *field::get p "right"
```

## 右側だけを参照するとき左側の借用元に代入できる

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Pair:
    left %&i32
    right %&i32

fn pair %fn &i32 fn &i32 Pair \a\b:
    Pair a b

fn first %fn Pair &i32 \p:
    field::get p "left"

fn main %fn void i32 \void:
    let mut a 1
    let mut b 2
    let p pair &a &b
    set a 9
    *field::get p "right"
```

## 関数から返された左側の参照を使う前に左側の借用元に代入できない

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Pair:
    left %&i32
    right %&i32

fn pair %fn &i32 fn &i32 Pair \a\b:
    Pair a b

fn first %fn Pair &i32 \p:
    field::get p "left"

fn main %fn void i32 \void:
    let mut a 1
    let mut b 2
    let p pair &a &b
    let ref first p
    set a 9
    *ref
```

## 関数から返された左側の参照は右側への代入を妨げない

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Pair:
    left %&i32
    right %&i32

fn pair %fn &i32 fn &i32 Pair \a\b:
    Pair a b

fn first %fn Pair &i32 \p:
    field::get p "left"

fn main %fn void i32 \void:
    let mut a 1
    let mut b 2
    let p pair &a &b
    let ref first p
    set b 9
    *ref
```

## 別の構造体に移した参照も借用元への代入を制限する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Source:
    value %&i32
    tag %i32

struct Next:
    label %i32
    origin %&i32

fn initial_source %fn &i32 Source \x:
    Source x 0

fn adapt %fn Source Next \s:
    Next 1 field::get s "value"

fn read %fn Next i32 \n:
    *field::get n "origin"

fn main %fn void i32 \void:
    let mut x 1
    let s initial_source &x
    let it adapt s
    set x 9
    read it
```

## 最後の参照後には借用元に代入できる

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Source:
    value %&i32
    tag %i32

struct Next:
    label %i32
    origin %&i32

fn initial_source %fn &i32 Source \x:
    Source x 0

fn adapt %fn Source Next \s:
    Next 1 field::get s "value"

fn read %fn Next i32 \n:
    *field::get n "origin"

fn main %fn void i32 \void:
    let mut x 1
    let s initial_source &x
    let it adapt s
    let result read it
    set x 9
    result
```

## 関数値を介しても戻り値に含まれる参照を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Source:
    value %&i32
    tag %i32

struct Next:
    label %i32
    origin %&i32

fn initial_source %fn &i32 Source \x:
    Source x 0

fn adapt %fn Source Next \s:
    Next 1 field::get s "value"

fn read %fn Next i32 \n:
    *field::get n "origin"

fn main %fn void i32 \void:
    let mut x 1
    let s initial_source &x
    let f @adapt
    let it f s
    set x 9
    read it
```

## if が返す二つの参照のうち後者も追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4

fn choose %fn bool fn &i32 fn &i32 &i32 \flag\a\b:
    if:
        flag
        then a
        else b

fn main %fn void i32 \void:
    let mut a 1
    let mut b 2
    let p choose false &a &b
    set b 9
    *p
```

## match の各分岐から返された参照を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4

enum Which:
    A
    B

fn choose %fn Which fn &i32 fn &i32 &i32 \flag\a\b:
    match flag:
        Which::A:
            a
        Which::B:
            b

fn main %fn void i32 \void:
    let mut a 1
    let mut b 2
    let p choose Which::B &a &b
    set b 9
    *p
```

## 関数値を通じた呼び出しでも両分岐の参照を追跡する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4

fn choose %fn bool fn &i32 fn &i32 &i32 \flag\a\b:
    if:
        flag
        then a
        else b

fn main %fn void i32 \void:
    let mut a 1
    let mut b 2
    let f @choose
    let p f false &a &b
    set b 9
    *p
```

## 分岐の結果を読み取った後には代入できる

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#indent 4

fn choose %fn bool fn &i32 fn &i32 &i32 \flag\a\b:
    if:
        flag
        then a
        else b

fn main %fn void i32 \void:
    let mut a 1
    let mut b 2
    let p choose false &a &b
    let v *p
    set b 9
    v
```
