# AArch64 の機械語を生成する

`compiler/backend/arm/aarch64` の `emit` は検証済みの共通 IR を借用し、i32 の引数を 0～4 個受け取って i32 を返す関数の機械語を `ByteBuf` として返す。生成器は外部関数、アセンブラ、ファイル入出力、IR のシリアライズを使わない。実行領域の確保、実行権限と命令キャッシュの同期、例外の処理は実行環境が担当する。

## 呼び出し規約とスタック

[Arm の AAPCS64](https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst) に従い、引数を W0～W3 に、戻り値を W0 に置く。生成関数は W1～W7 と条件フラグを変更する。プラットフォーム用の X18、保存レジスタ X19～X29、LR と D8～D15 を保持し、SP を 16 バイト境界にそろえる。関数の先頭は 4 バイト境界に置く。

引数か定数をそのまま返す 2 命令の関数はスタックを使わない。それ以外は `compiler/backend/common/frame` が求めた最大参照距離に 4 を掛けて 16 の倍数に切り上げる。大きなフレームは 4096 バイトずつ SP を下げて各区間の先頭へ書き込む。呼び出し前に `stack_size` が返すバイト数と、呼び出し元や例外処理のための領域を用意する。

[A64 命令セット](https://developer.arm.com/documentation/ddi0602/latest/) で定義された [LDR の符号なし即値](https://www.scs.stanford.edu/~zyedidia/arm64/ldr_imm_gen.html) と [STR の符号なし即値](https://www.scs.stanford.edu/~zyedidia/arm64/str_imm_gen.html) は、32 ビット幅の値の場合は 4 バイト単位である。SP から 16380 バイト先までは直接指定し、16384 バイト以上離れた位置には X4 を使う。

## 条件分岐

`IrOp::If` は条件に従って片方の節だけを実行し、`Else` または `End` でその値を合流先のスロットに格納する。`IrOp::Select` は両方の値を計算してから一方を選択する。

[A64 の分岐命令](https://developer.arm.com/documentation/ddi0602/latest/) を使用する。条件が真なら `CBNZ W1, +8` で直後の `B` を飛ばす。偽の節への移動と真の節からの合流に使う `B` は、命令の先頭を基準に 4 バイト単位の符号付き 26 ビット変位を指定する。命令の末尾から分岐先までの距離に 4 を加えるため、この距離の上限は 134,217,720 バイトである。超過時は `Aarch64Error::TooLarge` を返す。

分岐を含む関数の生成時だけ、IR の命令数を n として 4n バイトの位置表を確保する。生成後と失敗時に位置表を解放するため、実行時のスタックには含めない。

## 比較と例外

比較には CMP と CSET を使う。[CSEL](https://documentation-service.arm.com/static/5f3e9263b13d4764d4613b69#page=103) は、既に評価した二つの候補から一つを選ぶ。選ばれない側でも評価中の例外は発生する。

[SDIV](https://www.scs.stanford.edu/~zyedidia/arm64/sdiv.html) は 0 で割っても 0 を返すため、除数が 0 のときは先に [BRK](https://www.scs.stanford.edu/~zyedidia/arm64/brk.html) #1 で停止する。符号付きの商があふれる −2147483648 ÷ −1 の組では BRK #2 を実行する。この組の剰余は 0 であり、他の剰余と同様に SDIV の商と除数の積を [MSUB](https://www.scs.stanford.edu/~zyedidia/arm64/msub.html) で被除数から引く。

停止時はスタックを確保したままである。実行環境は停止した命令の即値で原因を判別し、呼び出しを中断する。次の命令から再開してはならない。

## 参照実行器での停止と命令の位置

同じ関数を参照実行器と生成器に渡す。商があふれる入力に対して、参照実行器が返す命令の添字と、生成器が埋め込む二つの BRK の命令語を確かめる。32 ビットの命令語は BRK #1 が 0xD4200020、BRK #2 が 0xD4200040 である。

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as interpreter
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "compiler/backend/arm/aarch64" as arm
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "alloc/io/endian/little" as little
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/option" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let span IrSpan 3 11 14
    let code %Vec IrInstruction unwrap_ok v::new
    let code unwrap_ok v::push code IrInstruction IrOp::Input 0 span
    let code unwrap_ok v::push code IrInstruction IrOp::Const -1 span
    let pair IrBinary IrBinaryOp::DivS IrValueId 0 IrValueId 1
    let code unwrap_ok v::push code IrInstruction IrOp::Binary pair span
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 2 span
    let function unwrap_ok ir::verify code
    let result interpreter::evaluate &function -2147483648
    let bytes unwrap_ok arm::emit &function
    ir::free function
    let zero unwrap little::read &bytes 28
    let overflow unwrap little::read &bytes 48
    let brk shl 0xD420 16
    free bytes
    match result:
        Result::Ok _: -1
        Result::Err reason:
            match reason.kind:
                IrRuntimeErrorKind::Overflow:
                    if and eq zero or brk 0x20 eq overflow or brk 0x40 reason.index -2
                _: -3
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
#import "compiler/backend/arm/aarch64" as arm
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let result arm::emit &code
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
#import "compiler/backend/arm/aarch64" as arm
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
    let result arm::emit &function
    ir::free function
    match result:
        Result::Err _: 0
        Result::Ok bytes: len &bytes
```

## 検査方法

`trunk build` 後に `node --test nodesrc/test_multilang_aarch64.cts` を実行する。標準では即値と命令語、スタック上の値の読み書き、出力の確保と書き込みに失敗したときの再試行と解放を検査する。エミュレータの検査は省略理由を表示する。

Python と Unicorn を使う検査は PowerShell で次のように有効にする。必要に応じて `NEPL_PYTHON` に Python の実行ファイルを指定する。

```powershell
python -m pip install unicorn==2.1.4
$env:NEPL_AARCH64_EMULATE = "1"
node --test nodesrc/test_multilang_aarch64.cts
```

`aarch64_emulator.py` は同一の機械語を二つの位置で実行し、2 回目はコードとスタックを 4 GiB より上に置く。戻り値、停止位置と理由、スタックの整列と使用量、アクセス範囲、初期化前の読み出し、復帰先と保存レジスタを調べる。実機の動作、OS 固有の例外処理や命令キャッシュの同期は検査範囲に含めない。

`node --test nodesrc/test_multilang_branch_limits.cts` では、位置表の添字と変位の上限を検査する。
