# ホストとのメッセージ通信における端点の型と所有権

## 送信側からの読み出し

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target std
#no_prelude
#import "std/task/port" as *

fn receive %impure fn Sender Read Receiver i32 \output:
    read output

fn main %fn void i32 \void: 0
```

## 受信側への書き込み

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target std
#no_prelude
#import "std/task/port" as *

fn send %impure fn Receiver Write Sender i32 \input:
    write input 17

fn main %fn void i32 \void: 0
```

## 閉じた受信側の再使用

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target std
#no_prelude
#import "core/option" as { Option }
#import "std/task/port" as *

fn main %impure fn void i32 \void:
    match %Option Receiver open:
        Option::None: 1
        Option::Some input:
            close input
            close input
            0
```

## 閉じた送信側の再使用

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target std
#no_prelude
#import "core/option" as { Option }
#import "std/task/port" as *

fn main %impure fn void i32 \void:
    match %Option Sender open:
        Option::None: 1
        Option::Some output:
            close output
            close output
            0
```

## 読み出し結果に戻った受信側の放置

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target std
#no_prelude
#import "core/option" as { Option }
#import "std/task/port" as *

fn main %impure fn void i32 \void:
    match %Option Receiver open:
        Option::None: 1
        Option::Some input:
            let _ read input
            0
```

## 書き込み結果に戻った送信側の放置

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target std
#no_prelude
#import "core/option" as { Option }
#import "std/task/port" as *

fn main %impure fn void i32 \void:
    match %Option Sender open:
        Option::None: 1
        Option::Some output:
            let _ write output -2147483648
            0
```

## 純粋関数による端点の取得

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target std
#no_prelude
#import "core/option" as { Option }
#import "std/task/port" as *

fn acquire %fn void Option Receiver \void:
    open

fn main %fn void i32 \void: 0
```
