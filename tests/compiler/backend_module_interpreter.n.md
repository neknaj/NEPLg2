# 検証済みのモジュールを実行する

各例は共通 IR の表を組み立て、`compiler/ir/module` の `verify` で型と参照範囲を検査する。参照実行器は検証結果を借用し、同じモジュールを繰り返し評価できる。命令番号とソースの位置を照合するため、この文書では各命令に 1 バイトずつ異なる範囲を割り当てる。

## 関数の返却、直接呼び出し、間接呼び出し

entry は真偽値と整数を受け取る。まず `choose` が関数を選び、次に `apply` がその関数を呼び出す。選択するのは 1 を足す関数と 1 を引く関数である。関数の番号と引数の値は、呼び出しをまたいで保持する。

このプログラムは 18 命令で終了する。真の節に入った場合、`Else` は合流後に進む。偽の節に入った場合、`End` は合流値を決める。命令数の上限を 17 とした場合には entry の `Return`、深さの上限を 2 とした場合には `apply` 内の間接呼び出しで停止する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/module/interpreter" as { IrExecutionLimits, IrModuleRuntimeErrorKind }
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *
#import "core/option" as *

fn call %fn i32 fn i32 fn i32 fn i32 IrOp \target\signature\start\count:
    let function IrCallee::Direct IrFunctionId target
    IrOp::Call IrCall function IrSignatureId signature IrRange start count

fn binary %fn IrBinaryOp fn i32 fn i32 IrOp \op\left\right:
    IrOp::Binary IrBinary op IrValueId left IrValueId right

fn instruction %fn i32 IrInstruction \i:
    let op match i:
        // run は choose の返却値と実引数を apply に渡す。
        0: IrOp::Input 0
        1: IrOp::Input 1
        2: call 3 1 0 1
        3: call 4 2 1 2
        4: IrOp::Return IrValueId 3
        // 一つ大きな整数を返す。
        5: IrOp::Input 0
        6: IrOp::Const 1
        7: binary IrBinaryOp::Add 0 1
        8: IrOp::Return IrValueId 2
        // 一つ小さな整数を返す。
        9: IrOp::Input 0
        10: IrOp::Const 1
        11: binary IrBinaryOp::Sub 0 1
        12: IrOp::Return IrValueId 2
        // choose は条件に応じて二つの関数値の一方を返す。
        13: IrOp::Input 0
        14: IrOp::If IrBranch IrValueId 0 3 5
        15: IrOp::Function IrFunctionId 1
        16: IrOp::Else IrElse IrValueId 2 5
        17: IrOp::Function IrFunctionId 2
        18: IrOp::End IrValueId 4
        19: IrOp::Return IrValueId 5
        // apply は仮引数の関数値を介して呼び出す。
        20: IrOp::Input 0
        21: IrOp::Input 1
        22: IrOp::Call IrCall IrCallee::Indirect IrValueId 0 IrSignatureId 0 IrRange 3 1
        23: IrOp::Return IrValueId 2
        _:
            #intrinsic "unreachable"
    IrInstruction op IrSpan 7 i add i 1

fn program %impure fn void IrModule \void:
    let parameters unwrap_ok v::filled 6 IrType::I32
    v::replace &parameters 1 IrType::Bool
    v::replace &parameters 2 IrType::Function IrSignatureId 0
    v::replace &parameters 4 IrType::Bool

    let signatures unwrap_ok v::filled 4 IrFunctionType IrRange 0 1 IrType::I32 true
    v::replace &signatures 1 IrFunctionType IrRange 1 1 IrType::Function IrSignatureId 0 true
    v::replace &signatures 2 IrFunctionType IrRange 2 2 IrType::I32 true
    v::replace &signatures 3 IrFunctionType IrRange 4 2 IrType::I32 true

    let definitions unwrap_ok v::filled 5 IrDefinition IrSignatureId 3 IrRange 0 5 IrSpan 7 0 5
    v::replace &definitions 1 IrDefinition IrSignatureId 0 IrRange 5 4 IrSpan 7 5 9
    v::replace &definitions 2 IrDefinition IrSignatureId 0 IrRange 9 4 IrSpan 7 9 13
    v::replace &definitions 3 IrDefinition IrSignatureId 1 IrRange 13 7 IrSpan 7 13 20
    v::replace &definitions 4 IrDefinition IrSignatureId 2 IrRange 20 4 IrSpan 7 20 24

    let arguments unwrap_ok v::filled 4 IrValueId 1
    v::replace &arguments 0 IrValueId 0
    v::replace &arguments 1 IrValueId 2

    let code unwrap_ok v::filled 24 instruction 0
    let mut i 1
    while lt i v::len &code:
        do:
            v::replace &code i instruction i
            set i add i 1
    unwrap_ok ir::verify parameters signatures definitions code arguments IrFunctionId 0

fn invalid %impure fn &IrModule impure fn &Vec i32 unit \module\inputs:
    let failure unwrap_err run::evaluate module inputs
    assert_eq 0 failure.function.index
    assert_eq 0 failure.index
    match failure.kind:
        IrModuleRuntimeErrorKind::InvalidBoolean index: assert_eq 0 index
        _: test_fail "bool"

fn main %impure fn void i32 \void:
    let module program
    let inputs unwrap_ok v::filled 2 41
    v::replace &inputs 0 -1
    invalid &module &inputs
    v::replace &inputs 0 2
    invalid &module &inputs
    v::replace &inputs 0 0
    assert_eq 40 unwrap_ok run::evaluate &module &inputs
    v::replace &inputs 0 1
    let exact IrExecutionLimits 3 18
    assert_eq 42 unwrap_ok run::evaluate &module exact &inputs
    let time unwrap_err run::evaluate &module IrExecutionLimits 3 17 &inputs
    match time.kind:
        IrModuleRuntimeErrorKind::StepLimit count:
            assert_eq 17 count
            assert_eq 0 time.function.index
            assert_eq 4 time.index
            assert_eq 4 time.span.start
        _: test_fail "steps"
    let depth unwrap_err run::evaluate &module IrExecutionLimits 2 18 &inputs
    match depth.kind:
        IrModuleRuntimeErrorKind::DepthLimit count:
            assert_eq 2 count
            assert_eq 4 depth.function.index
            assert_eq 2 depth.index
            assert_eq 22 depth.span.start
        _: test_fail "depth"
    let invalid_count unwrap_err run::evaluate &module 41
    match invalid_count.kind:
        IrModuleRuntimeErrorKind::Runtime kind:
            match kind:
                IrRuntimeErrorKind::ArgumentCount count:
                    assert_eq 2 count.expected
                    assert_eq 1 count.actual
                _: test_fail "arity"
        _: test_fail "entry"
    let value unwrap_ok run::evaluate &module &inputs
    v::free inputs
    ir::free module
    value
```

## 関数を返す関数を引数に取る

署名 0 は整数を受け取って 1 を加える関数、署名 1 は真偽値を受け取って署名 0 の関数を返す関数である。
署名 2 の関数は署名 1 の関数を受け取り、真偽値と整数を順に渡して二度の間接呼び出しを行う。
署名 3 は真偽値と整数を同時に受け取る。署名 1 を要求する位置に署名 3 の関数を渡すと、呼び出し位置で型の相違が検出される。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "alloc/collections/vec" as v
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *

fn instruction %fn i32 fn i32 IrInstruction \i\callback:
    let op match i:
        0: IrOp::Function IrFunctionId callback
        1: IrOp::Call IrCall IrCallee::Direct IrFunctionId 3 IrSignatureId 2 IrRange 0 1
        2: IrOp::Input 0
        3: IrOp::Binary IrBinary IrBinaryOp::Add IrValueId 1 IrValueId 2
        4: IrOp::Return IrValueId 3
        5: IrOp::Input 0
        6: IrOp::Const 1
        7: IrOp::Binary IrBinary IrBinaryOp::Add IrValueId 0 IrValueId 1
        8: IrOp::Return IrValueId 2
        9: IrOp::Function IrFunctionId 1
        10: IrOp::Return IrValueId 0
        11: IrOp::Input 0
        12: IrOp::Bool true
        13: IrOp::Call IrCall IrCallee::Indirect IrValueId 0 IrSignatureId 1 IrRange 1 1
        14: IrOp::Const 41
        15: IrOp::Call IrCall IrCallee::Indirect IrValueId 2 IrSignatureId 0 IrRange 2 1
        16: IrOp::Return IrValueId 4
        17: IrOp::Input 1
        18: IrOp::Return IrValueId 0
        _: test_fail "unexpected instruction index"
    IrInstruction op IrSpan 7 i add i 1

fn program %impure fn i32 Result IrModule IrModuleError \callback:
    let parameters unwrap_ok v::filled 5 IrType::I32
    v::replace &parameters 1 IrType::Bool
    v::replace &parameters 2 IrType::Function IrSignatureId 1
    v::replace &parameters 3 IrType::Bool
    let signatures unwrap_ok v::filled 4 IrFunctionType IrRange 0 1 IrType::I32 true
    v::replace &signatures 1 IrFunctionType IrRange 1 1 IrType::Function IrSignatureId 0 true
    v::replace &signatures 2 IrFunctionType IrRange 2 1 IrType::I32 true
    v::replace &signatures 3 IrFunctionType IrRange 3 2 IrType::I32 true
    let definitions unwrap_ok v::filled 5 IrDefinition IrSignatureId 0 IrRange 0 5 IrSpan 7 0 5
    v::replace &definitions 1 IrDefinition IrSignatureId 0 IrRange 5 4 IrSpan 7 5 9
    v::replace &definitions 2 IrDefinition IrSignatureId 1 IrRange 9 2 IrSpan 7 9 11
    v::replace &definitions 3 IrDefinition IrSignatureId 2 IrRange 11 6 IrSpan 7 11 17
    v::replace &definitions 4 IrDefinition IrSignatureId 3 IrRange 17 2 IrSpan 7 17 19
    let arguments unwrap_ok v::filled 3 IrValueId 0
    v::replace &arguments 1 IrValueId 1
    v::replace &arguments 2 IrValueId 3
    let code unwrap_ok v::filled 19 instruction 0 callback
    let mut i 1
    while lt i v::len &code:
        do:
            v::replace &code i instruction i callback
            set i add i 1
    ir::verify parameters signatures definitions code arguments IrFunctionId 0

fn signature_index %fn IrType i32 \ty:
    match ty:
        IrType::Function id: id.index
        _: test_fail "expected a function"

fn main %impure fn void i32 \void:
    match program 4:
        Result::Ok invalid:
            ir::free invalid
            test_fail "a two-argument function cannot replace a function that returns a function"
        Result::Err failure:
            assert_eq 0 failure.function.index
            assert_eq 1 failure.index
            assert_eq 1 failure.span.start
            match failure.kind:
                IrModuleErrorKind::TypeMismatch detail:
                    assert_eq 0 detail.operand.index
                    assert_eq 1 signature_index detail.expected
                    assert_eq 3 signature_index detail.actual
                _: test_fail "expected a signature type mismatch"
    let valid unwrap_ok program 2
    assert_eq 41 unwrap_ok run::evaluate &valid -1
    let result unwrap_ok run::evaluate &valid 0
    ir::free valid
    result
```

## 再帰から戻るときの値の保持

正の整数 n に対して 1 から n までの総和を求める。再帰から戻った後で呼び出し元の引数を加算するため、値の保存と復元も検査できる。n が 1023 の場合は 1024 段で終了する。n が 1024 の場合は 1025 段目に入る前に、呼び出し命令の位置を報告する。

neplg2:test
ret: 45
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/module/interpreter" as { IrExecutionLimits, IrModuleRuntimeErrorKind }
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *
#import "core/option" as *

fn call %fn i32 fn i32 fn i32 fn i32 IrOp \target\signature\start\count:
    let function IrCallee::Direct IrFunctionId target
    IrOp::Call IrCall function IrSignatureId signature IrRange start count

fn binary %fn IrBinaryOp fn i32 fn i32 IrOp \op\left\right:
    IrOp::Binary IrBinary op IrValueId left IrValueId right

fn instruction %fn i32 IrInstruction \i:
    let op match i:
        // 和を構成する。正の値の場合にだけ一つ小さな引数で自身を呼び出す。
        0: IrOp::Input 0
        1: IrOp::Const 1
        2: binary IrBinaryOp::LtS 0 1
        3: IrOp::If IrBranch IrValueId 2 5 9
        4: IrOp::Const 0
        5: IrOp::Else IrElse IrValueId 4 9
        6: binary IrBinaryOp::Sub 0 1
        7: call 0 0 0 1
        8: binary IrBinaryOp::Add 0 7
        9: IrOp::End IrValueId 8
        10: IrOp::Return IrValueId 9
        _:
            #intrinsic "unreachable"
    IrInstruction op IrSpan 7 i add i 1

fn program %impure fn void IrModule \void:
    let parameters unwrap_ok v::filled 1 IrType::I32

    let signatures unwrap_ok v::filled 1 IrFunctionType IrRange 0 1 IrType::I32 true

    let definitions unwrap_ok v::filled 1 IrDefinition IrSignatureId 0 IrRange 0 11 IrSpan 7 0 11

    let arguments unwrap_ok v::filled 1 IrValueId 6

    let code unwrap_ok v::filled 11 instruction 0
    let mut i 1
    while lt i v::len &code:
        do:
            v::replace &code i instruction i
            set i add i 1
    unwrap_ok ir::verify parameters signatures definitions code arguments IrFunctionId 0

fn main %impure fn void i32 \void:
    let module program
    let inputs unwrap_ok v::filled 1 1023
    let limits IrExecutionLimits 1024 10000
    assert_eq 523776 unwrap_ok run::evaluate &module limits &inputs
    v::replace &inputs 0 1024
    let failure unwrap_err run::evaluate &module limits &inputs
    match failure.kind:
        IrModuleRuntimeErrorKind::DepthLimit n:
            assert_eq 1024 n
            assert_eq 0 failure.function.index
            assert_eq 7 failure.index
            assert_eq 7 failure.span.file_id
            assert_eq 7 failure.span.start
        _: test_fail "recursive call"
    v::free inputs
    let result unwrap_ok run::evaluate &module 9
    ir::free module
    result
```

## 終了条件のない相互再帰

実引数を持たない二つの関数が互いを呼び出す。負または 0 の上限で開始した場合、entry の先頭が診断対象になる。正の上限を指定した場合は、次に実行しようとした関数と命令の位置を報告する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/module/interpreter" as { IrExecutionLimits, IrModuleRuntimeErrorKind }
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *
#import "core/option" as *

fn call %fn i32 fn i32 fn i32 fn i32 IrOp \target\signature\start\count:
    let function IrCallee::Direct IrFunctionId target
    IrOp::Call IrCall function IrSignatureId signature IrRange start count


fn instruction %fn i32 IrInstruction \i:
    let op match i:
        // 引数を取らず、終了条件を持たない相互再帰である。
        0: call 1 0 0 0
        1: IrOp::Return IrValueId 0
        // 再び最初の関数を呼ぶ。
        2: call 0 0 0 0
        3: IrOp::Return IrValueId 0
        _:
            #intrinsic "unreachable"
    IrInstruction op IrSpan 7 i add i 1

fn program %impure fn void IrModule \void:
    let parameters %Vec IrType v::empty
    let signatures unwrap_ok v::filled 1 IrFunctionType IrRange 0 0 IrType::Bool true

    let definitions unwrap_ok v::filled 2 IrDefinition IrSignatureId 0 IrRange 0 2 IrSpan 7 0 2
    v::replace &definitions 1 IrDefinition IrSignatureId 0 IrRange 2 2 IrSpan 7 2 4

    let arguments %Vec IrValueId v::empty
    let code unwrap_ok v::filled 4 instruction 0
    let mut i 1
    while lt i v::len &code:
        do:
            v::replace &code i instruction i
            set i add i 1
    unwrap_ok ir::verify parameters signatures definitions code arguments IrFunctionId 0

fn limits %impure fn &IrModule impure fn &Vec i32 impure fn i32 impure fn i32 impure fn i32 unit \module\inputs\depth\steps\expected:
    let failure unwrap_err run::evaluate module IrExecutionLimits depth steps inputs
    assert_eq expected failure.function.index
    assert_eq 0 failure.index
    assert_eq mul 2 expected failure.span.start
    match failure.kind:
        IrModuleRuntimeErrorKind::DepthLimit value:
            assert_eq depth value
            assert lt depth steps
        IrModuleRuntimeErrorKind::StepLimit value:
            assert_eq steps value
            assert gt depth steps
        _: test_fail "limit"

fn main %impure fn void i32 \void:
    let module program
    let inputs %Vec i32 v::empty
    limits &module &inputs 0 5 0
    limits &module &inputs 2 0 0
    limits &module &inputs -1 10 0
    limits &module &inputs 10 -1 0
    limits &module &inputs 18 9 1
    limits &module &inputs 4096 8192 1
    let failure unwrap_err run::evaluate &module &inputs
    match failure.kind:
        IrModuleRuntimeErrorKind::DepthLimit value: assert_eq 256 value
        _: test_fail "default depth"
    v::free inputs
    ir::free module
    0
```

## 関数値の選択と算術トラップ

真偽値の定数を条件とする `Select` で関数を選ぶ。符号付き 32 ビット整数の最小値を 0 または -1 で割ると、呼び出し先の除算命令を指す診断を返す。失敗した後も同じモジュールを使用できる。

neplg2:test
ret: 1073741824
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/module/interpreter" as { IrExecutionLimits, IrModuleRuntimeErrorKind }
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *
#import "core/option" as *

fn call %fn i32 fn i32 fn i32 fn i32 IrOp \target\signature\start\count:
    let function IrCallee::Direct IrFunctionId target
    IrOp::Call IrCall function IrSignatureId signature IrRange start count

fn binary %fn IrBinaryOp fn i32 fn i32 IrOp \op\left\right:
    IrOp::Binary IrBinary op IrValueId left IrValueId right

fn instruction %fn i32 IrInstruction \i:
    let op match i:
        // 真偽値の定数に従って、呼び出す関数を選ぶ。
        0: IrOp::Input 0
        1: IrOp::Bool true
        2: IrOp::Function IrFunctionId 1
        3: IrOp::Function IrFunctionId 2
        4: IrOp::Select IrChoice IrValueId 1 IrValueId 2 IrValueId 3
        5: IrOp::Call IrCall IrCallee::Indirect IrValueId 4 IrSignatureId 0 IrRange 0 1
        6: IrOp::Return IrValueId 5
        // ゼロ除算とオーバーフローは呼び出された関数で起きる。
        7: IrOp::Const -2147483648
        8: IrOp::Input 0
        9: binary IrBinaryOp::DivS 0 1
        10: IrOp::Return IrValueId 2
        // 選ばれなかった関数には到達しない。
        11: IrOp::Const 42
        12: IrOp::Return IrValueId 0
        _:
            #intrinsic "unreachable"
    IrInstruction op IrSpan 7 i add i 1

fn program %impure fn void IrModule \void:
    let parameters unwrap_ok v::filled 1 IrType::I32

    let signatures unwrap_ok v::filled 1 IrFunctionType IrRange 0 1 IrType::I32 true

    let definitions unwrap_ok v::filled 3 IrDefinition IrSignatureId 0 IrRange 0 7 IrSpan 7 0 7
    v::replace &definitions 1 IrDefinition IrSignatureId 0 IrRange 7 4 IrSpan 7 7 11
    v::replace &definitions 2 IrDefinition IrSignatureId 0 IrRange 11 2 IrSpan 7 11 13

    let arguments unwrap_ok v::filled 1 IrValueId 0

    let code unwrap_ok v::filled 13 instruction 0
    let mut i 1
    while lt i v::len &code:
        do:
            v::replace &code i instruction i
            set i add i 1
    unwrap_ok ir::verify parameters signatures definitions code arguments IrFunctionId 0

fn trap %impure fn &IrModule impure fn i32 unit \module\input:
    let failure unwrap_err run::evaluate module input
    assert_eq 1 failure.function.index
    assert_eq 2 failure.index
    assert_eq 9 failure.span.start
    assert_eq 10 failure.span.end
    match failure.kind:
        IrModuleRuntimeErrorKind::Runtime reason:
            match reason:
                IrRuntimeErrorKind::DivisionByZero: assert_eq 0 input
                IrRuntimeErrorKind::Overflow: assert_eq -1 input
                _: test_fail "runtime"
        _: test_fail "trap"

fn main %impure fn void i32 \void:
    let module program
    trap &module 0
    trap &module -1
    let result unwrap_ok run::evaluate &module -2
    ir::free module
    result
```

## 実引数の順序と真偽値の返却

引数を五つ持つ entry から、二つの引数を持つ関数を二度呼ぶ。一回目と二回目で実引数の順番を逆にし、二つの戻り値を符号付きで比較する。外部に返す真偽値は偽を 0、真を 1 とする。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/module/interpreter" as { IrExecutionLimits, IrModuleRuntimeErrorKind }
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *
#import "core/option" as *

fn call %fn i32 fn i32 fn i32 fn i32 IrOp \target\signature\start\count:
    let function IrCallee::Direct IrFunctionId target
    IrOp::Call IrCall function IrSignatureId signature IrRange start count

fn binary %fn IrBinaryOp fn i32 fn i32 IrOp \op\left\right:
    IrOp::Binary IrBinary op IrValueId left IrValueId right

fn instruction %fn i32 IrInstruction \i:
    let op match i:
        // 最初と最後の引数を入れ替えて渡し、二つの呼び出しの結果を比較する。
        0: IrOp::Input 0
        1: IrOp::Input 4
        2: call 1 1 0 2
        3: call 1 1 2 2
        4: binary IrBinaryOp::LtS 2 3
        5: IrOp::Return IrValueId 4
        // 左右の差を取る。
        6: IrOp::Input 0
        7: IrOp::Input 1
        8: binary IrBinaryOp::Sub 0 1
        9: IrOp::Return IrValueId 2
        _:
            #intrinsic "unreachable"
    IrInstruction op IrSpan 7 i add i 1

fn program %impure fn void IrModule \void:
    let parameters unwrap_ok v::filled 5 IrType::I32

    let signatures unwrap_ok v::filled 2 IrFunctionType IrRange 0 5 IrType::Bool true
    v::replace &signatures 1 IrFunctionType IrRange 0 2 IrType::I32 true

    let definitions unwrap_ok v::filled 2 IrDefinition IrSignatureId 0 IrRange 0 6 IrSpan 7 0 6
    v::replace &definitions 1 IrDefinition IrSignatureId 1 IrRange 6 4 IrSpan 7 6 10

    let arguments unwrap_ok v::filled 4 IrValueId 1
    v::replace &arguments 1 IrValueId 0
    v::replace &arguments 2 IrValueId 0

    let code unwrap_ok v::filled 10 instruction 0
    let mut i 1
    while lt i v::len &code:
        do:
            v::replace &code i instruction i
            set i add i 1
    unwrap_ok ir::verify parameters signatures definitions code arguments IrFunctionId 0

fn main %impure fn void i32 \void:
    let module program
    let inputs unwrap_ok v::filled 5 0
    v::replace &inputs 0 8
    v::replace &inputs 4 7
    assert_eq 1 unwrap_ok run::evaluate &module &inputs
    v::replace &inputs 4 9
    let result unwrap_ok run::evaluate &module &inputs
    v::free inputs
    ir::free module
    result
```
