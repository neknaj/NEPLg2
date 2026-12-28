# 相互再帰する関数の所有権の要約

`check_sequence` と `evaluate_target` は成功時に `ByteBuf` を返し、失敗時に受け取った領域を解放する。
反復回数が 0 の場合は受け取った値を返し、正の場合は各反復で直前の値を解放して再帰呼び出しの結果を保持する。
この例では `"xyz"` を `"x"` に一度置換し、結果を解放してバイト数を返す。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/math" as *

fn check_sequence %fn ByteBuf fn i32 Result ByteBuf i32 \data\count:
    if lt count 0:
        then:
            free data
            Result::Err 1
        else:
            let mut current data
            let mut n count
            while gt n 0:
                do:
                    set n sub n 1
                    free current
                    set current match evaluate_target unwrap_ok from_str "x" n:
                        Result::Ok next: next
                        Result::Err _:
                            #intrinsic "unreachable"
            Result::Ok current

fn take %fn ByteBuf ByteBuf \data: data

fn evaluate_target %fn ByteBuf fn i32 Result ByteBuf i32 \data\count:
    let outcome %Result ByteBuf i32 if lt count 0:
        then:
            free data
            Result::Err 1
        else: check_sequence take data count
    match outcome:
        Result::Ok value: Result::Ok value
        Result::Err e: Result::Err e

fn main %fn void i32 \void:
    let result unwrap_ok evaluate_target unwrap_ok from_str "xyz" 1
    let size len &result
    free result
    size
```
