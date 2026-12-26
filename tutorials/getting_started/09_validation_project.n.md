# [小/ちい]さな[検証/けんしょう] project

[入力値/にゅうりょくち]の[検証/けんしょう]には、[最初/さいしょ]に[見/み]つけた[誤/あやま]りを `Err` として[返/かえ]す[関数/かんすう]を[用意/ようい]する。[呼/よ]び[出/だ]し[側/がわ]は `match` で[検証結果/けんしょうけっか]を[受/う]け[取/と]る。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
```neplg2
| #entry main
| #indent 4
| #target std
|
#import "core/result" as *
#import "std/test" as *
#import "core/math" as *

fn validate_port %fn i32 Result i32 str \port:
    if:
        lt port 1
        then:
            Result::Err "port too small"
        else:
            if:
                lt 65535 port
                then:
                    Result::Err "port too large"
                else:
                    Result::Ok port

fn expect_port %fn i32 fn i32 Result unit str \input\expected:
    match validate_port input:
        Result::Ok port:
            check_eq_i32 expected port
        Result::Err msg:
            Result::Err msg

fn expect_port_error %fn i32 fn str Result unit str \input\expected:
    match validate_port input:
        Result::Ok port:
            Result::Err "expected validation error"
        Result::Err msg:
            check_str_eq expected msg

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push expect_port 8080 8080
        |> checks_push expect_port_error 0 "port too small"
        |> checks_push expect_port_error 70000 "port too large"
    let shown checks_print_report checks
    checks_exit_code shown
```

[検証時/けんしょうじ]に[失敗/しっぱい]の[理由/りゆう]を `Err` に[含/ふく]めておくと、[呼/よ]び[出/だ]し[側/がわ]はプログラムを[止/と]めずに、エラーの[表示/ひょうじ]、[既定値/きていち]の[使用/しよう]、[再入力/さいにゅうりょく]などから[対応/たいおう]を[選/えら]べる。
