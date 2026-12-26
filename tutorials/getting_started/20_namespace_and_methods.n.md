# namespace と method [呼/よ]び[出/だ]し

[列挙型/れっきょがた]のコンストラクタやトレイトのメソッドを[呼/よ]び[出/だ]すとき、モジュールの[別名/べつめい]で[関数/かんすう]を[指定/してい]するときは、`::` を[使/つか]う。これで、どの[名前空間/なまえくうかん]の[定義/ていぎ]を[使/つか]うかが[分/わ]かる。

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
#import "core/option" as *
#import "core/result" as *
#import "std/test" as *
#import "core/math" as *

trait SizeCode:
    fn size_code %fn Self i32 \x:
        0

impl SizeCode for i32:
    fn size_code %fn i32 i32 \x:
        if lt x 10 then 1 else 2

fn option_code %fn Option i32 i32 \value:
    match value:
        Option::Some inner:
            SizeCode::size_code inner
        Option::None:
            0

fn main %impure fn void i32 \void:
    let small %Option i32 Option::Some 3
    let large %Option i32 Option::Some 30
    let empty %Option i32 Option::None
    let checks:
        checks_new
        |> checks_push assert_eq_i32 1 option_code small
        |> checks_push assert_eq_i32 2 option_code large
        |> checks_push assert_eq_i32 0 option_code empty
    let shown checks_print_report checks
    checks_exit_code shown
```

`Option::Some` のようにコンストラクタの[名前/なまえ]を[書/か]く。[型推論/かたすいろん]で[型/かた]が[決/き]まらないときは、[結果/けっか]を[受/う]け[取/と]る[変数/へんすう]などに `%Option i32` のような[型注釈/かたちゅうしゃく]を[付/つ]ける。
