# [値/あたい]と[型/かた]

NEPLg2 では、[数値/すうち]や[文字列/もじれつ]などの[基本的/きほんてき]な[値/あたい]も[式/しき]として[扱/あつか]う。[型/かた]を[読/よ]み[取/と]りにくい[箇所/かしょ]や、[推論/すいろん]した[型/かた]を[確認/かくにん]したい[箇所/かしょ]に[型注釈/かたちゅうしゃく]を[付/つ]ける。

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
    let n %i32 40
    let ok %bool true
    let text %str "nepl"
    let unit_value %unit unit
    let checks:
        checks_new
        |> checks_push assert_eq_i32 42 add n 2
        |> checks_push assert ok
        |> checks_push assert_str_eq "text value" "nepl" text
    let shown checks_print_report checks
    checks_exit_code shown
```

`str` は UTF-8 で[表/あらわ]した[文字列/もじれつ]である。バイト[数/すう]と[文字数/もじすう]は[一致/いっち]するとは[限/かぎ]らない。Part 3 で[両者/りょうしゃ]の[違/ちが]いを[詳/くわ]しく[扱/あつか]う。
