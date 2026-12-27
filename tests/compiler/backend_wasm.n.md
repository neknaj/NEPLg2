# 検証済みの関数から WebAssembly を生成する

`compiler/backend/wasm` の `emit` は中間表現の関数を借用し、外部関数のないモジュールを返す。公開する関数は `main` 一つであり、i32 の引数を取り i32 を返す。命令の評価順、算術のトラップ、`select` の両候補の評価は `compiler/ir/interpreter` と一致する。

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
    let code unwrap_ok v::push code (IrInstruction (IrOp::Const -65) span)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 0)) span)
    let function unwrap_ok verify code
    let first unwrap_ok wasm::emit &function
    let second unwrap_ok wasm::emit &function
    free function
    let same eq &first &second
    let size io_bytebuf_len &first
    io_bytebuf_free first
    io_bytebuf_free second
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
            io_bytebuf_free bytes
            1
```

## 出力バッファの解放を確認する

入力と出力はそれぞれ領域を所有する。この例は入力の関数を解放しているが、成功時に自分が所有する出力の長さを読んだだけで終えている。呼び出し側は出力の所有権を返すか、使い終えたバッファに `io_bytebuf_free` を適用する必要がある。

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
    let code unwrap_ok v::push code (IrInstruction (IrOp::Input 0) span)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 0)) span)
    match verify code:
        Result::Err _: -1
        Result::Ok function:
            let result wasm::emit &function
            free function
            match result:
                Result::Err _: -2
                Result::Ok bytes:
                    io_bytebuf_len &bytes
```

## バイナリと実行結果の検査

`node --test nodesrc/test_multilang_wasm.cts` は生成したモジュールを `WebAssembly.validate` で検査し、引数を変えて実行する。定数の端点、ローカル変数の個数と添字、関数本体とセクションの長さは、それぞれの符号化が 1 バイト増える境界を調べる。演算結果は同じ関数を参照実行器に渡した値と照合する。メモリ確保や書き込みの失敗を注入する検査では、呼び出しの後に未解放の領域が残らないことを調べる。
