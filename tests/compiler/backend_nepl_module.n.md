# NEPL の複数関数を検証済みモジュールに変換する

`compile_module` は [単一の関数の変換](./backend_nepl.n.md) と同じ字句解析器、構文解析器、名前解決器と型検査器を使う。関数は宣言順に番号を付ける。署名は構造が同じなら共有する。すべての宣言を検査してから一つのモジュールを返す。

## 前方参照、関数値、間接呼び出し

次の例では `run` が後から宣言する `step` を関数値として `apply` に渡す。`@` はこの位置で `step` を呼び出さず、値として渡すことを表す。`apply` の本体では関数型の仮引数 `f` を呼び出す。

| 関数 | 関数 ID | 署名 ID | 引数 |
| --- | --- | --- | --- |
| `run` | 0 | 0 | i32 |
| `step` | 1 | 0 | i32 |
| `apply` | 2 | 1 | 署名 0 の関数、i32 |

実引数の一覧には、`run` から `apply` に渡す二つの値と、`apply` 内で `f` に渡す一つの値の計三つを格納する。関数内で定義した値の ID は関数ごとに 0 から始める。

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "neplg2/core/lower/ir" as nepl
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "core/str" as text

fn check_signature %fn &IrModule unit \program:
    assert_eq 2 ir::signature_count program
    let first unwrap ir::definition program 0
    let second unwrap ir::definition program 1
    let third unwrap ir::definition program 2
    assert_eq 0 first.signature.index
    assert_eq 0 second.signature.index
    assert_eq 1 third.signature.index
    let apply unwrap ir::signature program 1
    assert_eq 2 apply.parameters.count
    match unwrap ir::parameter program apply.parameters.start:
        IrType::Function reference: assert_eq 0 reference.index
        _: test_fail "callback type"

fn check_code %fn &IrModule fn str unit \program\source:
    let address unwrap ir::instruction program 0
    match address.op:
        IrOp::Function target: assert_eq 1 target.index
        _: test_fail "function reference"
    let call unwrap ir::instruction program 2
    assert_eq 17 call.span.file_id
    assert text::range_eq source call.span.start call.span.end "apply"
    match call.op:
        IrOp::Call direct:
            assert_eq 1 direct.signature.index
            assert_eq 0 direct.arguments.start
            assert_eq 2 direct.arguments.count
            match direct.target:
                IrCallee::Direct id: assert_eq 2 id.index
                _: test_fail "direct call"
        _: test_fail "apply"
    let apply unwrap ir::definition program 2
    let item unwrap ir::instruction program add apply.code.start 2
    assert text::range_eq source item.span.start item.span.end "f"
    match item.op:
        IrOp::Call callback:
            assert_eq 0 callback.signature.index
            assert_eq 2 callback.arguments.start
            assert_eq 1 callback.arguments.count
            match callback.target:
                IrCallee::Indirect id: assert_eq 0 id.index
                _: test_fail "indirect call"
        _: test_fail "callback"
    let first unwrap ir::argument program 0
    let second unwrap ir::argument program 1
    let third unwrap ir::argument program 2
    assert_eq 0 first.index
    assert_eq 1 second.index
    assert_eq 1 third.index

fn main %impure fn void i32 \void:
    let source "#entry run\n#target core\n#import \"core/math/i32\" as *\n// 先に使用してから宣言する。\nfn run %fn i32 i32 \\x: apply @step x\nfn step %fn i32 i32 \\x: add x 1\nfn apply %fn fn i32 i32 fn i32 i32 \\f\\x: f x\n"
    let program unwrap_ok nepl::compile_module 17 source
    let entry ir::entry &program
    assert_eq 0 entry.index
    assert_eq 3 ir::definition_count &program
    check_signature &program
    check_code &program source
    assert_eq 42 unwrap_ok run::evaluate &program 41
    let count ir::argument_count &program
    ir::free program
    count
```

## 型の境界と未使用の関数の検査

entry の外部に関数値を渡すことはできない。実引数の関数型が不一致のときと、使用しない関数の本体が未解決名を参照するときにも、入力の位置を伴う診断を要求する。失敗した呼び出しが保持する領域は変換器が解放する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "neplg2/core/lower/ir" as nepl
#import "neplg2/core/lower/ir" as { NeplLowerErrorKind }
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *
#import "core/str" as text

fn rejects %impure fn str impure fn i32 unit \source\reason:
    match nepl::compile_module 17 source:
        Result::Ok program:
            ir::free program
            test_fail "unexpected success"
        Result::Err error:
            assert_eq 17 error.span.file_id
            assert lt error.span.start error.span.end
            assert le error.span.end text::len source
            match error.kind:
                NeplLowerErrorKind::UnresolvedName:
                    assert_eq 1 reason
                    assert text::range_eq source error.span.start error.span.end "missing"
                NeplLowerErrorKind::Call _:
                    assert_eq 2 reason
                NeplLowerErrorKind::ModuleVerification diagnostic:
                    assert_eq 3 reason
                    match diagnostic.kind:
                        IrModuleErrorKind::InvalidEntry id: assert_eq 0 id.index
                        _: test_fail "entry type"
                NeplLowerErrorKind::InvalidSignature: assert_eq 4 reason
                _: test_fail "diagnostic"

fn main %impure fn void i32 \void:
    rejects "#entry run\n#target core\nfn run %fn i32 i32 \\x: x\nfn unused %fn i32 i32 \\x: missing x\n" 1
    rejects "#entry run\n#target core\nfn run %fn i32 i32 \\x: apply @wrong x\nfn wrong %fn bool i32 \\b: if b 1 0\nfn apply %fn fn i32 i32 fn i32 i32 \\f\\x: f x\n" 2
    rejects "#entry run\n#target core\nfn run %fn fn i32 i32 fn i32 i32 \\f\\x: f x\n" 3
    rejects "#entry run\n#target core\nfn run %fn i32 i32 \\x: x\nfn other %impure fn i32 i32 \\x: x\n" 4
    0
```

## 関数を返す関数と二引数の関数

`choose` と `binary` の型式はいずれも `fn bool fn i32 i32` である。`choose` は真偽値を受け取って関数を返す。`binary` は真偽値と整数を同時に受け取る。`factory` の仮引数 `g` には `choose` と同じ署名が必要である。型注釈を含む前方参照を用い、共通 IR にある関数の引数と結果の署名を宣言と照合する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "neplg2/core/lower/ir" as nepl
#import "compiler/ir/module/interpreter" as run
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let source "#entry run\n#target core\n#import \"core/math/i32\" as *\nfn run %fn i32 i32 \\x: add factory %fn bool fn i32 i32 @choose x\nfn factory %fn fn bool fn i32 i32 i32 \\g: apply g true 41\nfn choose %fn bool fn i32 i32 \\flag: @step\nfn step %fn i32 i32 \\x: add x 1\nfn apply %fn fn i32 i32 fn i32 i32 \\f\\x: f x\nfn binary %fn bool fn i32 i32 \\flag\\x: if flag x 0\n"
    let program unwrap_ok nepl::compile_module 17 source
    let factory unwrap ir::definition &program 1
    let choose unwrap ir::definition &program 2
    let step unwrap ir::definition &program 3
    let binary unwrap ir::definition &program 5
    let caller unwrap ir::signature &program factory.signature.index
    let staged unwrap ir::signature &program choose.signature.index
    let direct unwrap ir::signature &program binary.signature.index
    assert_eq 1 caller.parameters.count
    match unwrap ir::parameter &program caller.parameters.start:
        IrType::Function id: assert_eq choose.signature.index id.index
        _: test_fail "factory parameter"
    assert_eq 1 staged.parameters.count
    match unwrap ir::parameter &program staged.parameters.start:
        IrType::Bool: unit
        _: test_fail "choose parameter"
    match staged.result:
        IrType::Function id: assert_eq step.signature.index id.index
        _: test_fail "choose result"
    assert_eq 2 direct.parameters.count
    match direct.result:
        IrType::I32: unit
        _: test_fail "binary result"
    let result unwrap_ok run::evaluate &program 0
    ir::free program
    result
```
