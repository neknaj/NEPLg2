# StreamWriter の所有権と出力バッファ

## 消費した出力先を二度閉じることはできない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    unwrap_ok close w
    unwrap_ok close w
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
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending unwrap_ok write w "保持"
    match reserve pending -1:
        Result::Ok bad:
            discard bad
            1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::InvalidInput:
                    match recover e:
                        Option::Some retry:
                            unwrap_ok close retry
                            0
                        Option::None: 3
                _:
                    discard e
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
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending unwrap_ok write w "保持"
    match reserve pending 2147483647:
        Result::Ok bad:
            discard bad
            1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::InvalidInput:
                    match recover e:
                        Option::Some retry:
                            unwrap_ok close retry
                            0
                        Option::None: 3
                _:
                    discard e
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
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending unwrap_ok write w "保持"
    match reserve pending 4097:
        Result::Ok bad:
            discard bad
            1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::InvalidInput:
                    match recover e:
                        Option::Some retry:
                            unwrap_ok close retry
                            0
                        Option::None: 3
                _:
                    discard e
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
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending unwrap_ok write w "保持"
    let ready unwrap_ok reserve pending 4096
    let other unwrap_ok open WriteStream::Stdio
    unwrap_ok close write other "A"
    unwrap_ok close write ready "B"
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
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending unwrap_ok write w "保持"
    let ready unwrap_ok reserve pending 4090
    let other unwrap_ok open WriteStream::Stdio
    unwrap_ok close write other "A"
    unwrap_ok close write ready "B"
    0
```

## 未出力のデータを保持する出力先を放置できない

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let pending unwrap_ok write w "text"
    0
```

## 追記の結果をワイルドカードに束縛しても解放されない

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let _ write w "text"
    0
```

## 閉じた結果を未処理のまま返ることはできない

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let r close w
    0
```

## 書き込み失敗時にはエラーの処理が必要である

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    match close w:
        Result::Ok _: 0
        Result::Err e: 0
```

## 書き込み失敗時にエラーを明示的に破棄できる

neplg2:test
ret: 0
stdout: ""
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    match close w:
        Result::Ok _: 0
        Result::Err e:
            discard e
            0
```

## 送信を中止して出力先を明示的に破棄できる

neplg2:test
ret: 0
stdout: ""
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    discard unwrap_ok write w "保留"
    0
```

## 初期化結果はワイルドカードに束縛しても処理が必要である

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let _ open WriteStream::Stdio
    discard w
    0
```

## 分岐の片側だけで出力先を破棄することはできない

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    if true:
        then discard w
        else unit
    0
```

## 整数の追記にも結果の処理が必要である

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    let r write w 1
    0
```

## 初期化失敗時のエラーも放置できない

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w %StreamWriter unwrap_ok open WriteStream::Stdio
    match open WriteStream::Fs:
        Result::Ok p:
            discard p
            discard w
            1
        Result::Err bad:
            discard w
            0
```

## 閉じた結果を式文として捨てることはできない

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w unwrap_ok open WriteStream::Stdio
    close w
    0
```

## エラーのペイロードをワイルドカードで破棄できない

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match close open WriteStream::Stdio:
        Result::Ok _: 0
        Result::Err _: 1
```

## エラーから回収した出力先にも処理が必要である

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match close open WriteStream::Stdio:
        Result::Ok _: 0
        Result::Err e:
            let unused recover e
            1
```

## 送信失敗から直接取り出した未送信分も放置できない

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match close open WriteStream::Stdio:
        Result::Ok _: 0
        Result::Err e:
            match e:
                StreamWriterError::WriteFailed pending: 1
                StreamWriterError::InvalidInput invalid:
                    discard invalid
                    2
                StreamWriterError::AppendFailed incomplete:
                    discard incomplete
                    3
                StreamWriterError::UnsupportedTarget: 4
                StreamWriterError::BufferAllocFailed: 5
```

## 出力先を第 2 引数に取る書き込みは受け付けない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let w unwrap_ok open WriteStream::Stdio
    unwrap_ok close write "逆順" w
    0
```

## 未対応の出力先を開いて失敗した場合は回収するバッファがない

neplg2:test
ret: 0
stdout: ""
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let failed:
        open WriteStream::Fs
        |> write "未送信"
        |> writeln 3
        |> flush
        |> close
    match failed:
        Result::Ok _: 1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::UnsupportedTarget:
                    match recover e:
                        Option::None: 0
                        Option::Some unexpected:
                            discard unexpected
                            2
                _:
                    discard e
                    3
```

## 負の小数桁数を指定しても直前までの未出力分を保持する

neplg2:test
ret: 0
stdout: "保持"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *
#import "core/cast" as *
#import "core/math" as *
#import "std/streamio/writer/append/float" as digits

fn main %impure fn void i32 \void:
    let pending unwrap_ok write (open WriteStream::Stdio) "保持"
    let value %f64 %f64 cast 1
    match digits::fixed pending value -1:
        Result::Ok bad:
            discard bad
            1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::InvalidInput:
                    match recover e:
                        Option::Some retry:
                            unwrap_ok close retry
                            0
                        Option::None: 3
                _:
                    discard e
                    2
```

## 非数を指定しても直前までの未出力分を保持する

neplg2:test
ret: 0
stdout: "保持"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *
#import "core/cast" as *
#import "core/math" as *
#import "std/streamio/writer/append/float" as digits

fn main %impure fn void i32 \void:
    let pending unwrap_ok write (open WriteStream::Stdio) "保持"
    let value %f64 div (%f64 cast 0) (%f64 cast 0)
    match digits::fixed pending value 3:
        Result::Ok bad:
            discard bad
            1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::InvalidInput:
                    match recover e:
                        Option::Some retry:
                            unwrap_ok close retry
                            0
                        Option::None: 3
                _:
                    discard e
                    2
```

## 正の無限大を指定しても直前までの未出力分を保持する

neplg2:test
ret: 0
stdout: "保持"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *
#import "core/cast" as *
#import "core/math" as *
#import "std/streamio/writer/append/float" as digits

fn main %impure fn void i32 \void:
    let pending unwrap_ok write (open WriteStream::Stdio) "保持"
    let value %f64 div (%f64 cast 1) (%f64 cast 0)
    match digits::fixed pending value 3:
        Result::Ok bad:
            discard bad
            1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::InvalidInput:
                    match recover e:
                        Option::Some retry:
                            unwrap_ok close retry
                            0
                        Option::None: 3
                _:
                    discard e
                    2
```

## 符号付き 64 ビット整数に収まらない絶対値を指定しても直前までの未出力分を保持する

neplg2:test
ret: 0
stdout: "保持"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *
#import "core/cast" as *
#import "core/math" as *
#import "std/streamio/writer/append/float" as digits

fn main %impure fn void i32 \void:
    let pending unwrap_ok write (open WriteStream::Stdio) "保持"
    let value %f64 %f64 cast (shl (%i64 cast 1) (%i64 cast 63))
    match digits::fixed pending value 3:
        Result::Ok bad:
            discard bad
            1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::InvalidInput:
                    match recover e:
                        Option::Some retry:
                            unwrap_ok close retry
                            0
                        Option::None: 3
                _:
                    discard e
                    2
```

## 整数の両端と浮動小数点数を同じパイプで書き込める

neplg2:test
ret: 0
stdout: "-2147483648\n4294967295\n-9223372036854775808\n18446744073709551615\n4.500000\n4.500000\n"
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *
#import "core/cast" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let minimum %i64 shl (%i64 cast 1) (%i64 cast 63)
    let sent:
        open WriteStream::Stdio
        |> writeln -2147483648
        |> writeln (%u32 cast -1)
        |> writeln minimum
        |> writeln (%u64 cast (%i64 cast -1))
        |> writeln (%f64 cast 4.5)
        |> writeln 4.5
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
```

## 回収済みのエラーをもう一度破棄できない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    match close open WriteStream::Stdio:
        Result::Ok _: 0
        Result::Err e:
            match recover e:
                Option::None: unit
                Option::Some retry: discard retry
            discard e
            1
```
