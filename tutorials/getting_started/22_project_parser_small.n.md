# Project: [小/ちい]さな parser

パーサーを[作/つく]るときは、バイトの[位置/いち]と[文字/もじ]の[境界/きょうかい]に[注意/ちゅうい]する。テキストの[先頭/せんとう]の[文字/もじ]を[読/よ]むには、`str_char_at_result` に[位置/いち] 0 を[渡/わた]す。[文字列/もじれつ]が[空/から]なら、[位置/いち] 0 は[範囲外/はんいがい]なので Err が[返/かえ]る。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
| #entry main
| #indent 4
| #target std
|
#import "alloc/string" as *
#import "core/result" as *
#import "std/test" as *

enum TinyToken:
    LetterA
    DigitZero
    Other

fn token_code %fn TinyToken i32 \token:
    match token:
        TinyToken::LetterA:
            1
        TinyToken::DigitZero:
            2
        TinyToken::Other:
            0

fn first_token %fn str TinyToken \source:
    match str_char_at_result source 0:
        Result::Err _e:
            TinyToken::Other
        Result::Ok c:
            match c:
                'a':
                    TinyToken::LetterA
                '0':
                    TinyToken::DigitZero
                _:
                    TinyToken::Other

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push assert_eq_i32 1 token_code first_token "abc"
        |> checks_push assert_eq_i32 2 token_code first_token "012"
        |> checks_push assert_eq_i32 0 token_code first_token "xyz"
        |> checks_push assert_eq_i32 0 token_code first_token ""
    let shown checks_print_report checks
    checks_exit_code shown
```

[文字/もじ]の[種類/しゅるい]による[分岐/ぶんき]は `match` で[書/か]く。こうすると、エスケープ[文字/もじ]や ASCII の[範囲/はんい]を[判定/はんてい]する[処理/しょり]を[後/あと]から `core/char` の[関数/かんすう]に[任/まか]せやすい。
