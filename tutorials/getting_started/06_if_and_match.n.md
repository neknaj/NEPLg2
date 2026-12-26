# if と match

`if` も `match` も[値/あたい]を[返/かえ]す[式/しき]である。[列挙型/れっきょがた]の[値/あたい]やリテラルに[応/おう]じて[処理/しょり]を[分/わ]けるとき、`if` の[入/い]れ[子/こ]が[深/ふか]くなるなら `match` を[使/つか]う。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
```neplg2
| #entry main
| #indent 4
| #target std
|
#import "core/result" as *
#import "std/test" as *
#import "core/math" as *

fn grade %fn i32 i32 \score:
    if:
        lt score 60
        then:
            0
        else:
            if:
                lt score 80
                then:
                    1
                else:
                    2

fn escape_code %fn char i32 \c:
    match c:
        '\n':
            10
        '\r':
            13
        '\t':
            9
        _:
            0

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push assert_eq_i32 0 grade 40
        |> checks_push assert_eq_i32 1 grade 70
        |> checks_push assert_eq_i32 2 grade 90
        |> checks_push assert_eq_i32 10 escape_code '\n'
        |> checks_push assert_eq_i32 0 escape_code 'A'
    let shown checks_print_report checks
    checks_exit_code shown
```

`escape_code` のように[一/ひと]つの[値/あたい]を[複数/ふくすう]の[候補/こうほ]と[比較/ひかく]する[処理/しょり]は、`match` で[書/か]くと[候補/こうほ]の[漏/も]れや[重複/ちょうふく]に[気/き]づきやすい。
