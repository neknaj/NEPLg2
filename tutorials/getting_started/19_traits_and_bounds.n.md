# trait と bound

トレイトは、ある[型/かた]でどのような[操作/そうさ]ができるかを[表/あらわ]す。[総称関数/そうしょうかんすう]の[型/かた]パラメータに[制約/せいやく]を[付/つ]けると、その[操作/そうさ]ができる[型/かた]だけを[受/う]け[取/と]れる。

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
#import "core/result" as *
#import "std/test" as *
#import "core/math" as *

trait Score:
    fn score %fn Self i32 \x:
        x

impl Score for i32:
    fn score %fn i32 i32 \x:
        x

fn add_score <.T: Score> %fn .T fn i32 i32 \x\bonus:
    add Score::score x bonus

fn main %impure fn void i32 \void:
    let checks:
        checks_new
        |> checks_push assert_eq_i32 15 add_score 10 5
    let shown checks_print_report checks
    checks_exit_code shown
```

[標準/ひょうじゅん]ライブラリのコレクションは `HashKey&Copy` や `Ord` などの[制約/せいやく]を[使/つか]う。コピーが[必要/ひつよう]な[操作/そうさ]に Copy を[要求/ようきゅう]すると、[所有権/しょゆうけん]を[持/も]つ[値/あたい]の[浅/あさ]いコピーを[防/ふせ]げる。
