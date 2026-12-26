# Result

`Result .T .E` は[成功時/せいこうじ]の[値/あたい]と[失敗/しっぱい]の[理由/りゆう]を[型/かた]で[表/あらわ]す。[失敗/しっぱい]する[可能性/かのうせい]がある[関数/かんすう]は `Result` を[返/かえ]す。[呼/よ]び[出/だ]し[側/がわ]は `match` で[成功時/せいこうじ]と[失敗時/しっぱいじ]の[処理/しょり]を[分/わ]ける。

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
#import "core/result" as *
#import "std/test" as *
#import "core/math" as *

fn divide_10 %fn i32 Result i32 str \x:
    if:
        eq x 0
        then:
            Result::Err "division by zero"
        else:
            Result::Ok div_s 10 x

fn expect_ok %fn Result i32 str fn i32 Result unit str \got\expected:
    match got:
        Result::Ok value:
            check_eq_i32 expected value
        Result::Err msg:
            Result::Err msg

fn expect_err %fn Result i32 str fn str Result unit str \got\expected:
    match got:
        Result::Ok value:
            Result::Err "expected Err"
        Result::Err msg:
            check_str_eq expected msg

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push expect_ok divide_10 2 5
        |> checks_push expect_err divide_10 0 "division by zero"
    let shown checks_print_report checks
    checks_exit_code shown
```

`Result` から[値/あたい]を[取/と]り[出/だ]す[処理/しょり]を[小/ちい]さな[関数/かんすう]に[分/わ]けると、[成功時/せいこうじ]と[失敗時/しっぱいじ]の[動作/どうさ]をそれぞれテストしやすい。
