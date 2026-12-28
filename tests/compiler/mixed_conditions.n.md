# 混在する言語の条件分岐

## 分岐の境界と結果の型

比較する二値の型番号を 4 と 5、両枝の結果の型番号を 6 とする。
各枝は一つの値を生成し、分岐の外側から保持した値を消費できない。
真偽にかかわらず両枝で個数と型を検査し、最初に失敗した位置を返す。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/compose" as join
#import "compiler/ir/compose" as { BranchTest, Composition, IrContract, ComposeErrorKind }
#import "compiler/ir/model" as { IrSpan }
#import "compiler/ir/verify" as ir
#import "core/test" as *
#import "core/result" as *

fn opening %impure fn Composition impure fn IrSpan Composition \state\span:
    join::literal state 4 12 span
    |> join::literal 5 12 span
    |> join::branch BranchTest::Equal IrContract 2 4 5 0 0 6 span

fn first %impure fn IrSpan Composition \span:
    opening join::start IrContract 0 0 0 0 0 6 span span

fn second %impure fn IrSpan Composition \span:
    join::otherwise join::literal first span 6 42 span span

fn main %impure fn void i32 \void:
    let file IrSpan 1 0 21
    let left IrSpan 2 3 7
    let right IrSpan 3 8 15
    let mark IrSpan 4 16 21
    let empty IrContract 0 0 0 0 0 6
    let error unwrap_err join::finish join::otherwise join::start empty file mark
    match error.kind:
        ComposeErrorKind::UnexpectedElse: assert_eq 4 error.span.file_id
        _: test_fail "else outside a branch"
    let error unwrap_err join::finish join::end_branch first left mark
    match error.kind:
        ComposeErrorKind::UnexpectedEnd: assert_eq 4 error.span.file_id
        _: test_fail "end before else"
    let error unwrap_err join::finish join::otherwise second left mark
    match error.kind:
        ComposeErrorKind::UnexpectedElse: assert_eq 4 error.span.file_id
        _: test_fail "duplicate else"
    let error unwrap_err join::finish opening second file left
    match error.kind:
        ComposeErrorKind::UnclosedBranch: assert_eq 2 error.span.file_id
        _: test_fail "innermost unclosed branch"
    let error unwrap_err join::finish join::otherwise first file IrSpan 9 5 4
    match error.kind:
        ComposeErrorKind::InvalidSpan: assert_eq 9 error.span.file_id
        _: test_fail "invalid span"
    let error unwrap_err join::finish join::otherwise first file mark
    match error.kind:
        ComposeErrorKind::ResultCount count: assert_eq 0 count
        _: test_fail "no value for the true branch"
    let extra join::literal join::literal second file 6 1 right 6 2 right
    let error unwrap_err join::finish join::end_branch extra mark
    match error.kind:
        ComposeErrorKind::ResultCount count: assert_eq 2 count
        _: test_fail "two values for the false branch"
    let bad join::otherwise join::literal first file 5 1 left mark
    let error unwrap_err join::finish join::end_branch bad right
    match error.kind:
        ComposeErrorKind::ResultType mismatch:
            assert_eq 4 error.span.file_id
            assert_eq 2 mismatch.origin.file_id
            assert_eq 6 mismatch.expected
            assert_eq 5 mismatch.actual
        _: test_fail "wrong type for the true branch"
    let bad join::end_branch join::literal second file 4 1 right mark
    let error unwrap_err join::finish bad
    match error.kind:
        ComposeErrorKind::ResultType mismatch:
            assert_eq 3 mismatch.origin.file_id
            assert_eq 6 mismatch.expected
            assert_eq 4 mismatch.actual
        _: test_fail "wrong type for the unselected branch"
    let state join::literal join::start empty file 6 1 left
    let state opening state mark
    let unary IrContract 1 6 0 0 0 6
    let identity unwrap_ok join::finish join::input join::start unary file 0 left
    let error unwrap_err join::finish join::apply state &identity unary right
    ir::free identity
    match error.kind:
        ComposeErrorKind::MissingArguments counts:
            assert_eq 1 counts.expected
            assert_eq 0 counts.actual
        _: test_fail "outer value used as an argument"
    let state join::literal join::start empty file 4 4 left
    let state opening state mark
    let state join::literal state 5 5 right
    let nested join::branch state BranchTest::Equal IrContract 2 4 5 0 0 6 mark
    let error unwrap_err join::finish nested
    match error.kind:
        ComposeErrorKind::MissingArguments counts:
            assert_eq 2 counts.expected
            assert_eq 1 counts.actual
        _: test_fail "outer value used as a condition"
    join::cancel second file
    0
```
