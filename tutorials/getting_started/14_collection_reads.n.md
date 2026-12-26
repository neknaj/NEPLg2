# collection の[読/よ]み[取/と]り

コレクションから[値/あたい]を[読/よ]むときは、[所有権/しょゆうけん]を[渡/わた]す[操作/そうさ]と、コレクションを[借用/しゃくよう]して[要素/ようそ]をコピーする[操作/そうさ]を[区別/くべつ]する。`get` は `&Vec .T` を[受/う]け[取/と]り、`.T: Copy` を[満/み]たす[要素/ようそ]を[読/よ]み[取/と]る。[指定/してい]した[位置/いち]に[要素/ようそ]があれば、そのコピーを Some に[入/い]れて[返/かえ]す。[範囲外/はんいがい]なら None を[返/かえ]す。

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
#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/result" as *
#import "std/test" as *
#import "core/field" as *
#import "core/math" as *

fn has_at %fn &Vec i32 fn i32 fn i32 bool \v\idx\expected:
    match get v idx:
        Option::Some value:
            eq value expected
        Option::None:
            false

fn main %impure fn void i32 \void:
    match filled 3 7:
        Result::Err _e:
            let checks checks_push checks_new Result::Err "vec.filled failed"
            let shown checks_print_report checks
            checks_exit_code shown
        Result::Ok values:
            let n %i32 len &values
            let has0 %bool has_at &values 0 7
            let has2 %bool has_at &values 2 7
            let has3 %bool has_at &values 3 7
            let checks:
                checks_new
                |> checks_push assert_eq_i32 3 n
                |> checks_push assert has0
                |> checks_push assert has2
                |> checks_push assert not has3
            free values;
            let shown checks_print_report checks
            checks_exit_code shown
```

Copy を[実装/じっそう]していない[要素/ようそ]を[読/よ]むには、[所有権/しょゆうけん]をどこに[移/うつ]すか、どこまで[借用/しゃくよう]できるかを[考/かんが]える。[入門編/にゅうもんへん]ではまず、コレクションを[借用/しゃくよう]して Copy を[実装/じっそう]した[要素/ようそ]を[読/よ]み[取/と]る。
