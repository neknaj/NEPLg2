# 遅延して呼び出す関数の effect

`Pending` は入力と純粋な関数を保持する。外側の `main` は `impure` である。関数本体を同じに保ち、宣言した effect だけを変えて受理条件を比較する。

## 純粋な関数と入力を保持し、消費時に関数を呼ぶ

neplg2:test
ret: 6
```neplg2
#entry main
#indent 4
#target core
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    value %.T
    transform %fn .T .U

fn delay <.T,.U> %fn .T fn fn .T .U Pending .T .U \x\f:
    Pending x f

fn drive <.T,.U> %fn Pending .T .U .U \task:
    let f field::get task "transform"
    let x field::get task "value"
    f x

fn double %fn i32 i32 \x:
    mul 2 x

fn main %impure fn void i32 \void:
    let task delay 3 @double
    drive task
```

## 共有借用から取り出した関数を入力に適用する

neplg2:test
ret: 6
```neplg2
#entry main
#indent 4
#target core
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    value %.T
    transform %fn .T .U

fn delay <.T,.U> %fn .T fn fn .T .U Pending .T .U \x\f:
    Pending x f

fn drive <.T,.U> %fn Pending .T .U .U \task:
    let f *field::get_ref &task "transform"
    let x field::get task "value"
    f x

fn double %fn i32 i32 \x:
    mul 2 x

fn main %impure fn void i32 \void:
    let task delay 3 @double
    drive task
```

## 変数に束縛した純粋な関数を保持する

neplg2:test
ret: 6
```neplg2
#entry main
#indent 4
#target core
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    value %.T
    transform %fn .T .U

fn delay <.T,.U> %fn .T fn fn .T .U Pending .T .U \x\f:
    Pending x f

fn drive <.T,.U> %fn Pending .T .U .U \task:
    let f field::get task "transform"
    let x field::get task "value"
    f x

fn double %fn i32 i32 \x:
    mul 2 x

fn main %impure fn void i32 \void:
    let op @double
    let task delay 3 op
    drive task
```

## 未使用でも impure な関数を受け付けない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target core
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    value %.T
    transform %fn .T .U

fn delay <.T,.U> %fn .T fn fn .T .U Pending .T .U \x\f:
    Pending x f

fn double %impure fn i32 i32 \x:
    mul 2 x

fn main %impure fn void i32 \void:
    let task delay 3 @double
    0
```

## 変数に束縛した関数の effect を保存する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target core
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    value %.T
    transform %fn .T .U

fn delay <.T,.U> %fn .T fn fn .T .U Pending .T .U \x\f:
    Pending x f

fn double %impure fn i32 i32 \x:
    mul 2 x

fn main %impure fn void i32 \void:
    let op @double
    let task delay 3 op
    0
```

## 構造体を直接生成する場合も関数の effect を検査する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target core
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    value %.T
    transform %fn .T .U

fn delay <.T,.U> %fn .T fn fn .T .U Pending .T .U \x\f:
    Pending x f

fn double %impure fn i32 i32 \x:
    mul 2 x

fn main %impure fn void i32 \void:
    let task Pending 3 @double
    0
```
