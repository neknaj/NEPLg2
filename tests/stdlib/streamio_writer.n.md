# StreamWriter の所有権と出力バッファ

## 消費した出力先を二度閉じることはできない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/streamio/writer/state" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    close w
    close w
    0
```

## 負の要求では未出力の文字列と出力先を回収できる

neplg2:test
ret: 0
stdout: "保持"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/streamio/writer/state" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending write w "保持"
    match reserve_result pending -1:
        Result::Ok bad:
            close bad
            1
        Result::Err e:
            match stream_writer_error_kind &e:
                StreamWriterErrorKind::InvalidInput:
                    close stream_writer_error_recover_or_empty e
                    0
                _:
                    stream_writer_error_free e
                    2
```

## 必要な容量が i32 の範囲を超える場合は出力前に失敗する

neplg2:test
ret: 0
stdout: "保持"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/streamio/writer/state" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending write w "保持"
    match reserve_result pending 2147483647:
        Result::Ok bad:
            close bad
            1
        Result::Err e:
            match stream_writer_error_kind &e:
                StreamWriterErrorKind::InvalidInput:
                    close stream_writer_error_recover_or_empty e
                    0
                _:
                    stream_writer_error_free e
                    2
```

## 一度にバッファ容量を超える空きを要求できない

neplg2:test
ret: 0
stdout: "保持"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/streamio/writer/state" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending write w "保持"
    match reserve_result pending 4097:
        Result::Ok bad:
            close bad
            1
        Result::Err e:
            match stream_writer_error_kind &e:
                StreamWriterErrorKind::InvalidInput:
                    close stream_writer_error_recover_or_empty e
                    0
                _:
                    stream_writer_error_free e
                    2
```

## 空きが不足した場合は未出力の文字列を先に出力する

neplg2:test
ret: 0
stdout: "保持AB"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/streamio/writer/state" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending write w "保持"
    let ready unwrap_ok reserve_result pending 4096
    let other unwrap_ok open WriteStream::Stdio
    close write other "A"
    close write ready "B"
    0
```

## 空きが要求と一致する場合は出力を保留する

neplg2:test
ret: 0
stdout: "A保持B"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/streamio/writer/state" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending write w "保持"
    let ready unwrap_ok reserve_result pending 4090
    let other unwrap_ok open WriteStream::Stdio
    close write other "A"
    close write ready "B"
    0
```
