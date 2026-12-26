# UTF-8 のバイト位置と文字の位置

`str` は UTF-8 で表現する。`len` はバイト数を、`str_char_count` は Unicode スカラー値の個数を返す。例えば `"Aあ"` では `A` が 1 バイト、`あ` が 3 バイトを占めるため、前者は 4、後者は 2 となる。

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

`str_slice_chars_result text 1 2` は文字の位置を指定し、`あ` を返す。`str_slice_result text 2 3` はバイト位置を指定する。位置 2 と 3 はいずれも `あ` の途中に当たるため、結果は `Err` となる。

長さの取得、比較、検索には `core/str` を使う。例えば `"Aあ" |> find "あ"` は先頭からのバイト位置 `Some 1` を返す。上の例では部分文字列を複製するため、`core/str` の関数も公開する `alloc/string` をインポートした。
