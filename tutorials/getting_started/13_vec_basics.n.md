# Vec の[基本/きほん]

`Vec .T` は[要素/ようそ]を[格納/かくのう]する[領域/りょういき]を[所有/しょゆう]し、[必要/ひつよう]に[応/おう]じて[容量/ようりょう]を[増/ふ]やせる。[作成/さくせい]や[要素/ようそ]の[追加/ついか]は[失敗/しっぱい]することがあるため、`Result` を `match` で[調/しら]べる。`new` は[引数/ひきすう]を[取/と]らない。この[例/れい]では、[結果/けっか]を[受/う]け[取/と]る[変数/へんすう]の[型/かた]を `Result Vec i32 StdErrorKind` と[書/か]いて、[要素/ようそ]の[型/かた]を[指定/してい]する。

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
#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/result" as *
#import "std/test" as *
#import "core/field" as *

fn build_numbers %impure fn void Result Vec i32 str \void:
    let created %Result Vec i32 StdErrorKind new
    match created:
        Result::Err _e:
            Result::Err "vec.new failed"
        Result::Ok v0:
            match push v0 10:
                Result::Err e:
                    free into_owner e;
                    Result::Err "vec.push 10 failed"
                Result::Ok v1:
                    match push v1 20:
                        Result::Err e:
                            free into_owner e;
                            Result::Err "vec.push 20 failed"
                        Result::Ok v2:
                            Result::Ok v2

fn expect_item %fn &Vec i32 fn i32 fn i32 Result unit str \v\idx\expected:
    match get v idx:
        Option::Some value:
            check_eq_i32 expected value
        Option::None:
            Result::Err "missing vec item"

fn main %impure fn void i32 \void:
    match build_numbers:
        Result::Err msg:
            let checks checks_push checks_new Result::Err msg
            let shown checks_print_report checks
            checks_exit_code shown
        Result::Ok numbers:
            let n %i32 len &numbers
            let item0 %Result unit str expect_item &numbers 0 10
            let item1 %Result unit str expect_item &numbers 1 20
            let checks:
                checks_new
                |> checks_push assert_eq_i32 2 n
                |> checks_push item0
                |> checks_push item1
            free numbers;
            let shown checks_print_report checks
            checks_exit_code shown
```

`Vec` を[使/つか]い[終/お]えたら `free` で[領域/りょういき]を[解放/かいほう]する。[要素/ようそ]を[読/よ]むだけなら `&numbers` を[渡/わた]す。こうすれば、[呼/よ]び[出/だ]し[側/がわ]が[所有権/しょゆうけん]を[保/たも]てる。
