# Project: byte output

`ByteBuilder` に `A` と `あ` を[順/じゅん]に[追加/ついか]し、UTF-8 のバイト[列/れつ]を[構成/こうせい]する。`A` は 1 バイト、`あ` は 3 バイトである。`finish` で 4 バイトの `ByteBuf` を[取得/しゅとく]し、UTF-8 として[検証/けんしょう]してから `str` に[変換/へんかん]する。

`push` は[第/だい] 2 [引数/ひきすう]の[型/かた]に[応/おう]じて[追記/ついき]する[内容/ないよう]を[決/き]める。`%char 'あ'` は[文字/もじ]の UTF-8 [表現/ひょうげん]、`%i32 'あ'` は[文字/もじ]コードの[下位/かい] 8 ビットを[指定/してい]する。ここでは[両方/りょうほう]の[文字/もじ]を `char` として[渡/わた]す。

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
    push builder %char 'あ'

fn make_text_bytes %fn void Result str str \void:
    let built:
        push byte_builder_empty %char 'A'
        |> and_then @append_hiragana
        |> and_then @finish
    match built:
        Result::Err e:
            free e
            Result::Err "could not build UTF-8 bytes"
        Result::Ok bytes:
            match from_utf8 bytes:
                Result::Err _:
                    Result::Err "UTF-8 decoding failed"
                Result::Ok text:
                    Result::Ok text

fn expect_text %fn Result str str fn str Result unit str \got\expected:
    match got:
        Result::Ok text:
            check_eq expected text
        Result::Err msg:
            Result::Err msg

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push expect_text make_text_bytes "Aあ"
    let shown checks_print_report checks
    checks_exit_code shown
```

`and_then` は `Ok` が[保持/ほじ]する `ByteBuilder` を[次/つぎ]の[関数/かんすう]に[渡/わた]す。`Err` の[場合/ばあい]は[後続/こうぞく]の[関数/かんすう]を[呼/よ]ばず、`ByteBuilderError` を[引/ひ]き[継/つ]ぐ。エラーは[処理/しょり]の[途中/とちゅう]で[使/つか]っていたバッファを[所有/しょゆう]する。[再試行/さいしこう]しない[場合/ばあい]は `free` で[解放/かいほう]する。
