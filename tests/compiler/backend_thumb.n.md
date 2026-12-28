# Arm Cortex-M33 用の Thumb 命令を生成する

`compiler/backend/arm/thumb` の `emit` は検証済みの共通 IR を借用し、1 個の関数を含む `ByteBuf` を返す。生成にアセンブラやホストの入出力を使わない。オブジェクトファイルのヘッダ、起動コード、割り込みベクタは含まない。

## 呼び出し規約と必要な領域

[Arm の AAPCS32](https://github.com/ARM-software/abi-aa/blob/main/aapcs32/aapcs32.rst) に従い、i32 の引数を 0～4 個 r0～r3 に置き、戻り値を r0 に置く。関数の先頭は 2 バイト境界に置く。Thumb の関数ポインターは最下位ビットを 1 にする。呼び出し時の SP を 8 バイト境界にそろえ、`stack_size` が返すバイト数に加えて、呼び出し元、割り込み、例外処理のための領域を用意する。

生成関数は r0～r3、r12 と条件フラグを変更する。r4～r11 と LR を保ち、通常の復帰時に SP を呼び出し前の位置に戻す。外部関数を呼び出さず、浮動小数点レジスタを使わない。

### スタック領域の再利用

引数または定数を直接返す 2 命令の関数はスタックを使わない。他の関数は、各値を定義した命令からその値を参照する命令までの距離を調べる。最大距離を d とし、d 以上の最小の偶数 k 個のスロットを用意する。必要なバイト数は引数が 2 個以下の場合は 4k、3～4 個の場合は引数の保存領域を含めて 4k + 8 となる。

命令 i が参照する添字 j は i − d 以上 i 未満である。この範囲の添字を k で割った余りは互いに異なる。命令 i は全ての参照先を読んだ後で、i を k で割った余りに対応するスロットへ結果を書く。ちょうど k 命令前の値はこの時点で使い終えている。この方法は命令ごとの割り当て表を必要としない。

直接参照できるスタックの上限は 4096 バイトである。最大距離の上限は引数が 2 個以下の場合は 1024、3～4 個の場合は 1022 である。上限を超えると `stack_size` と `emit` は `ThumbError::StackLimit` を返す。診断には最大距離、上限、最初に最大距離の参照を使った命令のソース位置が含まれる。短い参照だけを繰り返す式は 1024 命令を超えても処理できる。出力長が i32 に収まらない場合は `TooLarge` となる。

## 条件分岐

`IrOp::If` は条件に従って片方の節だけを実行し、`Else` または `End` でその値を合流先のスロットに格納する。`IrOp::Select` は両方の値を計算してから一方を選択する。

[Armv8-M の分岐命令](https://documentation-service.arm.com/static/606dc36485368c4c2b1bf62f?lang=en) を使用する。`CMP r1, #0` に続く `BNE` で、条件が真なら直後の `B.W` を飛ばす。偽の節への移動と真の節からの合流に使う `B.W` の PC は、その命令の末尾を指す。変位は 2 バイト単位で、前方 16,777,214 バイトまでを表せる。上限を超える場合、`emit` は `ThumbError::TooLarge` を返す。

分岐を含む関数の生成時だけ、IR の命令数を n として 4n バイトの位置表を確保する。生成後と失敗時に位置表を解放するため、実行時のスタックには含めない。

### RP2350 の RAM 予算

[RP2350 のアドレスマップ](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf#page=32) には、0x20000000 からの 512 KiB と、0x20080000、0x20081000 からの各 4 KiB の SRAM がある。[組み込み例のリンカー設定](../../examples/embedded/rp2350/memory.x) は最初の 512 KiB を使う。

生成中は入力、検証済みの命令列、生成器の作業領域、出力バッファを同時に保持する。実行中はコードを SRAM に置く場合にその長さを加え、呼び出し元のスタック、`stack_size` の戻り値、割り込みや例外に必要な領域を確保する。生成中と実行中で生存する領域を区別し、同一の領域は一度だけ数える。他のコアや DMA 用に予約した領域も差し引く。関数に 4096 バイト必要な場合、4 KiB のバンク一つには割り込みや呼び出し元の余裕が残らない。

次の値は生成関数単体のバイト数である。定数 42 と引数はそれぞれ 1 命令で定義し、各例の末尾に返却命令を置く。連続加算は引数と −13 から始め、以後は直前の 2 値の和を計算する。

| 例 | 機械語 | スタック | 静的データ | ヒープ |
| --- | --- | --- | --- | --- |
| 引数を返す | 2 | 0 | 0 | 0 |
| 定数 42 を返す | 4 | 0 | 0 | 0 |
| `x + 2` | 22 | 8 | 0 | 0 |
| `x * 3 + 1` | 34 | 8 | 0 | 0 |
| 1024 値の連続加算 | 8196 | 8 | 0 | 0 |
| 2048 値の連続加算 | 16388 | 8 | 0 | 0 |
| 42 に続けて 43 を 1023 個定義し、先頭の 42 を返す | 5644 | 4096 | 0 | 0 |

### 命令の配置と停止理由

[Armv8-M の命令配置](https://documentation-service.arm.com/static/5f8f01a0f86e16515cdbe650#page=199) に従い、32 ビット命令は二つの半語を実行順に保存する。半語内のバイト順はリトルエンディアンである。[Cortex-M33 の命令仕様](https://documentation-service.arm.com/static/66be2153882fec713ef49e49#page=138) に従い、符号付きの除算には `SDIV`、剰余には `SDIV` と `MLS` を使う。0 除算では `UDF #1`、−2147483648 を −1 で割った商では `UDF #2` を実行する。この組の剰余は 0 である。[UDF](https://documentation-service.arm.com/static/66be2153882fec713ef49e49#page=211) は未定義命令の例外を起こす。即値は停止した命令を読み出して区別する。実機での例外の処理は実行環境が担当する。

## 同じ関数から繰り返し生成する

入力の関数を解放した後でも生成した両方のバイト列を読める。引数をそのまま返す関数の命令列が一致し、末尾が `BX LR` であることを調べる。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/backend/arm/thumb" as thumb
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/option" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let span IrSpan 0 0 1
    let code %Vec IrInstruction unwrap_ok v::new
    let code unwrap_ok v::push code IrInstruction IrOp::Input 0 span
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 0 span
    let function unwrap_ok ir::verify code
    let first unwrap_ok thumb::emit &function
    let second unwrap_ok thumb::emit &function
    ir::free function
    let same eq &first &second
    let end len &first
    let low unwrap byte_at &first sub end 2
    let high unwrap byte_at &first sub end 1
    free first
    free second
    if and same and eq low 0x70 eq high 0x47 1 0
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
#import "compiler/backend/arm/thumb" as thumb
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let result thumb::emit &code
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
#import "compiler/backend/arm/thumb" as thumb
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
    let result thumb::emit &function
    ir::free function
    match result:
        Result::Err _: 0
        Result::Ok bytes: len &bytes
```

## 命令と実行結果を検査する

`trunk build` 後に `node --test nodesrc/test_multilang_thumb.cts` を実行する。標準の検査では命令の符号化、短い命令と長い命令の境界、生成時の失敗と再試行を調べる。エミュレータの検査は省略理由を表示する。

Cortex-M33 での照合には Python と Unicorn が必要である。PowerShell では次のように有効にする。別の Python を使う場合は `NEPL_PYTHON` にその実行ファイルのパスを設定する。

```powershell
python -m pip install unicorn==2.1.4
$env:NEPL_THUMB_EMULATE = "1"
node --test nodesrc/test_multilang_thumb.cts
```

`thumb_emulator.py` は生成された同じ命令列を 0x10000000 と 0x10012002 に置き、参照実行器の戻り値や停止理由と照合する。命令列は読み出しと実行を許可し、スタックは読み書きを許可する。SP の最小値、未初期化の領域の読み出し、範囲外のアクセス、復帰先、r4～r11 の保存を検査する。実機の起動、例外ハンドラ、Flash の操作は検査範囲に含めない。

`node --test nodesrc/test_multilang_branch_limits.cts` では、位置表の添字と変位の上限を検査する。
