# RISC-V の機械語を生成する

`compiler/backend/riscv` の `emit` は、検証済みの共通 IR を借用し、関数 1 個分のリトルエンディアンの命令列を `ByteBuf` として返す。ファイルへの出力や実行領域の管理、実行前の命令キャッシュの同期は、命令列を配置する側が担当する。生成器はアセンブラ、外部関数、ファイル、IR のシリアライズを使わない。

## 呼び出し規約

[RISC-V の標準整数呼び出し規約](https://riscv-non-isa.github.io/riscv-elf-psabi-doc/) に従い、i32 の引数を 0～4 個 a0～a3 に置き、戻り値を a0 に置く。RV64 では引数と戻り値を 64 ビットに符号拡張する。生成関数は t0～t4 を作業に使い、ra、gp、tp、s0～s11 を保持する。SP は 16 バイト境界を保ち、正常復帰時に元の位置に戻す。

[RV32I の命令形式](https://docs.riscv.org/reference/isa/v20260120/unpriv/rv32.html) に従い、先頭を 4 バイト境界に置く。各命令は 32 ビットである。[RV64I の W 命令](https://docs.riscv.org/reference/isa/unpriv/rv64.html) は下位 32 ビットの結果を符号拡張する。RV64 での加減算と定数の組み立てには ADDW、SUBW、ADDIW を使い、SP とアドレスの計算にはレジスタの全幅を使う。

## スタック領域

引数や定数を直接返す 2 命令の関数はスタックを使わない。それ以外は `compiler/backend/common/frame` が求めた最大参照距離に 4 を掛け、16 の倍数に切り上げる。命令を順に評価し、参照先を全て読んだ後に結果を格納する。距離の短い式は長くなっても少数のスロットで処理できる。SP からの距離が 2048 バイト以上のときは t3 に実効アドレスを作る。

`stack_size` の値は、生成関数だけが使うバイト数である。呼び出し元や割り込み、例外処理の必要量は別に見積もる。スタックの空き容量を確認してから実行する。

## 条件分岐

`IrOp::If` は条件に従って片方の節だけを実行し、`Else` または `End` でその値を合流先のスロットに格納する。`IrOp::Select` は両方の値を計算してから一方を選択する。

条件が真なら `BNE t0, zero, +12` で次の 2 命令を飛ばす。偽の節への移動と真の節からの合流には [AUIPC と JALR](https://docs.riscv.org/reference/isa/v20260120/unpriv/rv32.html) を使い、作業レジスタを t1 とする。ra とスタック復元用の t4 は保持する。

変位は `AUIPC` の先頭を基準とする。2 命令の末尾から分岐先までの距離に 8 を加え、下位 12 ビットが負なら上位 20 ビットに 1 を加える。RV64 では `AUIPC` の即値を符号拡張するため、4 バイト境界の前方分岐で許容する距離の上限は `0x7FFFF7F4` である。RV32 の上限は `0x7FFFFFF4` である。超過時は `RiscvError::TooLarge` を返す。

分岐を含む関数の生成時だけ、IR の命令数を n として 4n バイトの位置表を確保する。生成後と失敗時に位置表を解放するため、実行時のスタックには含めない。

## M 拡張と算術例外

RV32I と RV64I を指定し、乗算、符号付き除算、剰余を使うと `RiscvError::RequiresM` を返す。診断には、最初に該当した演算の種類、命令の添字とソース位置が含まれる。RV32IM と RV64IM は [M 拡張](https://docs.riscv.org/reference/isa/unpriv/m-st-ext.html) を使う。M 拡張の除算命令は 0 除算や符号付きの商のあふれでも値を返すため、共通 IR で例外となる条件を先に検査する。

| 演算 | 0 で割る | −2147483648 を −1 で割る |
| --- | --- | --- |
| 商 | t2 = 1、EBREAK | t2 = 2、EBREAK |
| 剰余 | t2 = 1、EBREAK | 0 を返す |

[EBREAK](https://docs.riscv.org/reference/isa/priv/machine.html) は外部デバッガによる処理を除き、ブレークポイント例外を発生させる。実行環境は停止した命令を確認して t2 の値を受け取り、この呼び出しを中断する。停止時はフレームを確保したままであり、次の命令から再開してはならない。

## M 拡張が必要な演算を調べ、同じ入力から再度生成する

最初は RV32I を指定し、乗算の位置を調べる。次に RV64IM を指定し、同じ入力から生成した命令列を、入力の解放後に読む。

neplg2:test
ret: 44
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/backend/riscv" as rv
#import "compiler/backend/riscv" as { RiscvTarget, RiscvError }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let span IrSpan 7 11 17
    let code %Vec IrInstruction unwrap_ok v::new
    let code unwrap_ok v::push code IrInstruction IrOp::Input 0 span
    let code unwrap_ok v::push code IrInstruction IrOp::Const 3 span
    let pair IrBinary IrBinaryOp::Mul IrValueId 0 IrValueId 1
    let code unwrap_ok v::push code IrInstruction IrOp::Binary pair span
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 2 span
    let function unwrap_ok ir::verify code
    let first rv::emit &function RiscvTarget::RV32I
    let bytes unwrap_ok rv::emit &function RiscvTarget::RV64IM
    ir::free function
    let size len &bytes
    free bytes
    match first:
        Result::Ok unused:
            free unused
            -1
        Result::Err reason:
            match reason:
                RiscvError::RequiresM op:
                    match op.kind:
                        IrBinaryOp::Mul:
                            let position and eq op.index 2 eq op.span.file_id 7
                            let range and eq op.span.start 11 eq op.span.end 17
                            if and position range size -2
                        _: -3
                _: -4
```

## 未検証の命令列を拒否する

命令列の型と参照先を検査する前に `emit` へ渡すと、`&IrFunction` が必要であることを示す診断を受ける。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/backend/riscv" as rv
#import "compiler/backend/riscv" as { RiscvTarget }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let result rv::emit &code RiscvTarget::RV32I
    v::free code
    match result:
        Result::Err _: 0
        Result::Ok bytes:
            free bytes
            1
```

## 出力の所有権

出力を所有したまま長さだけを返すと未解放の診断を受ける。利用後は `free` で解放するか、所有権を呼び出し元へ移す必要がある。

neplg2:test[compile_fail]
diag_code: resource.owner.maybe_leak
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/backend/riscv" as rv
#import "compiler/backend/riscv" as { RiscvTarget }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let span IrSpan 0 0 1
    let code %Vec IrInstruction unwrap_ok v::new
    let code unwrap_ok v::push code IrInstruction IrOp::Input 0 span
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 0 span
    let function unwrap_ok ir::verify code
    let result rv::emit &function RiscvTarget::RV64IM
    ir::free function
    match result:
        Result::Err _: 0
        Result::Ok bytes: len &bytes
```

## 生成と実行の検査方法

`trunk build` 後に `node --test nodesrc/test_multilang_riscv.cts` を実行する。標準で命令の符号化、即値の境界、M 拡張を指定しなかった場合の診断、バッファの確保と書き込みの失敗、再試行を検査する。エミュレータの検査は省略理由を表示する。

Python と Unicorn を使う検査は PowerShell で次のように有効にする。必要に応じて `NEPL_PYTHON` に Python の実行ファイルを指定する。

```powershell
python -m pip install unicorn==2.1.4
$env:NEPL_RISCV_EMULATE = "1"
node --test nodesrc/test_multilang_riscv.cts
```

`riscv_emulator.py` は受け取った命令列を二つの位置に配置して実行する。RV64 の 2 回目は命令列とスタックを 4 GiB より上に置く。戻り値の全ビット、停止命令と理由、スタックの整列と使用量、未初期化の読み出し、アクセス範囲、復帰先、レジスタの保持を確かめる。

Unicorn 2.1.4 では EBREAK が `UC_ERR_INSN_INVALID` を返すため、PC の指す命令語と t2 も調べる。M 拡張を指定しない場合は生成した命令語を直接検査する。実機での命令キャッシュの同期、例外ハンドラの動作やデバッガとの連携はこの検査の範囲に含めない。

`node --test nodesrc/test_multilang_branch_limits.cts` では、位置表の添字と変位の上限を検査する。
