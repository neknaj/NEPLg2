# [関数/かんすう]、block、[末尾式/まつびしき]

[関数/かんすう]の[本体/ほんたい]では、[最後/さいご]の[式/しき]の[値/あたい]が[戻/もど]り[値/ち]になる。[途中/とちゅう]の[式/しき]を[文/ぶん]として[終/お]えるときは `;` を[置/お]く。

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

fn clamp_0_10 %fn i32 i32 \x:
    if:
        lt x 0
        then:
            0
        else:
            if:
                lt 10 x
                then:
                    10
                else:
                    x

fn score %fn i32 i32 \raw:
    let adjusted %i32 add raw 3
    clamp_0_10 adjusted

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push assert_eq_i32 0 score -10
        |> checks_push assert_eq_i32 8 score 5
        |> checks_push assert_eq_i32 10 score 20
    let shown checks_print_report checks
    checks_exit_code shown
```

`score` は[末尾/まつび]の[式/しき] `clamp_0_10 adjusted` の[値/あたい]を[返/かえ]す。[計算/けいさん]の[途中/とちゅう]で[得/え]た[値/あたい]には、その[役割/やくわり]が[分/わ]かりやすくなるときに[名前/なまえ]を[付/つ]ける。
