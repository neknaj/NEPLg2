# 検証済みの関数から WebAssembly を生成する

`compiler/backend/wasm` の `emit` は中間表現の関数を借用し、外部関数のないモジュールを返す。公開する関数は `main` 一つであり、0〜4 個の i32 を受け取り i32 を返す。命令の評価順、算術のトラップ、`select` の両候補の評価は `compiler/ir/interpreter` と一致する。[条件分岐](./backend_branches.n.md)は `if (result i32)` で表し、実行時に選択した側の値だけを合流点で保存する。

## 同じ関数を繰り返し使う

定数 −65 は符号付き LEB128 で 2 バイトを必要とする。同じ関数を 2 回渡して出力が一致することと、入力を解放した後でも両方の出力を読めることを確認する。

neplg2:test
ret: 46
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as *
#import "compiler/backend/wasm" as wasm
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let span IrSpan 0 0 1
    let code unwrap_ok v::push code IrInstruction IrOp::Const -65 span
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 0 span
    let function unwrap_ok verify code
    let first unwrap_ok wasm::emit &function
    let second unwrap_ok wasm::emit &function
    free function
    let same eq &first &second
    let size len &first
    free first
    free second
    if same size -1
```

## 未検証の命令列を拒否する

`emit` が受け取る型は `&IrFunction` である。`Vec IrInstruction` を組み立てた段階では参照先や型の確認が済んでいないため、直接渡すと引数の型に関する診断を出す。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as *
#import "compiler/backend/wasm" as wasm
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let result wasm::emit &code
    v::free code
    match result:
        Result::Err _: 0
        Result::Ok bytes:
            free bytes
            1
```

## 出力バッファの解放を確認する

入力と出力はそれぞれ領域を所有する。この例は入力の関数を解放しているが、成功時に自分が所有する出力の長さを読んだだけで終えている。呼び出し側は出力の所有権を返すか、使い終えたバッファに `free` を適用する必要がある。

neplg2:test[compile_fail]
diag_code: resource.owner.maybe_leak
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as *
#import "compiler/backend/wasm" as wasm
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let span IrSpan 0 0 1
    let code unwrap_ok v::push code IrInstruction IrOp::Input 0 span
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 0 span
    match verify code:
        Result::Err _: -1
        Result::Ok function:
            let result wasm::emit &function
            free function
            match result:
                Result::Err _: -2
                Result::Ok bytes:
                    len &bytes
```

## 単一関数と同じ関数を格納したモジュールを照合する

どちらも検証済みの IR を借用し、同じ Wasm の型、関数、公開名、コードの各セクションを生成する。
−65 の定数を 24 個並べた本体は 127 バイト、25 個では 132 バイトになる。
本体の長さを示す LEB128 が 1 バイトから 2 バイトに増える境界で、未使用の引数が 0 個と 4 個の場合を調べる。
入力の所有者をそれぞれ解放した後で、署名の引数数、全体の長さ、出力バイト列を照合する。

neplg2:test
case: wasm_single_module_same_representation
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as single
#import "compiler/ir/module" as ir
#import "compiler/backend/wasm" as wasm
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as bytes
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *

fn constants %impure fn i32 Vec IrInstruction \count:
    let span IrSpan 7 10 13
    let code unwrap_ok v::filled count IrInstruction IrOp::Const -65 span
    unwrap_ok v::push code IrInstruction IrOp::Return IrValueId sub count 1 span

fn compare %impure fn i32 impure fn i32 impure fn i32 bool \arity\count\expected:
    let function unwrap_ok single::verify IrSignature arity constants count
    let first unwrap_ok wasm::emit &function
    single::free function

    let params unwrap_ok v::filled arity IrType::I32
    let signature IrFunctionType IrRange 0 arity IrType::I32 true
    let signatures unwrap_ok v::filled 1 signature
    let definition IrDefinition IrSignatureId 0 IrRange 0 add count 1 IrSpan 7 10 13
    let definitions unwrap_ok v::filled 1 definition
    let program unwrap_ok ir::verify params signatures definitions constants count v::empty IrFunctionId 0
    let second unwrap_ok wasm::emit &program
    ir::free program

    let equal bytes::eq &first &second
    let parameters eq bytes::byte_at_or &first 12 -1 arity
    let length eq bytes::len &first expected
    bytes::free first
    bytes::free second
    and equal and parameters length

fn main %impure fn void i32 \void:
    if compare 0 24 161:
        then: if compare 4 25 171 0 2
        else: 1
```

## バイナリと実行結果の検査

`node --test nodesrc/test_multilang_wasm.cts` は生成したモジュールを `WebAssembly.validate` で検査し、引数を変えて実行する。定数の端点、ローカル変数の個数と添字、関数本体とセクションの長さは、それぞれの符号化が 1 バイト増える境界を調べる。演算結果は同じ関数を参照実行器に渡した値と照合する。メモリ確保や書き込みの失敗を注入する検査では、呼び出しの後に未解放の領域が残らないことを調べる。
