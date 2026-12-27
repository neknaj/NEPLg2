# 共通 IR の検証と所有権

## 終端、参照順、オペランドの型と位置

検証器は先頭から検査し、最初に検出した違反の種類と位置を返す。返却命令がない場合の位置は、最後の命令の終了位置である。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "core/result" as *
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }

fn invalid %impure fn IrOp impure fn IrSpan IrError \op\span:
    let code %Vec IrInstruction unwrap_ok v::new
    let code unwrap_ok v::push code (IrInstruction (IrOp::Input 0) (IrSpan 1 0 1))
    let code unwrap_ok v::push code (IrInstruction op span)
    unwrap_err ir::verify code

fn reference %impure fn i32 unit \index:
    let failure invalid (IrOp::Return (IrValueId index)) (IrSpan 2 3 4)
    assert_eq 1 failure.index
    assert_eq 2 failure.span.file_id
    assert_eq 3 failure.span.start
    assert_eq 4 failure.span.end
    match failure.kind:
        IrErrorKind::InvalidReference id: assert_eq index id.index
        _: test_fail "reference"

fn position %impure fn IrSpan unit \span:
    let failure invalid (IrOp::Return (IrValueId 0)) span
    match failure.kind:
        IrErrorKind::InvalidSpan: unit
        _: test_fail "position"

fn main %impure fn void i32 \void:
    let empty %Vec IrInstruction unwrap_ok v::new
    let missing unwrap_err ir::verify empty
    match missing.kind:
        IrErrorKind::MissingReturn: assert_eq 0 missing.index
        _: test_fail "empty"
    let span IrSpan 7 2 6
    let end invalid (IrOp::Input 0) span
    match end.kind:
        IrErrorKind::MissingReturn:
            assert_eq 2 end.index
            assert_eq 7 end.span.file_id
            assert_eq 6 end.span.start
            assert_eq 6 end.span.end
        _: test_fail "end"
    let zero IrValueId 0
    let ret IrOp::Return zero
    let code %Vec IrInstruction unwrap_ok v::new
    let code unwrap_ok v::push code (IrInstruction (IrOp::Input 0) span)
    let code unwrap_ok v::push code (IrInstruction ret span)
    let code unwrap_ok v::push code (IrInstruction ret span)
    let early unwrap_err ir::verify code
    match early.kind:
        IrErrorKind::EarlyReturn: assert_eq 1 early.index
        _: test_fail "early"
    reference -1
    reference 1
    reference 2
    position IrSpan -1 0 0
    position IrSpan 0 -1 1
    position IrSpan 0 4 3
    let condition invalid (IrOp::Select (IrChoice zero zero zero)) span
    match condition.kind:
        IrErrorKind::ExpectedBool id: assert_eq 0 id.index
        _: test_fail "condition"
    let compare IrOp::Binary (IrBinary IrBinaryOp::Eq zero zero)
    let values %Vec IrInstruction unwrap_ok v::new
    let values unwrap_ok v::push values (IrInstruction (IrOp::Input 0) span)
    let values unwrap_ok v::push values (IrInstruction compare span)
    let values unwrap_ok v::push values (IrInstruction (IrOp::Return (IrValueId 1)) span)
    let result unwrap_err ir::verify values
    match result.kind:
        IrErrorKind::ExpectedI32 id: assert_eq 1 id.index
        _: test_fail "result"
    0
```

## 未検証の命令列を渡す操作の拒否

利用側が検証を省略して `IrFunction` を直接構築する操作を拒否する。

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.constructor_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "core/result" as *
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let unchecked IrFunction code 1
    ir::free unchecked
    0
```
