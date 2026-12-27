# 文脈を切り替える前置式

## 同じ語を異なる文脈で解釈する

式 `mix mix x y z` の外側の mix は文脈 A で 3 引数、内側の mix は文脈 B で 1 引数を取る。
先頭の子で A から B を経て A に入り、内側の式が完了すると親の第 2 引数の A に戻る。
続く第 3 引数は B で解釈する。後置順では x、内側の mix、y、z、外側の mix となる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/syntax/prefix" as p
#import "compiler/syntax/prefix" as { PrefixNode }
#import "compiler/ir/model" as { IrSpan }
#import "core/test" as *
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/option" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
fn resolve %fn i32 fn str i32 \context\word:
    assert_eq "mix" word
    if eq context 10 101 202
fn check %fn PrefixNode fn i32 fn i32 fn i32 fn i32 fn i32 unit \node\context\operation\arity\start\end:
    assert_eq context node.context
    assert_eq operation node.operation
    assert_eq arity node.arity
    assert_eq 8 node.span.file_id
    assert_eq start node.span.start
    assert_eq end node.span.end
fn main %impure fn void i32 \void:
    let state unwrap_ok p::new 10
    let outer resolve unwrap p::context &state "mix"
    let children %Vec i32:
        unwrap_ok v::new
        |> v::push 20 |> unwrap_ok
        |> v::push 10 |> unwrap_ok
        |> v::push 20 |> unwrap_ok
    let state unwrap_ok p::push state outer &children IrSpan 8 0 3
    v::free children
    let inner resolve unwrap p::context &state "mix"
    let child %Vec i32 unwrap_ok v::new
    let child unwrap_ok v::push child 10
    let state unwrap_ok p::push state inner &child IrSpan 8 4 7
    v::free child
    assert_eq 10 unwrap p::context &state
    let state unwrap_ok p::leaf state 1 IrSpan 8 8 9
    assert_eq 10 unwrap p::context &state
    let state unwrap_ok p::leaf state 2 IrSpan 8 10 11
    assert_eq 20 unwrap p::context &state
    let empty %Vec i32 unwrap_ok v::new
    let state unwrap_ok p::push state 1 &empty IrSpan 8 12 13
    v::free empty
    assert is_none p::context &state
    let tree unwrap_ok p::finish state IrSpan 8 13 13
    assert_eq 5 p::len &tree
    check unwrap p::get &tree 0 10 1 0 8 9
    check unwrap p::get &tree 1 20 202 1 4 7
    check unwrap p::get &tree 2 10 2 0 10 11
    check unwrap p::get &tree 3 20 1 0 12 13
    check unwrap p::get &tree 4 10 101 3 0 3
    assert is_none p::get &tree -1
    assert is_none p::get &tree 5
    p::free tree
    0
```

## 入力不足と余分な入力

入力が空の場合は根の文脈を返す。子が不足した場合は、直近の未完成の親と
不足した引数の番号を示す。余分な入力は最初の余分な語の位置を指す。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/syntax/prefix" as p
#import "compiler/syntax/prefix" as { PrefixErrorKind }
#import "compiler/ir/model" as { IrSpan }
#import "core/test" as *
#import "core/result" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
fn main %impure fn void i32 \void:
    let empty unwrap_ok p::new 17
    let error unwrap_err p::finish empty IrSpan 3 4 4
    assert_eq 3 error.span.file_id
    assert_eq 4 error.span.start
    match error.kind:
        PrefixErrorKind::EmptyExpression root: assert_eq 17 root
        _: test_fail "empty"
    let pair %Vec i32:
        unwrap_ok v::new
        |> v::push 22 |> unwrap_ok
        |> v::push 33 |> unwrap_ok
    let state unwrap_ok p::new 11
    let state unwrap_ok p::push state 5 &pair IrSpan 3 0 1
    let state unwrap_ok p::push state 6 &pair IrSpan 3 2 4
    let state unwrap_ok p::leaf state 7 IrSpan 3 5 7
    let error unwrap_err p::finish state IrSpan 3 9 9
    assert_eq 3 error.span.file_id
    assert_eq 9 error.span.start
    assert_eq 9 error.span.end
    match error.kind:
        PrefixErrorKind::MissingChild slot:
            assert_eq 1 slot.index
            assert_eq 33 slot.context
            assert_eq 22 slot.parent.context
            assert_eq 6 slot.parent.operation
            assert_eq 2 slot.parent.arity
            assert_eq 2 slot.parent.span.start
            assert_eq 4 slot.parent.span.end
        _: test_fail "missing"
    let state unwrap_ok p::new 17
    let state unwrap_ok p::leaf state 9 IrSpan 3 0 1
    let error unwrap_err p::push state 8 &pair IrSpan 3 5 8
    v::free pair
    assert_eq 5 error.span.start
    assert_eq 8 error.span.end
    match error.kind:
        PrefixErrorKind::ExtraInput: unit
        _: test_fail "extra"
    0
```

## 引数の個数と入れ子の深さ

64 個の引数を持つ親を構築し、各引数を宣言順に解釈する。
さらに 4,096 段の単項式を最後の 1 語で完成させ、全段の順序を検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/syntax/prefix" as p
#import "compiler/ir/model" as { IrSpan }
#import "core/test" as *
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/option" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
fn main %impure fn void i32 \void:
    let mut children %Vec i32 unwrap_ok v::new
    let mut i 0
    while lt i 64:
        do:
            set children unwrap_ok v::push children i
            set i add i 1
    let root unwrap_ok p::new -1
    let mut state unwrap_ok p::push root 73 &children IrSpan 9 0 1
    v::free children
    set i 0
    while lt i 64:
        do:
            assert_eq i unwrap p::context &state
            set state unwrap_ok p::leaf state i IrSpan 9 add i 1 add i 2
            set i add i 1
    let tree unwrap_ok p::finish state IrSpan 9 65 65
    assert_eq 65 p::len &tree
    let last unwrap p::get &tree 64
    assert_eq 64 last.arity
    assert_eq -1 last.context
    p::free tree
    let child %Vec i32 unwrap_ok v::new
    let child unwrap_ok v::push child 12
    let mut nested unwrap_ok p::new 11
    set i 0
    while lt i 4096:
        do:
            set nested unwrap_ok p::push nested i &child IrSpan 10 i add i 1
            set i add i 1
    v::free child
    let done unwrap_ok p::leaf nested 4096 IrSpan 10 4096 4097
    assert is_none p::context &done
    let tree unwrap_ok p::finish done IrSpan 10 4097 4097
    assert_eq 4097 p::len &tree
    set i 0
    while lt i 4097:
        do:
            let node unwrap p::get &tree i
            assert_eq sub 4096 i node.operation
            assert_eq node.operation node.span.start
            set i add i 1
    p::free tree
    0
```

## ソース位置の検査と構築の中断

先頭語と入力末尾の半開区間を検査する。字句解析で中断した場合は未完成の状態を解放できる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/syntax/prefix" as p
#import "compiler/syntax/prefix" as { PrefixErrorKind }
#import "compiler/ir/model" as { IrSpan }
#import "core/test" as *
#import "core/result" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
fn main %impure fn void i32 \void:
    let state unwrap_ok p::new 1
    let error unwrap_err p::leaf state 2 IrSpan 1 5 4
    match error.kind:
        PrefixErrorKind::InvalidSpan: assert_eq 5 error.span.start
        _: test_fail "reversed"
    let state unwrap_ok p::new 1
    let state unwrap_ok p::leaf state 2 IrSpan 1 0 1
    let error unwrap_err p::finish state IrSpan -1 1 1
    match error.kind:
        PrefixErrorKind::InvalidSpan: assert_eq -1 error.span.file_id
        _: test_fail "file"
    let child %Vec i32 unwrap_ok v::new
    let child unwrap_ok v::push child 3
    let state unwrap_ok p::new 1
    let state unwrap_ok p::push state 2 &child IrSpan 1 0 1
    v::free child
    p::cancel state
    0
```
