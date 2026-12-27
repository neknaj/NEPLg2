# 複数の呼び出しを経由した所有者の返却

## 失敗した段階に応じて同じ所有者を回収する

`route` の失敗時は `close` がエラーをそのまま返す。成功時には `finish` が処理を続行する。
両方が成功した場合は `finish` が解放し、どちらかが失敗した場合は `check` が要素数を確認して解放する。

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/math/i32/arith" as *

fn route %fn Vec i32 fn bool Result Vec i32 Vec i32 \p\failed:
    if failed (Result::Err p) (Result::Ok p)

fn finish %impure fn Vec i32 impure fn bool Result unit Vec i32 \p\failed:
    match route p failed:
        Result::Ok q:
            free q
            Result::Ok unit
        Result::Err e:
            Result::Err e

fn close %impure fn Result Vec i32 Vec i32 impure fn bool Result unit Vec i32 \previous\failed:
    match previous:
        Result::Ok p:
            finish p failed
        Result::Err e:
            Result::Err e

fn check %impure fn bool impure fn bool i32 \first\second:
    let items unwrap_ok filled 3 5
    match route items first |> close second:
        Result::Ok _: 1
        Result::Err e:
            let size len &e
            free e
            size

fn main %impure fn void i32 \void:
    add (check false false) add (check true false) (check false true)
```
