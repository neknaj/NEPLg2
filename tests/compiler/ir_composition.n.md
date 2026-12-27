# 異なる言語で定義した関数の合成

## 型番号が異なるときは明示した変換を経由する

型 7 の値を型 9 の引数に直接渡すと、呼び出し位置と値の生成位置を返す。
型 7 から型 9 への変換と、型 9 から型 7 への変換を宣言した場合だけ接続できる。
ここで使う二つの型は全てのビット列を共有し、変換は恒等関数である。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/compose" as join
#import "compiler/ir/compose" as { IrContract, ComposeErrorKind }
#import "compiler/ir/model" as { IrSpan }
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as run
#import "core/test" as *
#import "core/result" as *
fn main %impure fn void i32 \void:
    let file IrSpan 10 0 15
    let at IrSpan 3 4 9
    let call IrSpan 8 1 2
    let a IrContract 1 7 0 0 0 7
    let b IrContract 1 9 0 0 0 9
    let f unwrap_ok join::finish join::input join::start a file 0 at
    let pending join::input join::start a file 0 at
    let failed join::apply pending &f b call
    let rejected unwrap_err join::finish join::literal failed -1 123 file
    assert_eq 8 rejected.span.file_id
    assert_eq 1 rejected.span.start
    match rejected.kind:
        ComposeErrorKind::ArgumentType mismatch:
            assert_eq 0 mismatch.index
            assert_eq 9 mismatch.expected
            assert_eq 7 mismatch.actual
            assert_eq 3 mismatch.origin.file_id
            assert_eq 4 mismatch.origin.start
        _: test_fail "wrong argument type"
    let state join::input join::start a file 0 at
    let state join::apply state &f IrContract 1 7 0 0 0 9 call
    let failure unwrap_err join::finish state
    assert_eq 10 failure.span.file_id
    match failure.kind:
        ComposeErrorKind::ResultType mismatch:
            assert_eq 7 mismatch.expected
            assert_eq 9 mismatch.actual
            assert_eq 8 mismatch.origin.file_id
        _: test_fail "wrong result type"
    let outer join::input join::start a file 0 at
    let inner join::apply outer &f IrContract 1 7 0 0 0 9 call
    let inner join::apply inner &f b call
    let composed join::apply inner &f IrContract 1 9 0 0 0 7 call
    ir::free f
    let g unwrap_ok join::finish composed
    assert_eq 2 ir::len &g
    let result unwrap_ok run::evaluate &g 42
    ir::free g
    result
```

## 宣言と実引数を検査し、未使用の引数も区別する

定数を返す関数の未使用の引数についても個数と型番号を照合する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/compose" as join
#import "compiler/ir/compose" as { IrContract, ComposeErrorKind }
#import "compiler/ir/model" as { IrSpan }
#import "compiler/ir/verify" as ir
#import "core/test" as *
#import "core/result" as *
fn main %impure fn void i32 \void:
    let file IrSpan 0 0 15
    let at IrSpan 1 0 1
    let call IrSpan 2 3 8
    let outer IrContract 0 0 0 0 0 0
    let inner IrContract 2 0 1 0 0 0
    let f unwrap_ok join::finish join::literal join::start inner file 0 11 at
    let bad join::apply join::start outer file &f outer call
    let error unwrap_err join::finish bad
    match error.kind:
        ComposeErrorKind::ArityMismatch counts:
            assert_eq 2 counts.expected
            assert_eq 0 counts.actual
        _: test_fail "arity"
    let one join::literal join::start outer file 0 5 at
    let error unwrap_err join::finish join::apply one &f inner call
    match error.kind:
        ComposeErrorKind::MissingArguments counts:
            assert_eq 2 counts.expected
            assert_eq 1 counts.actual
        _: test_fail "missing"
    let a join::literal join::start outer file 0 4 at
    let b join::literal a 2 8 file
    let error unwrap_err join::finish join::apply b &f inner call
    match error.kind:
        ComposeErrorKind::ArgumentType mismatch:
            assert_eq 1 mismatch.index
            assert_eq 1 mismatch.expected
            assert_eq 2 mismatch.actual
        _: test_fail "unused argument"
    ir::free f
    0
```

## 初期状態、終了条件と不正な位置

宣言、未確定の結果、余分な値、外側の引数番号、型番号、位置を個別に検査する。
失敗を報告した後に追加操作があっても最初のエラーを保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/compose" as join
#import "compiler/ir/compose" as { IrContract, ComposeErrorKind }
#import "compiler/ir/model" as { IrSpan }
#import "core/test" as *
#import "core/result" as *
fn main %impure fn void i32 \void:
    let span IrSpan 1 0 9
    let empty IrContract 0 0 0 0 0 0
    let failure unwrap_err join::finish join::start IrContract 5 0 0 0 0 0 span
    match failure.kind:
        ComposeErrorKind::InvalidArity n: assert_eq 5 n
        _: test_fail "arity"
    let failure unwrap_err join::finish join::start IrContract 4 0 0 0 -2 0 span
    match failure.kind:
        ComposeErrorKind::InvalidDomain n: assert_eq -2 n
        _: test_fail "contract"
    let failure unwrap_err join::finish join::start IrContract 1 0 -1 42 7 0 span
    match failure.kind:
        ComposeErrorKind::UnexpectedParameter i: assert_eq 1 i
        _: test_fail "first unused parameter"
    let failure unwrap_err join::finish join::start IrContract 3 0 2 7 1 0 span
    match failure.kind:
        ComposeErrorKind::UnexpectedParameter i: assert_eq 3 i
        _: test_fail "last unused parameter"
    let failure unwrap_err join::finish join::start IrContract 0 0 0 0 0 -7 span
    match failure.kind:
        ComposeErrorKind::InvalidDomain n: assert_eq -7 n
        _: test_fail "output domain"
    let failure unwrap_err join::finish join::start empty span
    match failure.kind:
        ComposeErrorKind::ResultCount n: assert_eq 0 n
        _: test_fail "empty"
    let first join::literal join::start empty span 0 8 span
    let failure unwrap_err join::finish join::literal first 0 1 span
    match failure.kind:
        ComposeErrorKind::ResultCount n: assert_eq 2 n
        _: test_fail "extra"
    let failure unwrap_err join::finish join::input join::start empty span 0 span
    match failure.kind:
        ComposeErrorKind::InvalidInput n: assert_eq 0 n
        _: test_fail "parameter"
    let failure unwrap_err join::finish join::literal join::start empty span -1 6 span
    match failure.kind:
        ComposeErrorKind::InvalidDomain n: assert_eq -1 n
        _: test_fail "literal"
    let failure unwrap_err join::finish join::start empty IrSpan -1 0 0
    match failure.kind:
        ComposeErrorKind::InvalidSpan: unit
        _: test_fail "source"
    let failure unwrap_err join::finish join::literal join::start empty span 0 6 IrSpan 1 7 6
    match failure.kind:
        ComposeErrorKind::InvalidSpan: unit
        _: test_fail "range"
    join::cancel join::start empty span
    join::cancel join::start empty IrSpan 0 -2 0
    0
```
