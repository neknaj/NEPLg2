# std/test の[基本/きほん]

[一/ひと]つの `main` で[複数/ふくすう]のテストを[続/つづ]けて[実行/じっこう]するには、`std/test` の `checks_new` と `checks_push` を[使/つか]う。[各/かく]テストの[結果/けっか]を `Result unit str` として[集/あつ]め、[最後/さいご]に `checks_exit_code` で[終了/しゅうりょう]コードに[変換/へんかん]する。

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

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push assert_eq_i32 3 add 1 2
        |> checks_push assert_str_eq "equal strings" "hello" "hello"
        |> checks_push assert true
    let shown checks_print_report checks
    checks_exit_code shown
```

`checks_exit_code` は[標準出力/ひょうじゅんしゅつりょく]に[何/なに]も[書/か]き[込/こ]まない。このチュートリアルでは、[読者/どくしゃ]が[手元/てもと]でも CI の[記録/きろく]でも[結果/けっか]を[確認/かくにん]できるように、`checks_print_report` を[明示的/めいじてき]に[呼/よ]ぶ。
