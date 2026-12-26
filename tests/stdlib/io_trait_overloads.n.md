# 入出力のオーバーロード

入力側の型制約と読み出す値の型をともに検査する。出力側では本文を先に書き込み、成功した場合だけ同じ出力先に LF を追加する。

## 文字列だけを読める場合は結果型を省略できる

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *
#import "alloc/diag/error" as *
struct Source:
    position %i32

impl TextReader for Source:
    fn read %impure fn Source Result str StdErrorKind \_:
        Result::Ok "A"

fn main %impure fn void i32 \void:
    match read (Source 1):
        Result::Ok _:
            23
        Result::Err _:
            1
```

## 両方の読み取りが可能な場合は結果型を指定する

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *
#import "alloc/diag/error" as *
struct Source:
    position %i32

impl TextReader for Source:
    fn read %impure fn Source Result str StdErrorKind \_:
        Result::Ok "A"

impl ByteReader for Source:
    fn read %impure fn Source Result ByteBuf StdErrorKind \_:
        io_bytebuf_from_str_result "BC"

fn main %impure fn void i32 \void:
    match %Result str StdErrorKind read (Source 1):
        Result::Ok _:
            23
        Result::Err _:
            1
```

## バイト列を指定して所有者を受け取る

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *
#import "alloc/diag/error" as *
struct Source:
    position %i32

impl TextReader for Source:
    fn read %impure fn Source Result str StdErrorKind \_:
        Result::Ok "A"

impl ByteReader for Source:
    fn read %impure fn Source Result ByteBuf StdErrorKind \_:
        io_bytebuf_from_str_result "BC"

fn main %impure fn void i32 \void:
    match %Result ByteBuf StdErrorKind read (Source 0):
        Result::Ok bytes:
            let n io_bytebuf_len &bytes
            io_bytebuf_free bytes
            n
        Result::Err _:
            1
```

## 読み取る型を判定できない場合は曖昧性を診断する

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *
#import "alloc/diag/error" as *
struct Source:
    position %i32

impl TextReader for Source:
    fn read %impure fn Source Result str StdErrorKind \_:
        Result::Ok "A"

impl ByteReader for Source:
    fn read %impure fn Source Result ByteBuf StdErrorKind \_:
        io_bytebuf_from_str_result "BC"

fn main %impure fn void i32 \void:
    match read (Source 1):
        Result::Ok _:
            23
        Result::Err _:
            1
```

## 出力先を先に指定する

neplg2:test
ret: 12
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *
#import "alloc/diag/error" as *
#import "core/math" as *
#import "core/str" as *

struct Sink:
    state %i32

impl TextWriter for Sink:
    fn write %impure fn Sink impure fn str Result Sink StdErrorKind \sink\text:
        if:
            eq text "fail"
            then:
                Result::Err StdErrorKind::IoError
            else:
                let digit if eq text "\n" 2 1
                Result::Ok Sink add (mul sink.state 10) digit

fn main %impure fn void i32 \void:
    match writeln (Sink 0) "line":
        Result::Ok done:
            done.state
        Result::Err _:
            0
```

## パイプで出力先を渡す

neplg2:test
ret: 12
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *
#import "alloc/diag/error" as *
#import "core/math" as *
#import "core/str" as *

struct Sink:
    state %i32

impl TextWriter for Sink:
    fn write %impure fn Sink impure fn str Result Sink StdErrorKind \sink\text:
        if:
            eq text "fail"
            then:
                Result::Err StdErrorKind::IoError
            else:
                let digit if eq text "\n" 2 1
                Result::Ok Sink add (mul sink.state 10) digit

fn main %impure fn void i32 \void:
    match (Sink 0) |> writeln "line":
        Result::Ok done:
            done.state
        Result::Err _:
            0
```

## 本文の書き込みに失敗した場合は元のエラーを返す

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *
#import "alloc/diag/error" as *
#import "core/math" as *
#import "core/str" as *

struct Sink:
    state %i32

impl TextWriter for Sink:
    fn write %impure fn Sink impure fn str Result Sink StdErrorKind \sink\text:
        if:
            eq text "fail"
            then:
                Result::Err StdErrorKind::IoError
            else:
                let digit if eq text "\n" 2 1
                Result::Ok Sink add (mul sink.state 10) digit

fn main %impure fn void i32 \void:
    match (Sink 0) |> writeln "fail":
        Result::Ok _:
            0
        Result::Err e:
            match e:
                StdErrorKind::IoError:
                    42
                _:
                    1
```

## 出力先と本文がともに str の場合も第 1 引数が出力先となる

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *
#import "alloc/diag/error" as *
#import "core/str" as *

impl TextWriter for str:
    fn write %impure fn str impure fn str Result str StdErrorKind \sink\_:
        Result::Ok sink

fn main %impure fn void i32 \void:
    match writeln "first" "second":
        Result::Ok target:
            if eq target "first" 42 0
        Result::Err _:
            1
```
