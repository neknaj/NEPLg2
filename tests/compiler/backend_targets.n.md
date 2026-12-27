# 一つの検証済み関数から複数の対象に出力する

各生成器は同じ `&IrFunction` を借用する。対象ごとに `ByteBuf` を受け取って解放した後も、同じ関数を参照実行器で評価できる。IR の保存、読み込み、再検証は不要である。

## 同じプログラムで五つの生成器を使う

引数をそのまま返す関数について、出力の長さと命令列の一部を照合する。IA-32、AMD64 System V、Windows x64 では引数の場所に応じて MOV の符号が異なる。RISC-V では RV32I と RV64I のどちらも RET だけを出力する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "../../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as interpreter
#import "compiler/backend/wasm" as wasm
#import "compiler/backend/arm/thumb" as thumb
#import "compiler/backend/arm/aarch64" as arm
#import "compiler/backend/riscv" as rv
#import "compiler/backend/riscv" as { RiscvTarget }
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *

fn check %fn ByteBuf fn i32 fn i32 fn i32 bool \bytes\size\index\expected:
    let length eq (io_bytebuf_len &bytes) size
    let value eq (byte_at_or &bytes index -1) expected
    io_bytebuf_free bytes
    and length value

fn main %impure fn void i32 \void:
    let function unwrap_ok rpn::compile 0 "x"
    let w check (unwrap_ok wasm::emit &function) 45 1 0x61
    let t check (unwrap_ok thumb::emit &function) 2 1 0x47
    let a check (unwrap_ok arm::emit &function) 4 3 0xD6
    let r32 check (unwrap_ok rv::emit &function RiscvTarget::RV32I) 4 0 0x67
    let r64 check (unwrap_ok rv::emit &function RiscvTarget::RV64I) 4 1 0x80
    let i check (unwrap_ok x::emit &function X86Target::I386SysV) 5 3 4
    let s check (unwrap_ok x::emit &function X86Target::AMD64SysV) 3 1 0xF8
    let c check (unwrap_ok x::emit &function X86Target::WindowsX64) 3 1 0xC8
    let value unwrap_ok interpreter::evaluate &function 42
    ir::free function
    if (and w and t and a and r32 and r64 and i and s c) value -1
```

## 一つの対象で失敗した後に別の対象を選ぶ

`x 3 * 1 +` の乗算は M 拡張を必要とする。RV32I の診断が命令の添字と元の `*` の位置を保持することを確かめ、同じ関数を RV64IM と WebAssembly へ渡す。参照実行器には最後に 7 を入力する。

neplg2:test
ret: 22
```neplg2
#entry main
#target core
#no_prelude
#import "../../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as interpreter
#import "compiler/backend/riscv" as rv
#import "compiler/backend/riscv" as { RiscvTarget, RiscvError }
#import "compiler/backend/wasm" as wasm
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let function unwrap_ok rpn::compile 3 "x 3 * 1 +"
    let failed match rv::emit &function RiscvTarget::RV32I:
        Result::Ok bytes:
            io_bytebuf_free bytes
            false
        Result::Err reason:
            match reason:
                RiscvError::RequiresM op:
                    and (eq op.index 2) and (eq op.span.file_id 3) and (eq op.span.start 4) (eq op.span.end 5)
                _: false
    let code unwrap_ok rv::emit &function RiscvTarget::RV64IM
    let binary unwrap_ok wasm::emit &function
    let generated and (gt (io_bytebuf_len &code) 4) (gt (io_bytebuf_len &binary) 45)
    io_bytebuf_free binary
    io_bytebuf_free code
    let result unwrap_ok interpreter::evaluate &function 7
    ir::free function
    if (and failed generated) result -1
```

## 実行結果と停止条件を照合する

`trunk build` 後、`node --test nodesrc/test_multilang_targets.cts` を実行する。同じ式を NEPL と逆ポーランド記法の両方で書き、各生成器が出力するバイト列を照合する。ELF と COFF については `.text` と直接生成した機械語が一致するかを調べる。生成した Wasm は JavaScript で検証して実行し、通常の戻り値とトラップの有無を参照実行器と照合する。

機械語の実行も検査するには Python に `unicorn==2.1.4` を導入し、`NEPL_TARGETS_EMULATE=1` を設定して同じコマンドを実行する。必要に応じて `NEPL_PYTHON` で Python のパスを指定する。Thumb、AArch64、RV32IM、RV64IM、IA-32、AMD64 System V、Windows x64 の各命令列について、二つの配置で戻り値、停止理由、スタック、保存レジスタを照合する。実行を指定しなかった場合と必要な環境がない場合は、理由を添えてこの検査を省略する。
