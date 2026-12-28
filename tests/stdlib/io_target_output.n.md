# 出力先を第 1 引数に指定する

## 送信専用の UART に文字列と整数を順に渡す

受信と終了の操作を持たない擬似デバイスを用いる。出力を 1 バイトずつ照合し、次の呼び出しには返された送信位置を渡す。出力の分割位置に依存しない。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/traits" as *
#import "alloc/diag/error/types" as *
#import "core/math" as *
#import "core/result" as *
#import "core/str" as *

struct SerialTx:
    position %i32

fn expected %fn void str \void:
    "温度=-2147483648\n0"

impl TextWriter for SerialTx:
    fn write %impure fn SerialTx impure fn str Result SerialTx StdErrorKind \tx\text:
        let mut pos tx.position
        let mut i 0
        let mut valid true
        while lt i len text:
            do:
                let actual byte_at_or text i -1
                set valid and valid eq actual byte_at_or expected pos -2
                set pos add pos 1
                set i add i 1
        if valid Result::Ok SerialTx pos Result::Err StdErrorKind::InvalidOperation

fn main %impure fn void i32 \void:
    match write SerialTx 0 "温度=":
        Result::Err _: 1
        Result::Ok first:
            match first |> writeln -2147483648:
                Result::Err _: 2
                Result::Ok second:
                    match write second 0:
                        Result::Err _: 3
                        Result::Ok done: if eq done.position len expected 42 4
```

## 数字の出力に失敗した場合は後続の数字と LF を送らない

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/traits" as *
#import "alloc/diag/error/types" as *
#import "core/result" as *
#import "core/str" as *

struct SerialTx:
    marker %unit

impl TextWriter for SerialTx:
    fn write %impure fn SerialTx impure fn str Result SerialTx StdErrorKind \tx\text:
        if:
            eq text "2"
            then: Result::Err StdErrorKind::IoError
            else:
                if eq text "1" Result::Ok tx Result::Err StdErrorKind::InvalidOperation

fn main %impure fn void i32 \void:
    match writeln SerialTx unit 123:
        Result::Ok _: 1
        Result::Err e:
            match e:
                StdErrorKind::IoError: 42
                _: 2
```

## 本文の出力に成功しても LF の失敗を報告する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/traits" as *
#import "alloc/diag/error/types" as *
#import "core/result" as *
#import "core/str" as *

struct SerialTx:
    marker %unit

impl TextWriter for SerialTx:
    fn write %impure fn SerialTx impure fn str Result SerialTx StdErrorKind \tx\text:
        if eq text "\n" Result::Err StdErrorKind::IoError Result::Ok tx

fn main %impure fn void i32 \void:
    match writeln SerialTx unit 0:
        Result::Ok _: 1
        Result::Err e:
            match e:
                StdErrorKind::IoError: 42
                _: 2
```

## 受信専用の対象には整数を書き込めない

neplg2:test[compile_fail]
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/traits" as *
#import "alloc/diag/error/types" as *
#import "core/result" as *

struct SerialRx:
    marker %unit

impl TextReader for SerialRx:
    fn read %impure fn SerialRx Result str StdErrorKind \_:
        Result::Ok "received"

fn main %impure fn void i32 \void:
    match write SerialRx unit 65:
        Result::Ok _: 1
        Result::Err _: 2
```

## 送信後に元の送信先を再利用できない

neplg2:test[compile_fail]
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/traits" as *
#import "alloc/diag/error/types" as *
#import "core/result" as *

struct SerialTx:
    position %i32

impl TextWriter for SerialTx:
    fn write %impure fn SerialTx impure fn str Result SerialTx StdErrorKind \tx\_:
        Result::Ok tx

fn main %impure fn void i32 \void:
    let tx SerialTx 0
    let _ write tx 9
    match writeln tx "again":
        Result::Ok _: 1
        Result::Err _: 2
```
