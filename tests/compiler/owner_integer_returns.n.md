# 整数を格納する列挙型の返却

## option_selects_a_scalar

二つの引数から一方を選ぶ場合も、整数値に対する解放義務は生じない。

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#import "core/option" as *
#import "core/math" as *

fn choose %fn i32 fn i32 Option i32 \a\b:
    if gt a b some a some b

fn main %fn void i32 \void:
    match choose 0 1:
        Option::Some index:
            add index 1
        Option::None:
            0
```

## recursive_result_option

再帰呼び出しが `Result` と `Option` を介して整数を返す。

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#import "core/option" as *
#import "core/result" as *
#import "core/math" as *

fn find %fn i32 fn Option i32 Result Option i32 i32 \idx\found:
    if:
        ge idx 3
        then:
            Result::Ok found
        else:
            if:
                eq idx 1
                then:
                    match found:
                        Option::Some existing:
                            Result::Ok some existing
                        Option::None:
                            find add idx 1 some idx
                else:
                    find add idx 1 found

fn main %fn void i32 \void:
    match find 0 none:
        Result::Ok pipe_index:
            match pipe_index:
                Option::Some index:
                    add index 1
                Option::None:
                    0
        Result::Err e:
            e
```
