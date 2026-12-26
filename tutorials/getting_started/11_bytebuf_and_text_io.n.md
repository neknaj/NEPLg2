# ByteBuf と text I/O

binary data は `ByteBuf` のまま扱い、text として読むときだけ UTF-8 検証付き API で `str` に変換します。外部入力を検証なしで `str` にする書き方は避けます。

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

`ByteBuf` は所有権を持つ buffer です。`from_utf8` のように引数を消費する関数へ渡した後は、同じ値を再利用しません。
