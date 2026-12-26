# cleanup と Drop [方針/ほうしん]

[標準/ひょうじゅん]ライブラリには、コレクションやバッファが[所有/しょゆう]する[領域/りょういき]を[明示的/めいじてき]に[解放/かいほう]する API がある。Drop の[処理/しょり]と Resource IR を[整備/せいび]し、コンパイラが[安全/あんぜん]に[解放/かいほう]できる[範囲/はんい]を[広/ひろ]げる[計画/けいかく]である。[引数/ひきすう]を[取/と]らない `new` の[結果/けっか]を[受/う]け[取/と]る[変数/へんすう]には、`Result Vec i32 StdErrorKind` と[型/かた]を[書/か]く。これで[要素/ようそ]の[型/かた]が[決/き]まり、[関数名/かんすうめい]の[後/あと]に[型引数/かたひきすう]を[書/か]く[必要/ひつよう]がなくなる。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
| #entry main
| #indent 4
| #target std
|
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let created %Result Vec i32 StdErrorKind new
    match created:
        Result::Err _e:
            let checks checks_push checks_new Result::Err "vec.new failed"
            let shown checks_print_report checks
            checks_exit_code shown
        Result::Ok values:
            let checks:
                checks_new
                |> checks_push assert_eq_i32 0 len &values
            free values;
            let shown checks_print_report checks
            checks_exit_code shown
```

[入門編/にゅうもんへん]では、メモリを[直接/ちょくせつ][確保/かくほ]する[方法/ほうほう]やポインタの[計算/けいさん]は[扱/あつか]わない。[公開/こうかい] API だけで[書/か]けない[処理/しょり]があれば、[標準/ひょうじゅん]ライブラリに[必要/ひつよう]な[機能/きのう]が[足/た]りているかを[確/たし]かめる。
