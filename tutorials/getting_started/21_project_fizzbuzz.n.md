# Project: FizzBuzz

[小/ちい]さなプログラムを[作/つく]るときは、まず[判定/はんてい]を[行/おこな]う[純粋/じゅんすい]な[関数/かんすう]を[書/か]き、[最後/さいご]に[入出力/にゅうしゅつりょく]の[処理/しょり]を[加/くわ]える。ここでは FizzBuzz の[判定結果/はんていけっか]を `str` で[返/かえ]す[関数/かんすう]をテストする。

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
#import "core/result" as *
#import "std/test" as *
#import "core/math" as *

fn fizzbuzz_word %fn i32 str \n:
    if:
        eq rem_s n 15 0
        then:
            "FizzBuzz"
        else:
            if:
                eq rem_s n 3 0
                then:
                    "Fizz"
                else:
                    if:
                        eq rem_s n 5 0
                        then:
                            "Buzz"
                        else:
                            "Number"

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push assert_str_eq "fizzbuzz 1" "Number" fizzbuzz_word 1
        |> checks_push assert_str_eq "fizzbuzz 3" "Fizz" fizzbuzz_word 3
        |> checks_push assert_str_eq "fizzbuzz 5" "Buzz" fizzbuzz_word 5
        |> checks_push assert_str_eq "fizzbuzz 15" "FizzBuzz" fizzbuzz_word 15
    let shown checks_print_report checks
    checks_exit_code shown
```

[標準出力/ひょうじゅんしゅつりょく]に[結果/けっか]を[書/か]き[出/だ]すには、`std/stdio` をインポートして `println` を[呼/よ]ぶ。[判定/はんてい]の[関数/かんすう]は[純粋/じゅんすい]なままにしておくと、[出力/しゅつりょく]の[方法/ほうほう]を[変/か]えても[同/おな]じテストを[使/つか]える。
