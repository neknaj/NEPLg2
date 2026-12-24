# 反復をまたぐ借用

ループ本体の末尾からは、条件式と次の反復に制御が移る。次の反復で代入前の参照を使うかどうかによって、借用を終了できる位置が決まる。

## 次の反復でも参照を読むため、本体末尾で借用元に代入できない

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let p &data
    let mut i 0
    let mut acc 0
    while lt i 2:
        do:
            set acc add acc *p
            set data 3
            set i add i 1
    acc
```

## 条件の評価で本体が使う参照を解放しない

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let p &data
    let mut i 0
    let mut acc 0
    while lt i 2:
        do:
            set data 3
            set acc add acc *p
            set i add i 1
    acc
```

## 次の条件判定まで借用が続く

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let p &data
    let mut i 0
    let mut acc 0
    while lt i *p:
        do:
            set acc add acc 1
            set data 3
            set i add i 1
    acc
```

## 反復終了後は借用元に代入できる

neplg2:test
ret: 4
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let p &data
    let mut i 0
    let mut acc 0
    while lt i 2:
        do:
            set acc add acc *p
            set i add i 1
    set data 3
    acc
```

## 前の反復で代入した参照を次の反復で読む

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let mut x 3
    let mut p &x
    let mut i 0
    let mut acc 0
    while lt i 2:
        do:
            set data 3
            set acc add acc *p
            set p &data
            set i add i 1
    acc
```

## 参照が二つの変数を経て三回目の反復に到達する

neplg2:test[compile_fail]
diag_code: resource.borrow.assign_during_shared
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let mut x 3
    let mut p &x
    let mut q &x
    let mut i 0
    let mut acc 0
    while lt i 3:
        do:
            set data 3
            set acc add acc *p
            set p q
            set q &data
            set i add i 1
    acc
```

## 三回の反復で 3、3、2 を読む

neplg2:test
ret: 8
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let mut x 3
    let mut p &x
    let mut q &x
    let mut i 0
    let mut acc 0
    while lt i 3:
        do:
            set acc add acc *p
            set p q
            set q &data
            set i add i 1
    set data 3
    acc
```

## 現在の参照を読み終えてから代入し、次の参照を作る

neplg2:test
ret: 6
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let mut x 3
    let mut p &x
    let mut i 0
    let mut acc 0
    while lt i 2:
        do:
            set acc add acc *p
            set data 3
            set p &data
            set i add i 1
    acc
```

## 各反復の冒頭で参照を置き換える

neplg2:test
ret: 8
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let mut p &data
    let other 4
    let mut i 0
    let mut acc 0
    while lt i 2:
        do:
            set p &other
            set acc add acc *p
            set data 3
            set i add i 1
    acc
```

## 本体内の借用は最後の使用後に終了する

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
fn main %fn void i32 \void:
    let mut data 2
    let mut i 0
    let mut acc 0
    while lt i 2:
        do:
            let p &data
            set acc add acc *p
            set data 3
            set i add i 1
    acc
```
