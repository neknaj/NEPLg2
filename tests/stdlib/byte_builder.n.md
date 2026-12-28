# ByteBuilder

## 引数の型で追記する内容を選択する

`push` に渡す `i32` は下位 8 ビット、`char` は UTF-8 の 1〜4 バイトを表す。
`str` は全バイトを複製し、`ByteBuf` は複製後に入力を解放する。パイプでも同じ規則を用いる。

neplg2:test
ret: 10
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/test" as { assert }

fn main %fn void i32 \void:
    let prefix unwrap_ok push byte_builder_empty 321
    let encoded prefix |> push %char 'あ' |> unwrap_ok
    let text unwrap_ok push encoded "B"
    let suffix unwrap_ok finish unwrap_ok push byte_builder_empty "C"
    let joined unwrap_ok push text suffix
    let digits unwrap_ok push_decimal joined 42
    let part unwrap_ok push_slice digits "xD" 1 2
    let ready unwrap_ok push_ascii part '!'
    let data unwrap_ok finish ready
    assert eq &data "AあBC42D!"
    let size len &data
    free data
    size
```

## ASCII と範囲指定の失敗後も同じビルダーを使用できる

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/test" as { assert }

fn main %fn void i32 \void:
    let start unwrap_ok push byte_builder_empty %i32 'A'
    let first unwrap_err push_ascii start 'あ'
    let restored byte_builder_error_builder first
    let second unwrap_err push_slice restored "BC" 1 3
    let retry byte_builder_error_builder second
    let done unwrap_ok push retry "BC"
    let data unwrap_ok finish done
    assert eq &data "ABC"
    let size len &data
    free data
    size
```

## byte_builder_push_u8_builds_wasm_header

このケースは、`ByteBuilder` が byte を順に追加し、`finish` で exact-size の `ByteBuf` を返すことを確認します。
WASM emitter が raw memory へ直接書かずに binary header を組み立てるための回帰テストです。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"byte_builder_push_u8_builds_wasm_header\" count=9 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"header length\" expected=\"8\" actual=\"8\" message=\"\"\nassertion index=1 status=ok kind=eq_i32 label=\"header byte 0\" expected=\"0\" actual=\"0\" message=\"\"\nassertion index=2 status=ok kind=eq_i32 label=\"header byte a\" expected=\"97\" actual=\"97\" message=\"\"\nassertion index=3 status=ok kind=eq_i32 label=\"header byte s\" expected=\"115\" actual=\"115\" message=\"\"\nassertion index=4 status=ok kind=eq_i32 label=\"header byte m\" expected=\"109\" actual=\"109\" message=\"\"\nassertion index=5 status=ok kind=eq_i32 label=\"header version\" expected=\"1\" actual=\"1\" message=\"\"\nassertion index=6 status=ok kind=eq_i32 label=\"header v0\" expected=\"0\" actual=\"0\" message=\"\"\nassertion index=7 status=ok kind=eq_i32 label=\"header v1\" expected=\"0\" actual=\"0\" message=\"\"\nassertion index=8 status=ok kind=eq_i32 label=\"header v2\" expected=\"0\" actual=\"0\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/test" as *
#import "alloc/io" as *
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/option" as *
#import "core/result" as *

fn byte_at_or_neg1 %fn &ByteBuf fn i32 i32 \bytes\idx:
    match byte_at bytes idx:
        Option::Some actual:
            actual
        Option::None:
            -1

fn main %impure fn void i32 \void:
    let mut built_len %i32 -1;
    let mut byte0 %i32 -1;
    let mut byte1 %i32 -1;
    let mut byte2 %i32 -1;
    let mut byte3 %i32 -1;
    let mut byte4 %i32 -1;
    let mut byte5 %i32 -1;
    let mut byte6 %i32 -1;
    let mut byte7 %i32 -1;
    match byte_builder_with_capacity 1:
        Result::Err _e:
            unit
        Result::Ok b0:
            match push b0 0:
                Result::Err e:
                    free e
                    unit
                Result::Ok b1:
                    match push b1 %i32 'a':
                        Result::Err e:
                            free e
                            unit
                        Result::Ok b2:
                            match push b2 %i32 's':
                                Result::Err e:
                                    free e
                                    unit
                                Result::Ok b3:
                                    match push b3 %i32 'm':
                                        Result::Err e:
                                            free e
                                            unit
                                        Result::Ok b4:
                                            match push b4 1:
                                                Result::Err e:
                                                    free e
                                                    unit
                                                Result::Ok b5:
                                                    match push b5 0:
                                                        Result::Err e:
                                                            free e
                                                            unit
                                                        Result::Ok b6:
                                                            match push b6 0:
                                                                Result::Err e:
                                                                    free e
                                                                    unit
                                                                Result::Ok b7:
                                                                    match push b7 0:
                                                                        Result::Err e:
                                                                            free e
                                                                            unit
                                                                        Result::Ok b8:
                                                                            match finish b8:
                                                                                Result::Err e:
                                                                                    free e
                                                                                    unit
                                                                                Result::Ok bytes:
                                                                                    set built_len len &bytes;
                                                                                    set byte0 byte_at_or_neg1 &bytes 0;
                                                                                    set byte1 byte_at_or_neg1 &bytes 1;
                                                                                    set byte2 byte_at_or_neg1 &bytes 2;
                                                                                    set byte3 byte_at_or_neg1 &bytes 3;
                                                                                    set byte4 byte_at_or_neg1 &bytes 4;
                                                                                    set byte5 byte_at_or_neg1 &bytes 5;
                                                                                    set byte6 byte_at_or_neg1 &bytes 6;
                                                                                    set byte7 byte_at_or_neg1 &bytes 7;
                                                                                    free bytes;
    let report:
        test_report_new "byte_builder_push_u8_builds_wasm_header"
        |> test_report_push assert_eq "header length" 8 built_len
        |> test_report_push assert_eq "header byte 0" 0 byte0
        |> test_report_push assert_eq "header byte a" 97 byte1
        |> test_report_push assert_eq "header byte s" 115 byte2
        |> test_report_push assert_eq "header byte m" 109 byte3
        |> test_report_push assert_eq "header version" 1 byte4
        |> test_report_push assert_eq "header v0" 0 byte5
        |> test_report_push assert_eq "header v1" 0 byte6
        |> test_report_push assert_eq "header v2" 0 byte7
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## 符号なし LEB128 の代表値

WebAssembly のセクション長や添字に用いる符号なし整数の例として、624485 の符号列が `e5 8e 26` になることを確認する。
`ByteBuilder` から `ByteBuf` へ変換した後も、長さとバイト列が一致する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"leb128_unsigned_example\" count=4 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"leb length\" expected=\"3\" actual=\"3\" message=\"\"\nassertion index=1 status=ok kind=eq_i32 label=\"leb byte 0\" expected=\"229\" actual=\"229\" message=\"\"\nassertion index=2 status=ok kind=eq_i32 label=\"leb byte 1\" expected=\"142\" actual=\"142\" message=\"\"\nassertion index=3 status=ok kind=eq_i32 label=\"leb byte 2\" expected=\"38\" actual=\"38\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/test" as *
#import "alloc/io" as *
#import "alloc/io/leb128" as leb
#import "core/cast" as *
#import "core/option" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let value %u32 cast 624485
    match leb::append byte_builder_empty value:
        Result::Err error:
            free error
            1
        Result::Ok buffer:
            match finish buffer:
                Result::Err error:
                    free error
                    1
                Result::Ok bytes:
                    let report:
                        test_report_new "leb128_unsigned_example"
                        |> test_report_push assert_eq "leb length" 3 len &bytes
                        |> test_report_push assert_eq "leb byte 0" 229 unwrap_or byte_at &bytes 0 -1
                        |> test_report_push assert_eq "leb byte 1" 142 unwrap_or byte_at &bytes 1 -1
                        |> test_report_push assert_eq "leb byte 2" 38 unwrap_or byte_at &bytes 2 -1
                    free bytes
                    let shown test_report_print_stdout report
                    test_report_exit_code shown
```

## byte_builder_growth_preserves_existing_bytes

このケースは、capacity を超えて growth したあとも既存 byte が保持されることを確認します。
public `ByteBuf` からの追加で capacity を超えさせ、emitter が途中の realloc で前半を壊さないことを確認する回帰テストです。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"byte_builder_growth_preserves_existing_bytes\" count=4 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"growth length\" expected=\"10\" actual=\"10\" message=\"\"\nassertion index=1 status=ok kind=eq_i32 label=\"growth byte A\" expected=\"65\" actual=\"65\" message=\"\"\nassertion index=2 status=ok kind=eq_i32 label=\"growth byte E\" expected=\"69\" actual=\"69\" message=\"\"\nassertion index=3 status=ok kind=eq_i32 label=\"growth byte J\" expected=\"74\" actual=\"74\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/test" as *
#import "alloc/io" as *
#import "core/option" as *
#import "core/result" as *

fn byte_at_or_neg1 %fn &ByteBuf fn i32 i32 \bytes\idx:
    match byte_at bytes idx:
        Option::Some actual:
            actual
        Option::None:
            -1

fn main %impure fn void i32 \void:
    let mut built_len %i32 -1;
    let mut byte0 %i32 -1;
    let mut byte4 %i32 -1;
    let mut byte9 %i32 -1;
    match byte_builder_with_capacity 2:
        Result::Err _e:
            unit
        Result::Ok b0:
            match from_str "ABCDEFGHIJ":
                Result::Err _e:
                    free b0
                Result::Ok src:
                    match push b0 src:
                        Result::Err e:
                            free e
                            unit
                        Result::Ok b1:
                            match finish b1:
                                Result::Err e:
                                    free e
                                    unit
                                Result::Ok bytes:
                                    set built_len len &bytes;
                                    set byte0 byte_at_or_neg1 &bytes 0;
                                    set byte4 byte_at_or_neg1 &bytes 4;
                                    set byte9 byte_at_or_neg1 &bytes 9;
                                    free bytes;
    let report:
        test_report_new "byte_builder_growth_preserves_existing_bytes"
        |> test_report_push assert_eq "growth length" 10 built_len
        |> test_report_push assert_eq "growth byte A" 65 byte0
        |> test_report_push assert_eq "growth byte E" 69 byte4
        |> test_report_push assert_eq "growth byte J" 74 byte9
    let shown test_report_print_stdout report
    test_report_exit_code shown
```
