# ByteBuf と text I/O

バイナリデータは `ByteBuf` のまま[扱/あつか]う。テキストとして[読/よ]むときは、UTF-8 として[正/ただ]しいかを[検証/けんしょう]する API で `str` に[変換/へんかん]する。[外部/がいぶ]から[受/う]け[取/と]ったデータは、[検証/けんしょう]を[済/す]ませてから `str` として[使/つか]う。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok]
    ##: [0] ok
    ##: [1] ok
```neplg2
| #entry main
| #indent 4
| #target std
|
#import "alloc/io" as *
#import "core/result" as *
#import "std/test" as *

fn roundtrip_text %impure fn str Result str str \text:
    match from_str text:
        Result::Err _e:
            Result::Err "encode failed"
        Result::Ok bytes:
            match from_utf8 bytes:
                Result::Err _e:
                    Result::Err "decode failed"
                Result::Ok out:
                    Result::Ok out

fn expect_text %fn Result str str fn str Result unit str \got\expected:
    match got:
        Result::Ok out:
            check_str_eq expected out
        Result::Err msg:
            Result::Err msg

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push expect_text roundtrip_text "NEPL" "NEPL"
        |> checks_push expect_text roundtrip_text "Aあ" "Aあ"
    let shown checks_print_report checks
    checks_exit_code shown
```

`ByteBuf` はバッファの[領域/りょういき]を[所有/しょゆう]する。`from_utf8` のように[引数/ひきすう]を[消費/しょうひ]する[関数/かんすう]に[渡/わた]すと、[呼/よ]び[出/だ]し[側/がわ]は[同/おな]じ[値/あたい]を[再利用/さいりよう]できない。
