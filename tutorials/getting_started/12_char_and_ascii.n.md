# char と ASCII

`char` は Unicode スカラー[値/ち]を[表/あらわ]す。ASCII の[判定/はんてい]や UTF-8 への[符号化/ふごうか]には `core/char` の[関数/かんすう]を[使/つか]う。`str` のバイト[位置/いち]と `char` の[値/あたい]を[区別/くべつ]する。

`core/cast/char` の `cast c` は、`char` [型/かた]の `c` が[表/あらわ]す[値/あたい]を `i32` で[返/かえ]す。
[例/たと]えば `cast %char 'あ'` の[結果/けっか]は `0x3042` である。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
```neplg2
| #entry main
| #indent 4
| #target std
|
#import "alloc/string" as *
#import "core/cast/char" as *
#import "core/char" as *
#import "core/result" as *
#import "std/test" as *

fn expect_char %fn Result char str fn i32 Result unit str \got\expected_code:
    match got:
        Result::Ok c:
            check_eq expected_code cast c
        Result::Err msg:
            Result::Err msg

fn main %impure fn void i32 \void:
    let a %char 'A'
    let hira %char 'あ'
    let checks:
        checks_new
        |> checks_push assert_eq 65 cast a
        |> checks_push assert char_is_ascii_alpha a
        |> checks_push assert char_is_ascii_digit '7'
        |> checks_push assert char_is_ascii_whitespace '\n'
        |> checks_push assert_eq 1 char_utf8_len a
        |> checks_push assert_eq 3 char_utf8_len hira
        |> checks_push expect_char str_char_at_result "Aあ" 1 0x3042
    let shown checks_print_report checks
    checks_exit_code shown
```

ASCII だけを[受/う]け[付/つ]ける[処理/しょり]では `char_is_ascii_*` を[使/つか]う。UTF-8 では、[一文字/ひともじ]を[表/あらわ]すのに[複数/ふくすう]のバイトが[必要/ひつよう]なことがある。
