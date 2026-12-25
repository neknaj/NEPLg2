# Project: byte output

`ByteBuilder` に `A` と `あ` を[順/じゅん]に[追加/ついか]し、UTF-8 のバイト[列/れつ]を[構成/こうせい]する。`A` は 1 バイト、`あ` は 3 バイトである。`byte_builder_finish` で 4 バイトの `ByteBuf` を[取得/しゅとく]し、UTF-8 として[検証/けんしょう]してから `str` に[変換/へんかん]する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
| #entry main
| #indent 4
| #target std
|
#import "alloc/io" as *
#import "core/result" as *
#import "std/test" as *

fn append_hiragana %fn ByteBuilder Result ByteBuilder ByteBuilderError \builder:
    byte_builder_push_char_utf8 builder 'あ'

fn make_text_bytes %fn void Result str str \void:
    let built:
        byte_builder_push_char_utf8 byte_builder_empty 'A'
        |> and_then @append_hiragana
        |> and_then @byte_builder_finish
    match built:
        Result::Err e:
            byte_builder_error_free e
            Result::Err "could not build UTF-8 bytes"
        Result::Ok bytes:
            match io_bytebuf_to_str_result bytes:
                Result::Err _:
                    Result::Err "UTF-8 decoding failed"
                Result::Ok text:
                    Result::Ok text

fn expect_text %fn Result str str fn str Result unit str \got\expected:
    match got:
        Result::Ok text:
            check_str_eq expected text
        Result::Err msg:
            Result::Err msg

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push expect_text make_text_bytes "Aあ"
    let shown checks_print_report checks
    checks_exit_code shown
```

`and_then` は `Ok` が[保持/ほじ]する `ByteBuilder` を[次/つぎ]の[関数/かんすう]に[渡/わた]す。`Err` の[場合/ばあい]は[後続/こうぞく]の[関数/かんすう]を[呼/よ]ばず、`ByteBuilderError` を[引/ひ]き[継/つ]ぐ。エラーは[処理途中/しょりとちゅう]のバッファを[所有/しょゆう]するため、[再試行/さいしこう]しない[場合/ばあい]は `byte_builder_error_free` で[解放/かいほう]する。
