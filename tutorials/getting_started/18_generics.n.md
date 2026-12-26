# generics

[関数/かんすう]の[型/かた]パラメータは `fn identity <.T: Copy>` のように[宣言/せんげん]し、[型/かた]を[書/か]くときに `.T` として[参照/さんしょう]する。`Option .T` や `Result .T .E` も[型/かた]パラメータを[持/も]つ[標準/ひょうじゅん]の[型/かた]である。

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
#import "core/option" as *
#import "core/result" as *
#import "core/traits/copy" as *
#import "std/test" as *

fn identity <.T: Copy> %fn .T .T \x:
    x

fn main %impure fn void i32 \void:
    let maybe %Option i32 identity some 7
    let answer %Result i32 str identity ok 1
    let checks:
        checks_new
        |> checks_push assert_eq_i32 42 identity 42
        |> checks_push assert identity true
        |> checks_push assert is_some maybe
        |> checks_push assert is_ok answer
    let shown checks_print_report checks
    checks_exit_code shown
```

この[例/れい]では `Copy` の[制約/せいやく]を[付/つ]け、`i32`、`bool`、`Option i32`、`Result i32 str` のようにコピーできる[値/あたい]だけを[受/う]け[取/と]る。[領域/りょういき]を[所有/しょゆう]する[値/あたい]も[扱/あつか]うときは、どこで[所有権/しょゆうけん]を[移/うつ]すか、[借用/しゃくよう]するか、Clone で[複製/ふくせい]するかを[決/き]める。
