# UTF-8 のバイト[位置/いち]と[文字/もじ]の[位置/いち]

`str` は[文字列/もじれつ]を UTF-8 で[表/あらわ]す。`len` はバイト[数/すう]を、`str_char_count` は Unicode スカラー[値/ち]の[個数/こすう]を[返/かえ]す。[例/たと]えば `"Aあ"` では `A` が 1 バイト、`あ` が 3 バイトを[占/し]めるため、[前者/ぜんしゃ]は 4、[後者/こうしゃ]は 2 となる。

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

fn expect_str_ok %fn Result str str fn str Result unit str \got\expected:
    match got:
        Result::Ok text:
            check_str_eq expected text
        Result::Err msg:
            Result::Err msg

fn main %impure fn void i32 \void:
    let text %str "Aあ"
    let checks:
        checks_new
        |> checks_push assert_eq_i32 4 len text
        |> checks_push assert_eq_i32 2 str_char_count text
        |> checks_push expect_str_ok str_slice_chars_result text 1 2 "あ"
        |> checks_push assert is_err str_slice_result text 2 3
    let shown checks_print_report checks
    checks_exit_code shown
```

`str_slice_chars_result text 1 2` は[文字/もじ]の[位置/いち]を[指定/してい]して、`あ` を[取/と]り[出/だ]す。`str_slice_result text 2 3` はバイト[位置/いち]を[指定/してい]する。[位置/いち] 2 と 3 はいずれも `あ` の[途中/とちゅう]に[当/あ]たるため、[結果/けっか]は `Err` となる。

[長/なが]さの[取得/しゅとく]、[比較/ひかく]、[検索/けんさく]には `core/str` を[使/つか]う。[例/たと]えば `"Aあ" |> find "あ"` は[先頭/せんとう]からのバイト[位置/いち]を `Some 1` として[返/かえ]す。[上/うえ]の[例/れい]では[部分文字列/ぶぶんもじれつ]を[複製/ふくせい]するため、`core/str` の[関数/かんすう]も[公開/こうかい]する `alloc/string` をインポートした。
