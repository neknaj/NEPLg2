# 検査済みの直接呼び出しの部分評価

## 実引数の既知性、分岐、同一の値を参照する乗算

入口の命令を数え、部分評価前後の結果とトラップ位置を照合する。
呼び出し先は二つの整数 a と b から a の平方と b の 2 倍の和を返す。
未知の引数は実行時に一度だけ評価し、平方を求める乗算の両辺で同じ値を参照する。
部分評価の上限は全ての呼び出しで共有する。4 命令の本体を 2 回呼ぶ場合、上限 4 で
最初の呼び出しだけを展開し、8 で両方を展開する。別の定義の検査に移っても上限を維持する。

neplg2:test
case: ir_partial_evaluation
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/module/interpreter" as { IrModuleRuntimeErrorKind }
#import "compiler/ir/interpreter/step" as { IrRuntimeErrorKind }
#import "compiler/ir/prefix/module" as prefix
#import "compiler/ir/evaluate" as pass
#import "compiler/ir/optimize" as { IrOptimization, optimize }
#import "alloc/collections/vec" as v
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn entry %fn &IrModule IrRange \program:
    let id ir::entry program
    let definition unwrap ir::definition program id.index
    definition.code

fn counts %fn &IrModule fn i32 fn i32 fn i32 fn i32 unit \program\calls\pairs\branches\shared:
    let body entry program
    let mut n 0
    let mut b 0
    let mut c 0
    let mut s 0
    let mut i 0
    while lt i body.count:
        do:
            let row unwrap ir::instruction program add body.start i
            match row.op:
                IrOp::Call _: set n add n 1
                IrOp::Binary pair:
                    set b add b 1
                    match pair.kind:
                        IrBinaryOp::Mul:
                            if eq pair.left.index pair.right.index:
                                then: set s add s 1
                                else: unit
                        _: unit
                IrOp::If _: set c add c 1
                _: unit
            set i add i 1
    assert_eq calls n
    assert_eq pairs b
    assert_eq branches c
    assert_eq shared s

fn check %impure fn str impure fn i32 impure fn i32 impure fn i32 IrModule \source\budget\x\expected:
    let original unwrap_ok prefix::parse 9 source
    assert_eq expected unwrap_ok run::evaluate &original x
    let result optimize IrOptimization::Bounded budget original
    assert_eq expected unwrap_ok run::evaluate &result x
    result

fn returned %fn &IrModule IrOp \program:
    let body entry program
    let end sub add body.start body.count 1
    let last unwrap ir::instruction program end
    match last.op:
        IrOp::Return id:
            let item unwrap ir::instruction program add body.start id.index
            item.op
        _: test_fail "終端の返却命令"

fn constant %fn &IrModule fn i32 unit \program\expected:
    match returned program:
        IrOp::Const n: assert_eq expected n
        _: test_fail "返却値の定数化"

fn component %fn &IrModule fn bool fn i32 unit \program\first\expected:
    match returned program:
        IrOp::Binary pair:
            match pair.kind:
                IrBinaryOp::Add:
                    let id if first pair.left pair.right
                    let body entry program
                    let row unwrap ir::instruction program add body.start id.index
                    match row.op:
                        IrOp::Const n: assert_eq expected n
                        _: test_fail "加算の既知の項"
                _: test_fail "加算の結果"
        _: test_fail "部分評価後に残す加算"

fn arithmetic %impure fn &IrModule impure fn i32 impure fn bool IrSpan \program\x\overflow:
    let error unwrap_err run::evaluate program x
    match error.kind:
        IrModuleRuntimeErrorKind::Runtime kind:
            match kind:
                IrRuntimeErrorKind::DivisionByZero:
                    assert_eq false overflow
                    error.span
                IrRuntimeErrorKind::Overflow:
                    assert_eq true overflow
                    error.span
                _: test_fail "算術エラーの種類"
        _: test_fail "実行時の算術エラー"

fn trap %impure fn str impure fn i32 impure fn bool IrModule \source\x\overflow:
    let original unwrap_ok prefix::parse 9 source
    let before arithmetic &original x overflow
    let result optimize IrOptimization::Standard original
    let after arithmetic &result x overflow
    assert_eq before.file_id after.file_id
    assert_eq before.start after.start
    assert_eq before.end after.end
    result

fn configuration %impure fn str impure fn IrOptimization impure fn i32 impure fn i32 unit \source\setting\calls\pairs:
    let original unwrap_ok prefix::parse 9 source
    assert_eq 42 unwrap_ok run::evaluate &original 0
    let result optimize setting original
    counts &result calls pairs 0 0
    assert_eq 42 unwrap_ok run::evaluate &result 0
    ir::free result

fn limits %impure fn void unit \void:
    let computed "module 0 1 2 sig pure 1 i32 i32 def 0 def 0 body return call 1 1 add i32 40 i32 1 body return add arg 0 i32 1"
    configuration computed IrOptimization::Disabled 1 1
    configuration computed IrOptimization::Bounded 0 1 0
    configuration computed IrOptimization::Standard 0 0
    let twice "module 0 1 2 sig pure 1 i32 i32 def 0 def 0 body return add call 1 1 i32 10 call 1 1 i32 30 body return add arg 0 i32 1"
    configuration twice IrOptimization::Bounded 3 2 1
    configuration twice IrOptimization::Bounded 4 1 1
    configuration twice IrOptimization::Bounded 7 1 1
    configuration twice IrOptimization::Bounded 8 0 0
    let functions "module 1 1 3 sig pure 1 i32 i32 def 0 def 0 def 0 body return call 2 1 i32 0 body return call 2 1 i32 41 body return add arg 0 i32 1"
    configuration functions IrOptimization::Bounded 4 1 0
    configuration functions IrOptimization::Bounded 8 0 0
    let skipped "module 0 1 3 sig pure 1 i32 i32 def 0 def 0 def 0 body return add call 1 1 i32 30 call 2 1 i32 10 body return call 2 1 arg 0 body return add arg 0 i32 1"
    configuration skipped IrOptimization::Bounded 4 2 1
    configuration skipped IrOptimization::Bounded 7 1 1
    let effect "module 0 1 2 sig impure 1 i32 i32 def 0 def 0 body return call 1 1 i32 41 body return add arg 0 i32 1"
    configuration effect IrOptimization::Standard 1 0

fn main %impure fn void i32 \void:
    limits
    let left check "module 0 2 2 sig pure 1 i32 i32 sig pure 2 i32 i32 i32 def 0 def 1 body return call 1 2 i32 3 arg 0 body return add mul arg 0 arg 0 mul arg 1 i32 2" 128 4 17
    counts &left 0 2 0 0
    component &left true 9
    ir::free left
    let right check "module 1 2 2 sig pure 1 i32 i32 sig pure 2 i32 i32 i32 def 1 def 0 body return add mul arg 0 arg 0 mul arg 1 i32 2 body return call 0 2 arg 0 i32 4" 128 3 17
    counts &right 0 2 0 1
    component &right false 8
    ir::free right
    let source "module 0 2 2 sig pure 1 i32 i32 sig pure 2 i32 i32 i32 def 0 def 1 body return call 1 2 i32 3 i32 4 body return add mul arg 0 arg 0 mul arg 1 i32 2"
    let all check source 128 42 17
    counts &all 0 0 0 0
    constant &all 17
    ir::free all
    let limited check source 1 42 17
    counts &limited 1 0 0 0
    ir::free limited
    let original unwrap_ok prefix::parse 9 "module 0 1 2 sig pure 2 i32 i32 i32 def 0 def 0 body return call 1 2 arg 0 arg 1 body return add mul arg 0 arg 0 mul arg 1 i32 2"
    let inputs unwrap_ok v::filled 2 3
    v::replace &inputs 1 4
    assert_eq 17 unwrap_ok run::evaluate &original &inputs
    let unknown pass::evaluate original 128
    assert_eq 17 unwrap_ok run::evaluate &unknown &inputs
    counts &unknown 1 0 0 0
    v::free inputs
    ir::free unknown
    let shared check "module 0 2 3 sig impure 1 i32 i32 sig pure 2 i32 i32 i32 def 0 def 1 def 0 body return call 1 2 call 2 1 i32 3 i32 4 body return add mul arg 0 arg 0 mul arg 1 i32 2 body return arg 0" 128 42 17
    counts &shared 1 2 0 1
    assert_eq 1 ir::argument_count &shared
    ir::free shared
    let off check "module 0 2 2 sig pure 1 i32 i32 sig pure 2 bool i32 i32 def 0 def 1 body return call 1 2 false i32 0 body return if arg 0 yield div_s i32 12 arg 1 yield i32 0" 128 42 0
    counts &off 0 0 0 0
    constant &off 0
    ir::free off
    let on check "module 0 2 2 sig pure 1 i32 i32 sig pure 2 bool i32 i32 def 0 def 1 body return call 1 2 true i32 3 body return if arg 0 yield div_s i32 12 arg 1 yield i32 0" 128 42 4
    counts &on 0 0 0 0
    constant &on 4
    ir::free on
    let delayed trap "module 0 2 2 sig pure 1 bool i32 sig pure 2 bool i32 i32 def 0 def 1 body return call 1 2 arg 0 i32 0 body return if arg 0 yield div_s i32 12 arg 1 yield i32 0" 1 false
    counts &delayed 0 1 1 0
    assert_eq 0 unwrap_ok run::evaluate &delayed 0
    ir::free delayed
    let strict trap "module 0 2 2 sig pure 1 i32 i32 sig pure 2 i32 i32 i32 def 0 def 1 body return call 1 2 i32 7 div_s i32 1 arg 0 body return arg 0" 0 false
    counts &strict 0 1 0 0
    ir::free strict
    let eager trap "module 0 2 2 sig pure 1 i32 i32 sig pure 2 bool i32 i32 def 0 def 1 body return call 1 2 true i32 0 body return select arg 0 i32 7 div_s i32 1 arg 1" 0 false
    counts &eager 0 1 0 0
    ir::free eager
    let overflow trap "module 0 1 2 sig pure 1 i32 i32 def 0 def 0 body return call 1 1 i32 -1 body return div_s i32 -2147483648 arg 0" 0 true
    counts &overflow 0 1 0 0
    ir::free overflow
    let wrapped check "module 0 1 2 sig pure 1 i32 i32 def 0 def 0 body return call 1 1 i32 2147483647 body return add arg 0 i32 1" 128 0 -2147483648
    constant &wrapped -2147483648
    ir::free wrapped
    let remainder check "module 0 1 2 sig pure 1 i32 i32 def 0 def 0 body return call 1 1 i32 -1 body return rem_s i32 -2147483648 arg 0" 128 0 0
    constant &remainder 0
    ir::free remainder
    let nested check "module 0 2 2 sig pure 1 i32 i32 sig pure 2 bool i32 i32 def 0 def 1 body return if lt_s arg 0 i32 0 yield call 1 2 true arg 0 yield i32 8 body return if arg 0 yield if eq arg 1 i32 -1 yield i32 3 yield arg 1 yield div_s i32 1 i32 0" 128 -1 3
    counts &nested 0 2 2 0
    assert_eq -3 unwrap_ok run::evaluate &nested -3
    assert_eq 8 unwrap_ok run::evaluate &nested 2
    ir::free nested
    let indirect check "module 0 1 3 sig pure 1 i32 i32 def 0 def 0 def 0 body return call_indirect 0 1 function 2 call 1 1 i32 6 body return mul arg 0 i32 7 body return arg 0" 128 0 42
    counts &indirect 1 0 0 0
    ir::free indirect
    let recursive check "module 0 1 2 sig pure 1 i32 i32 def 0 def 0 body return call 1 1 i32 2 body return if eq arg 0 i32 0 yield i32 42 yield call 1 1 sub arg 0 i32 1" 128 0 42
    counts &recursive 1 0 0 0
    ir::free recursive
    0
```
