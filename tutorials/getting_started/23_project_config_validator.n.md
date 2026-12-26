# Project: config validator

[設定値/せっていち]の[検証/けんしょう]に[失敗/しっぱい]したら、[理由/りゆう]を `Result` の `Err` に[入/い]れて[返/かえ]す。[呼/よ]び[出/だ]し[側/がわ]は[最初/さいしょ]に[検証/けんしょう]を[行/おこな]い、その[後/ご]の[処理/しょり]には[検証済/けんしょうず]みの[値/あたい]だけを[使/つか]う。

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
#import "core/field" as *
#import "core/math" as *

struct ServerConfig:
    port %i32
    workers %i32

fn validate_config %fn ServerConfig Result ServerConfig str \config:
    if:
        lt get config "port" 1
        then:
            Result::Err "port too small"
        else:
            if:
                lt get config "workers" 1
                then:
                    Result::Err "workers too small"
                else:
                    Result::Ok config

fn expect_valid %fn ServerConfig Result unit str \config:
    match validate_config config:
        Result::Ok _ok:
            Result::Ok unit
        Result::Err msg:
            Result::Err msg

fn expect_invalid %fn ServerConfig fn str Result unit str \config\expected:
    match validate_config config:
        Result::Ok _ok:
            Result::Err "expected invalid config"
        Result::Err msg:
            check_str_eq expected msg

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push expect_valid ServerConfig 8080 4
        |> checks_push expect_invalid ServerConfig 0 4 "port too small"
        |> checks_push expect_invalid ServerConfig 8080 0 "workers too small"
    let shown checks_print_report checks
    checks_exit_code shown
```

`ServerConfig` のような[小/ちい]さな[構造体/こうぞうたい]は、[検証/けんしょう]を[済/す]ませてから[次/つぎ]の[処理/しょり]へ[渡/わた]す。どの[関数/かんすう]が[設定値/せっていち]を[検証/けんしょう]するのかが[明確/めいかく]になる。
