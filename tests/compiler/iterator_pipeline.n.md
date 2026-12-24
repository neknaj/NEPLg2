# 借用した Vec に対する遅延変換

`fold` は入力順に要素を要求する。`map` と `filter` の順序を入れ替えた場合の合計を比較する。`take 1` の後に 3 を変換するか、`take 0` の上流で 1 要素でも変換するとトラップが発生する。

## iterator_pipeline_order_and_early_stop

neplg2:test
ret: 10
```neplg2
#entry main
#target core
#indent 4
#import "alloc/collections/vec" as *
#import "core/field" as field
#import "core/option" as *
#import "core/result" as *
#import "core/math" as *
#import "core/traits/copy" as *

struct Yielded<.S,.T>:
    state %.S
    item %.T

enum Step<.S,.T>:
    End %.S
    Skip %.S
    Yield %Yielded .S .T

struct Iter<.S,.T>:
    state %.S
    advance %fn .S Step .S .T

struct VecCursor<.T>:
    values %&Vec .T
    index %i32

fn advance_vec <.T: Copy> %fn VecCursor .T Step VecCursor .T .T \cursor:
    let xs field::get cursor "values"
    let i field::get cursor "index"
    match get xs i:
        Option::None:
            Step::End cursor
        Option::Some x:
            Step::Yield Yielded (VecCursor xs add i 1) x

fn iter <.T: Copy> %fn &Vec .T Iter VecCursor .T .T \xs:
    Iter (VecCursor xs 0) @advance_vec

struct MapState<.S,.T,.U>:
    advance %fn .S Step .S .T
    transform %fn .T .U
    state %.S

fn advance_map <.S,.T,.U> %fn MapState .S .T .U Step MapState .S .T .U .U \m:
    let advance field::get m "advance"
    let f field::get m "transform"
    let state field::get m "state"
    match advance state:
        Step::End s:
            Step::End MapState @advance @f s
        Step::Skip s:
            Step::Skip MapState @advance @f s
        Step::Yield pair:
            let x field::get pair "item"
            let s field::get pair "state"
            Step::Yield Yielded (MapState @advance @f s) f x

fn map <.S,.T,.U> %fn Iter .S .T fn fn .T .U Iter MapState .S .T .U .U \input\f:
    let advance field::get input "advance"
    let state field::get input "state"
    Iter (MapState @advance @f state) @advance_map

struct FilterState<.S,.T>:
    advance %fn .S Step .S .T
    accept %fn .T bool
    state %.S

fn advance_filter <.S,.T: Copy> %fn FilterState .S .T Step FilterState .S .T .T \m:
    let advance field::get m "advance"
    let p field::get m "accept"
    let state field::get m "state"
    match advance state:
        Step::End s:
            Step::End FilterState @advance @p s
        Step::Skip s:
            Step::Skip FilterState @advance @p s
        Step::Yield pair:
            let x field::get pair "item"
            let s field::get pair "state"
            let new_state FilterState @advance @p s
            if:
                p x
                then Step::Yield Yielded new_state x
                else Step::Skip new_state

fn filter <.S,.T: Copy> %fn Iter .S .T fn fn .T bool Iter FilterState .S .T .T \input\p:
    let advance field::get input "advance"
    let state field::get input "state"
    Iter (FilterState @advance @p state) @advance_filter

struct TakeState<.S,.T>:
    advance %fn .S Step .S .T
    remaining %i32
    state %.S

fn advance_take <.S,.T> %fn TakeState .S .T Step TakeState .S .T .T \m:
    let n field::get m "remaining"
    if:
        le n 0
        then Step::End m
        else:
            let advance field::get m "advance"
            let state field::get m "state"
            match advance state:
                Step::End s:
                    Step::End TakeState @advance n s
                Step::Skip s:
                    Step::Skip TakeState @advance n s
                Step::Yield pair:
                    let x field::get pair "item"
                    let s field::get pair "state"
                    Step::Yield Yielded (TakeState @advance sub n 1 s) x

fn take <.S,.T> %fn Iter .S .T fn i32 Iter TakeState .S .T .T \input\n:
    let advance field::get input "advance"
    let state field::get input "state"
    Iter (TakeState @advance n state) @advance_take

fn fold <.S,.T,.A> %fn Iter .S .T fn .A fn fn .A fn .T .A .A \input\init\step:
    let advance field::get input "advance"
    let mut state field::get input "state"
    let mut more true
    let mut acc init
    while more:
        do:
            match advance state:
                Step::End s:
                    set state s
                    set more false
                Step::Skip s:
                    set state s
                Step::Yield pair:
                    let x field::get pair "item"
                    set state field::get pair "state"
                    set acc step acc x
    acc

fn double %fn i32 i32 \x:
    mul x 2

fn double_before_three %fn i32 i32 \x:
    if:
        eq x 3
        then:
            #intrinsic "unreachable" <> ()
        else double x

fn fail_on_any %fn i32 i32 \_:
    #intrinsic "unreachable" <> ()

fn over_two %fn i32 bool \x:
    gt x 2

fn sum %fn i32 fn i32 i32 \a\b:
    add a b

fn main %impure fn void i32 \void:
    let xs %Vec i32:
        unwrap_ok new
        |> push 1 |> uwok
        |> push 2 |> uwok
        |> push 3 |> uwok
    let total %i32:
        iter &xs
        |> map @double
        |> filter @over_two
        |> fold 0 @sum
    let reverse %i32:
        iter &xs
        |> filter @over_two
        |> map @double
        |> fold 0 @sum
    let first %i32:
        iter &xs
        |> map @double_before_three
        |> filter @over_two
        |> take 1
        |> fold 0 @sum
    let empty_sum %i32:
        iter &xs
        |> map @fail_on_any
        |> take 0
        |> fold 0 @sum
    free xs
    if:
        and eq total 10 and eq reverse 6 and eq first 4 eq empty_sum 0
        then total
        else:
            #intrinsic "unreachable" <> ()
```
