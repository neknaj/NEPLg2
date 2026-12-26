# import と module

`#import` は[別/べつ]のモジュールで[定義/ていぎ]した[名前/なまえ]を[使/つか]うための[宣言/せんげん]である。このチュートリアルの[短/みじか]い[例/れい]では `as *` を[使/つか]う。モジュールに[別名/べつめい]を[付/つ]けると、どこで[定義/ていぎ]した[名前/なまえ]かが[分/わ]かりやすい。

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
#import "core/math" as math
#import "core/result" as *
#import "std/test" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push assert_eq_i32 7 math::add 3 4
        |> checks_push assert_eq_i32 12 math::mul 3 4
    let shown checks_print_report checks
    checks_exit_code shown
```

`as *` は[学習時/がくしゅうじ]や[小/ちい]さなテストで[便利/べんり]である。[大/おお]きなモジュールでは[名前/なまえ]の[衝突/しょうとつ]を[避/さ]けるために[別名/べつめい]を[使/つか]う。
