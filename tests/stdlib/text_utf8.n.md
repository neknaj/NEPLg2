# text UTF-8 validation

## bytebuf_to_utf8_str_accepts_multibyte_text

このケースは、UTF-8 checked conversion が日本語を含む有効な byte 列を `str` として受け入れることを確認します。
source text の通常入力が invalid byte 対策によって退行しないことが目的です。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/text" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    match from_utf8 unwrap_ok from_str "こんにちは":
        Result::Ok text:
            set checks checks_push checks check_eq "こんにちは" text
        Result::Err _e:
            set checks checks_push checks Result::Err "valid UTF-8 was rejected";
    let shown checks_print_report checks;
    checks_exit_code shown
```

## text_utf8_decode_next_reads_char_offsets

`text_utf8_decode_next` が raw bytes から char と次 byte offset を返し、byte length と char count を混同しないことを確認します。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/text" as *
#import "std/text/decode" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/cast/char" as *
#import "core/char" as *
#import "core/field" as *
#import "core/option" as *
#import "core/result" as *

fn expect_decoded %impure fn str impure fn Result CharUtf8Step StdErrorKind impure fn i32 impure fn i32 Result unit str \label\got\expected_code\expected_next:
    match got:
        Result::Err _e:
            Result::Err label
        Result::Ok item:
            let c %char get item "value"
            let next %i32 get item "next"
            match check_eq expected_code cast c:
                Result::Err e:
                    Result::Err e
                Result::Ok _:
                    check_eq expected_next next

fn main %impure fn void i32 \void:
    let bytes %ByteBuf unwrap_ok from_str "Aあ"
    let checks:
        match ptr &bytes:
            Option::Some data:
                let byte_len %i32 len &bytes
                checks_new
                |> checks_push expect_decoded "decode A" text_utf8_decode_next data byte_len 0 'A' 1
                |> checks_push expect_decoded "decode hira" text_utf8_decode_next data byte_len 1 0x3042 4
                |> checks_push assert is_err text_utf8_decode_next data byte_len 4
            Option::None:
                checks_push checks_new Result::Err "missing byte buffer"
    free bytes
    let shown checks_print_report checks
    checks_exit_code shown
```

## text_utf8_encode_char_returns_bytebuf

`text_utf8_encode_char` が `char` を UTF-8 `ByteBuf` として返し、既存 checked conversion と接続できることを確認します。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/text" as *
#import "std/text/decode" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new
    match text_utf8_encode_char 'あ':
        Result::Err _e:
            set checks checks_push checks Result::Err "encode failed"
        Result::Ok bytes:
            match from_utf8 bytes:
                Result::Err _e:
                    set checks checks_push checks Result::Err "encoded bytes rejected"
                Result::Ok text:
                    set checks checks_push checks check_eq "あ" text
    let shown checks_print_report checks
    checks_exit_code shown
```

## bytebuf_to_utf8_str_rejects_invalid_leading_byte

このケースは、continuation byte 単体を `str` に変換しないことを確認します。
source loader が byte offset / span の前提を壊す入力を境界で拒否するための回帰テストです。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/text" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    match io_bytebuf_alloc_region 1:
        Result::Err _e:
            set checks checks_push checks Result::Err "alloc failed"
        Result::Ok region:
            let data %MemPtr u8 region_ptr &region
            match store data 128:
                Result::Err e:
                    match dealloc_region region:
                        Result::Ok _:
                            unit
                        Result::Err _e:
                            unit;
                    set checks checks_push checks Result::Err e
                Result::Ok _:
                    match from_utf8 io_bytebuf_finish_region region 1:
                        Result::Ok text:
                            set checks checks_push checks Result::Err text
                        Result::Err e:
                            set checks checks_push checks check_eq "InvalidUtf8" std_error_kind_str e;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## from_utf8_rejects_invalid_utf8

このケースは、`alloc/io` の `ByteBuf -> str` 境界そのものが invalid UTF-8 を拒否することを確認します。
raw bytes が必要な場合は `ByteBuf` のまま扱い、`str` に変換する経路では UTF-8 保証を破らないための回帰テストです。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/test" as *
#import "alloc/io" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    match io_bytebuf_alloc_region 1:
        Result::Err _e:
            set checks checks_push checks Result::Err "alloc failed"
        Result::Ok region:
            let data %MemPtr u8 region_ptr &region
            match store data 128:
                Result::Err e:
                    match dealloc_region region:
                        Result::Ok _:
                            unit
                        Result::Err _e:
                            unit;
                    set checks checks_push checks Result::Err e
                Result::Ok _:
                    match from_utf8 io_bytebuf_finish_region region 1:
                        Result::Ok text:
                            set checks checks_push checks Result::Err text
                        Result::Err e:
                            set checks checks_push checks check_eq "InvalidUtf8" std_error_kind_str e;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## bytebuf_to_utf8_str_rejects_overlong_sequence

このケースは、overlong encoding を continuation byte の個数だけで受け入れないことを確認します。
UTF-8 scalar value の制約まで含めて検証するための回帰テストです。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/text" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    match io_bytebuf_alloc_region 3:
        Result::Err _e:
            set checks checks_push checks Result::Err "alloc failed"
        Result::Ok region:
            let data %MemPtr u8 region_ptr &region
            let mut ok %Result unit str Result::Ok unit
            match store data 224:
                Result::Err e:
                    set ok Result::Err e
                Result::Ok _:
                    match %Result MemPtr u8 str region_ptr_at &region 1:
                        Result::Err e:
                            set ok Result::Err e
                        Result::Ok p1:
                            match store p1 128:
                                Result::Err e:
                                    set ok Result::Err e
                                Result::Ok _:
                                    match %Result MemPtr u8 str region_ptr_at &region 2:
                                        Result::Err e:
                                            set ok Result::Err e
                                        Result::Ok p2:
                                            match store p2 128:
                                                Result::Err e:
                                                    set ok Result::Err e
                                                Result::Ok _:
                                                    unit
            match ok:
                Result::Err e:
                    match dealloc_region region:
                        Result::Ok _:
                            unit
                        Result::Err _e:
                            unit;
                    set checks checks_push checks Result::Err e
                Result::Ok _:
                    match from_utf8 io_bytebuf_finish_region region 3:
                        Result::Ok text:
                            set checks checks_push checks Result::Err text
                        Result::Err e:
                            set checks checks_push checks check_eq "InvalidUtf8" std_error_kind_str e;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## ソースファイルの UTF-8 検証に失敗した場合の操作名

`fs_read_checked` は不正な UTF-8 を拒否し、変換の操作名 `BytesToUtf8String` を保持する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok]
    ##: [0] ok
    ##: [1] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    let path %str "tmp/fs_invalid_utf8_checked_case.bin"
    match io_bytebuf_alloc_region 1:
        Result::Err _e:
            set checks checks_push checks Result::Err "alloc failed"
        Result::Ok region:
            let data %MemPtr u8 region_ptr &region
            match store data 128:
                Result::Err e:
                    match dealloc_region region:
                        Result::Ok _:
                            unit
                        Result::Err _e:
                            unit;
                    set checks checks_push checks Result::Err e
                Result::Ok _:
                    match fs_write path io_bytebuf_finish_region region 1:
                        Result::Err _e:
                            set checks checks_push checks Result::Err "write failed"
                        Result::Ok _:
                            match fs_read_checked path:
                                Result::Ok text:
                                    set checks checks_push checks Result::Err text
                                Result::Err e:
                                    set checks checks_push checks check_eq "InvalidUtf8" fs_error_kind_name fs_error_kind &e;
                                    set checks checks_push checks check_eq "BytesToUtf8String" fs_operation_name fs_error_operation &e;
    let shown checks_print_report checks;
    checks_exit_code shown
```

## 同じファイルを文字列とバイト列として読み込む

`fs_read` が `str` を返す場合は `InvalidUtf8` と `BytesToString` を記録し、`fs_read_errno` はエラー番号を返す。
`ByteBuf` を返す場合は、不正な UTF-8 を構成する 1 バイトをそのまま取得できる。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/fs" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    let path %str "tmp/fs_invalid_utf8_default_case.bin"
    match io_bytebuf_alloc_region 1:
        Result::Err _e:
            set checks checks_push checks Result::Err "alloc failed"
        Result::Ok region:
            let data %MemPtr u8 region_ptr &region
            match store data 128:
                Result::Err e:
                    match dealloc_region region:
                        Result::Ok _:
                            unit
                        Result::Err _e:
                            unit;
                    set checks checks_push checks Result::Err e
                Result::Ok _:
                    match fs_write path io_bytebuf_finish_region region 1:
                        Result::Err _e:
                            set checks checks_push checks Result::Err "write failed"
                        Result::Ok _:
                            match %Result str FsError fs_read path:
                                Result::Ok text:
                                    set checks checks_push checks Result::Err text
                                Result::Err e:
                                    set checks checks_push checks check_eq "InvalidUtf8" fs_error_kind_name fs_error_kind &e;
                                    set checks checks_push checks check_eq "BytesToString" fs_operation_name fs_error_operation &e;
    match %Result str i32 fs_read_errno path:
        Result::Ok _:
            set checks checks_push checks Result::Err "invalid UTF-8 accepted"
        Result::Err errno:
            set checks checks_push checks check_eq fs_errno_ilseq errno;
    match %Result ByteBuf FsError fs_read path:
        Result::Err _:
            set checks checks_push checks Result::Err "binary read failed"
        Result::Ok bytes:
            match byte_at &bytes 0:
                Option::Some byte:
                    set checks checks_push checks check_eq 128 byte
                Option::None:
                    set checks checks_push checks Result::Err "missing byte"
            free bytes
    let shown checks_print_report checks;
    checks_exit_code shown
```

## io_read_bytes_target_rejects_invalid_utf8_text

このケースは、`std/io` の `ReadStream::Bytes` を text として読むときにも checked conversion が使われることを確認します。
target facade 経由で unchecked `str` が作られる経路を残さないための回帰テストです。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/io" as *
#import "std/iotarget" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;
    match io_bytebuf_alloc_region 1:
        Result::Err _e:
            set checks checks_push checks Result::Err "alloc failed"
        Result::Ok region:
            let data %MemPtr u8 region_ptr &region
            match store data 128:
                Result::Err e:
                    match dealloc_region region:
                        Result::Ok _:
                            unit
                        Result::Err _e:
                            unit;
                    set checks checks_push checks Result::Err e
                Result::Ok _:
                    let target %ReadStream ReadStream::Bytes io_bytebuf_finish_region region 1
                    let text_result %Result str StdErrorKind read target;
                    match text_result:
                        Result::Ok text:
                            set checks checks_push checks Result::Err text
                        Result::Err e:
                            set checks checks_push checks check_eq "InvalidUtf8" std_error_kind_str e;
    let shown checks_print_report checks;
    checks_exit_code shown
```
