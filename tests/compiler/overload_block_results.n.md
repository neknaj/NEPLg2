# ブロックの末尾にあるオーバーロードの選択

分岐ごとの末尾式に、呼び出し側が指定した結果型を適用する。途中の式は各引数の型で検査する。

## 具体型を指定した変数で容量の確保と既存の Vec を選択する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *
#import "core/traits/copy" as *

fn reserve %impure fn Vec i32 impure fn bool Result Vec i32 StdErrorKind \out\allocate:
    let mut current %Result Vec i32 StdErrorKind if:
        allocate
        then:
            v::free out
            v::with_capacity 17
        else:
            Result::Ok out
    current

fn main %impure fn void i32 \void:
    let empty %Vec i32 v::vec_empty
    let result reserve empty true
    match result:
        Result::Ok items:
            v::free items
            0
        Result::Err _:
            1
```

## 型パラメータを持つ関数で既存の Vec を返す

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *
#import "core/traits/copy" as *

fn reserve <.T: Copy> %impure fn Vec .T impure fn bool Result Vec .T StdErrorKind \out\allocate:
    let mut current %Result Vec .T StdErrorKind if:
        allocate
        then:
            v::free out
            v::with_capacity 17
        else:
            Result::Ok out
    current

fn main %impure fn void i32 \void:
    let empty %Vec i32 v::vec_empty
    let result reserve empty false
    match result:
        Result::Ok items:
            v::free items
            0
        Result::Err _:
            1
```

## then と else の型が異なる場合は両方の末尾式を診断する

neplg2:test[compile_fail]
diag_code: type.if.branches_mismatch
```neplg2
#entry main
#target core
#no_prelude
fn pick %fn i32 bool \_: true
fn pick %fn i32 i32 \n: n
fn main %fn void i32 \void:
    if:
        true
        then:
            pick 12
        else:
            false
```
