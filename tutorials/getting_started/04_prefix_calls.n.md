# [前置/ぜんち][呼/よ]び[出/だ]しと pipe

NEPLg2 では[関数名/かんすうめい]を[引数/ひきすう]の[前/まえ]に[書/か]く。`add 1 2` は `add` に `1` と `2` を[渡/わた]す[式/しき]である。[処理/しょり]の[順序/じゅんじょ]を[左/ひだり]から[右/みぎ]へ[示/しめ]したいときはパイプを[使/つか]う。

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

fn double %fn i32 i32 \x:
    mul x 2

fn add_five %fn i32 i32 \x:
    add x 5

fn main %impure fn void i32 \void:
    let prefix %i32 double add_five 10
    let piped %i32:
        10
        |> add_five
        |> double
    let checks:
        checks_new
        |> checks_push assert_eq_i32 30 prefix
        |> checks_push assert_eq_i32 30 piped
    let shown checks_print_report checks
    checks_exit_code shown
```

まず[前置/ぜんち][呼/よ]び[出/だ]しで[関数/かんすう]と[引数/ひきすう]の[対応/たいおう]を[確/たし]かめる。[値/あたい]を[順/じゅん]に[変換/へんかん]するときは、パイプを[使/つか]うと[処理/しょり]の[流/なが]れを[追/お]いやすい。
