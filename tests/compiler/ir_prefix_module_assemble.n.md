# 前置順の語から構築するモジュール

## 入れ子の呼び出しと分岐

定義 1 を入口にする。真の枝では引数のない定義 0 が返す 40 に定義 3 で 1 を加え、さらに定義 2 で 1 を加える。偽の枝のゼロ除算は実行しない。

外側の定義 2 の実引数は局所値 3 と 4、内側の定義 3 の実引数は局所値 2 である。命令列での物理的な先頭位置、分岐先、定義に対応する署名、元のソース位置も検査する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/prefix/types" as *
#import "compiler/ir/prefix/module/types" as *
#import "compiler/ir/prefix/module/storage" as storage
#import "compiler/ir/prefix/module/assemble" as assemble
#import "alloc/collections/vec" as v
#import "core/math/i32/arith" as *
#import "core/result" as *
#import "core/test" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module/interpreter" as run
#import "alloc/collections/vec" as { Vec }
#import "core/option" as *

fn word %impure fn &ModuleInput impure fn i32 impure fn ModuleOp unit \input\index\op:
    let span IrSpan 3 add 100 index add 101 index
    let at IrSpan 0 index add index 1
    v::replace storage::words input index ModuleWord op span at

fn declare %impure fn &ModuleInput impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit \input\index\signature\start\count:
    let span IrSpan 3 index add index 1
    let end add start count
    let body PrefixBody IrSignatureId signature IrRange start count span IrSpan 0 end end
    v::replace storage::definitions input index body

fn main %impure fn void i32 \void:
    let input unwrap_ok storage::allocate ModuleCounts 3 3 4 22 IrFunctionId 1 IrSpan 3 0 1
    v::replace storage::signatures &input 0 IrFunctionType IrRange 0 0 IrType::I32 true
    v::replace storage::signatures &input 1 IrFunctionType IrRange 0 2 IrType::I32 true
    v::replace storage::signatures &input 2 IrFunctionType IrRange 2 1 IrType::I32 true
    declare &input 0 0 0 2
    declare &input 1 0 2 12
    declare &input 2 1 14 4
    declare &input 3 2 18 4
    word &input 0 ModuleOp::Common PrefixOp::Return
    word &input 1 ModuleOp::Common PrefixOp::I32 40
    word &input 2 ModuleOp::Common PrefixOp::Return
    word &input 3 ModuleOp::Common PrefixOp::If
    word &input 4 ModuleOp::Bool true
    word &input 5 ModuleOp::Common PrefixOp::Yield
    word &input 6 ModuleOp::Call DirectCall IrFunctionId 2 2
    word &input 7 ModuleOp::Call DirectCall IrFunctionId 3 1
    word &input 8 ModuleOp::Call DirectCall IrFunctionId 0 0
    word &input 9 ModuleOp::Common PrefixOp::I32 1
    word &input 10 ModuleOp::Common PrefixOp::Yield
    word &input 11 ModuleOp::Common PrefixOp::Binary IrBinaryOp::DivS
    word &input 12 ModuleOp::Common PrefixOp::I32 1
    word &input 13 ModuleOp::Common PrefixOp::I32 0
    word &input 14 ModuleOp::Common PrefixOp::Return
    word &input 15 ModuleOp::Common PrefixOp::Binary IrBinaryOp::Add
    word &input 16 ModuleOp::Common PrefixOp::Arg 0
    word &input 17 ModuleOp::Common PrefixOp::Arg 1
    word &input 18 ModuleOp::Common PrefixOp::Return
    word &input 19 ModuleOp::Common PrefixOp::Binary IrBinaryOp::Add
    word &input 20 ModuleOp::Common PrefixOp::Arg 0
    word &input 21 ModuleOp::Common PrefixOp::I32 1
    let program unwrap_ok assemble::lower input
    let entry unwrap ir::definition &program 1
    assert_eq 2 entry.code.start
    assert_eq 12 entry.code.count
    let condition unwrap ir::instruction &program 3
    match condition.op:
        IrOp::If branch:
            assert_eq 6 branch.otherwise
            assert_eq 10 branch.merge
        _: test_fail "分岐の位置"
    let outer unwrap ir::instruction &program 7
    assert_eq 3 outer.span.file_id
    assert_eq 106 outer.span.start
    match outer.op:
        IrOp::Call call:
            assert_eq 1 call.signature.index
            assert_eq 0 call.arguments.start
            assert_eq 2 call.arguments.count
            match call.target:
                IrCallee::Direct id: assert_eq 2 id.index
                _: test_fail "直接呼び出しの定義"
        _: test_fail "呼び出しの位置"
    assert_eq 3 ir::argument_count &program
    let first unwrap ir::argument &program 0
    let second unwrap ir::argument &program 1
    let inner unwrap ir::argument &program 2
    assert_eq 3 first.index
    assert_eq 4 second.index
    assert_eq 2 inner.index
    let inputs %Vec i32 v::empty
    let value unwrap_ok run::evaluate &program &inputs
    v::free inputs
    ir::free program
    value
```

## 宣言の誤り、呼び出し側の位置、本体ごとの束縛

定義 0 で束縛した値を未使用の定義 1 から参照することはできない。前置式の構文エラーは語の読み取り位置、呼び出しの検証エラーはソース位置と局所命令番号を示す。巨大な引数個数だけを指定した場合は、本体終端で引数の不足を検出する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/prefix/types" as *
#import "compiler/ir/prefix/module/types" as *
#import "compiler/ir/prefix/module/storage" as storage
#import "compiler/ir/prefix/module/assemble" as assemble
#import "alloc/collections/vec" as v
#import "core/math/i32/arith" as *
#import "core/result" as *
#import "core/test" as *

fn word %impure fn &ModuleInput impure fn i32 impure fn ModuleOp unit \input\index\op:
    let span IrSpan 3 add 100 index add 101 index
    let at IrSpan 0 index add index 1
    v::replace storage::words input index ModuleWord op span at

fn sample %impure fn i32 impure fn i32 impure fn i32 ModuleInput \entry\target\count:
    let input unwrap_ok storage::allocate ModuleCounts 0 1 2 8 IrFunctionId entry IrSpan 4 9 10
    let first PrefixBody IrSignatureId 0 IrRange 0 4 IrSpan 3 0 1 IrSpan 0 4 4
    let last PrefixBody IrSignatureId 0 IrRange 4 4 IrSpan 3 2 3 IrSpan 0 8 8
    v::replace storage::definitions &input 0 first
    v::replace storage::definitions &input 1 last
    word &input 0 ModuleOp::Common PrefixOp::Bind 0
    word &input 1 ModuleOp::Common PrefixOp::I32 7
    word &input 2 ModuleOp::Common PrefixOp::Return
    word &input 3 ModuleOp::Common PrefixOp::Use 0
    word &input 4 ModuleOp::Common PrefixOp::Return
    word &input 5 ModuleOp::Call DirectCall IrFunctionId target count
    word &input 6 ModuleOp::Common PrefixOp::I32 8
    word &input 7 ModuleOp::Common PrefixOp::I32 9
    input

fn main %impure fn void i32 \void:
    match unwrap_err assemble::lower sample 0 2 2:
        PrefixModuleError::Verification detail:
            assert_eq 1 detail.function.index
            assert_eq 2 detail.index
            assert_eq 3 detail.span.file_id
            assert_eq 105 detail.span.start
            match detail.kind:
                IrModuleErrorKind::UnknownFunction id: assert_eq 2 id.index
                _: test_fail "未定義の呼び出し先"
        _: test_fail "定義番号の検査"
    match unwrap_err assemble::lower sample 0 0 2:
        PrefixModuleError::Verification detail:
            assert_eq 1 detail.function.index
            assert_eq 2 detail.index
            assert_eq 105 detail.span.start
            match detail.kind:
                IrModuleErrorKind::ArgumentCount n: assert_eq 2 n
                _: test_fail "署名に対する引数の過剰"
        _: test_fail "実引数の検査"
    let stale sample 0 0 2
    word &stale 7 ModuleOp::Common PrefixOp::Use 0
    match unwrap_err assemble::lower stale:
        PrefixModuleError::Prefix reason:
            match reason:
                PrefixIrError::InvalidReference at:
                    assert_eq 0 at.file_id
                    assert_eq 7 at.start
                _: test_fail "別の関数の束縛"
        _: test_fail "束縛の有効範囲"
    match unwrap_err assemble::lower sample 0 0 2147483647:
        PrefixModuleError::Prefix reason:
            match reason:
                PrefixIrError::Truncated at:
                    assert_eq 8 at.start
                    assert_eq 8 at.end
                _: test_fail "引数の不足"
        _: test_fail "確保前の個数検査"
    match unwrap_err assemble::lower sample 2 0 2:
        PrefixModuleError::Verification detail:
            assert_eq 4 detail.span.file_id
            assert_eq 9 detail.span.start
            match detail.kind:
                IrModuleErrorKind::InvalidEntry id: assert_eq 2 id.index
                _: test_fail "公開定義の位置"
        _: test_fail "公開定義番号の検査"
    0
```
