# 複数の ABI に向けて ELF を生成する

`compiler/backend/object` の `emit` に検証済みの関数、対象、シンボル名を渡すと、リトルエンディアンの[再配置可能オブジェクト](https://gabi.xinuos.com/elf/02-eheader.html)が得られる。関数は `int32_t nepl_transform(int32_t x)` のように C から呼べる。対象は第 2 引数の型と値で指定する。

| CLI の引数 | `emit` の第 2 引数 | ELF クラス | 呼び出し規約 | 引数と戻り値 |
| --- | --- | --- | --- | --- |
| `i386` | `ObjectTarget::I386Elf` | ELF32 | i386 System V | スタックと EAX |
| `elf` | `ObjectTarget::AMD64Elf` | ELF64 | AMD64 System V | EDI と EAX |
| `thumb` | `ArmElf::CortexM33` | ELF32 | AAPCS32 | R0 と R0 |
| `aarch64` | `ArmElf::Aarch64` | ELF64 | AAPCS64 | W0 と W0 |
| `rv32i` | `RiscvTarget::RV32I` | ELF32 | ILP32 | a0 と a0 |
| `rv32im` | `RiscvTarget::RV32IM` | ELF32 | ILP32 | a0 と a0 |
| `rv64i` | `RiscvTarget::RV64I` | ELF64 | LP64 | 符号拡張した a0 と a0 |
| `rv64im` | `RiscvTarget::RV64IM` | ELF64 | LP64 | 符号拡張した a0 と a0 |

`ObjectTarget` と `ArmElf` は `compiler/backend/object`、`RiscvTarget` は `compiler/backend/riscv` から読み込む。AMD64 の ELF と Windows x64 の COFF をホストの C プログラムから呼ぶ手順は [AMD64 のオブジェクトを C とリンクする](./backend_object.n.md)にある。

## i386 の恒等関数を出力する

検証済みの関数は借用する。生成後は関数と出力バッファをそれぞれ解放する。この例では `.text` がオフセット 336 から始まり、5 バイトの命令列と 59 バイトの文字列表が続く。

neplg2:test
ret: 400
```neplg2
#entry main
#target core
#no_prelude
#import "../../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ObjectTarget }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let function unwrap_ok rpn::compile 0 "x"
    let result object::emit &function ObjectTarget::I386Elf "identity"
    ir::free function
    match result:
        Result::Err _: -1
        Result::Ok bytes:
            let length io_bytebuf_len &bytes
            io_bytebuf_free bytes
            length
```

## M 拡張が必要な演算の位置を得る

RV32I と RV64I で乗算、符号付き除算、剰余を生成しようとすると `ObjectError::Riscv` に `RiscvError::RequiresM` が入る。次の例はファイル番号 17 の `*` の位置を 0 から数えたバイト数で返す。失敗時に利用者が解放する出力バッファはない。

neplg2:test
ret: 4
```neplg2
#entry main
#target core
#no_prelude
#import "../../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ObjectError }
#import "compiler/backend/riscv" as { RiscvTarget, RiscvError }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let function unwrap_ok rpn::compile 17 "x 3 * 1 +"
    let result object::emit &function RiscvTarget::RV32I "transform"
    ir::free function
    match result:
        Result::Ok bytes:
            io_bytebuf_free bytes
            -1
        Result::Err reason:
            match reason:
                ObjectError::Riscv error:
                    match error:
                        RiscvError::RequiresM op: op.span.start
                        _: -2
                _: -3
```

## オブジェクトの構造

[シンボル表](https://gabi.xinuos.com/elf/05-symtab.html)には `.text` 内の関数を `STB_GLOBAL`、`STT_FUNC` として登録する。命令列に外部参照や絶対アドレスがないため、再配置レコードは不要である。空の `.note.GNU-stack` には実行属性を付けない。

- [Arm ELF32](https://github.com/ARM-software/abi-aa/blob/main/aaelf32/aaelf32.rst) では EABI 第 5 版を指定し、Thumb 関数の値を 1、先頭のマッピングシンボル `$t` の値を 0 にする。[ビルド属性](https://github.com/ARM-software/abi-aa/blob/main/addenda32/addenda32.rst)には Armv8-M Mainline と 8 バイトのスタック境界を記録する。
- [AArch64 ELF](https://github.com/ARM-software/abi-aa/blob/main/aaelf64/aaelf64.rst) では `$x` で A64 命令列の先頭を示す。
- [RISC-V ELF](https://docs.riscv.org/reference/abi/v1.0/riscv-elf-object-files.html) では `.riscv.attributes` に命令セットと 16 バイトのスタック境界を記録する。[マッピングシンボル](https://github.com/riscv-non-isa/riscv-elf-psabi-doc/blob/master/riscv-elf.adoc)には `$x` を使う。M 拡張を選ぶと、乗算命令の部分集合である Zmmul も属性に含める。

## 生成と検査

`examples/compiler/aot/emit.nepl` は 32 ビット整数を 3 倍して 1 を足す関数を生成する。RV32I と RV64I の例は `x x + x + 1 +`、他の例は `x 3 * 1 +` を使う。次は POSIX シェルでの例である。標準出力にはオブジェクトのバイト列を、標準エラー出力には診断を書く。

```sh
nepl-cli --run --target std --stdlib-root stdlib --input examples/compiler/aot/emit.nepl -- thumb > transform.o
readelf -hSWsA transform.o
```

リポジトリのルートで `trunk build` の後に `node --test nodesrc/test_multilang_elf.cts` を実行する。全対象で ELF の各欄、属性、機械語との一致、シンボル名の検査、M 拡張に関する診断を調べる。

外部リンカーを使う検査は明示的に選ぶ。Clang と LLD に各対象のサポートが必要である。Python には `unicorn` と `pyelftools` を用意する。各コマンドの位置は `NEPL_CLANG`、`NEPL_LD_LLD`、`NEPL_PYTHON` で指定できる。

```sh
NEPL_ELF_LINK=1 node --test nodesrc/test_multilang_elf.cts
```

この検査では C の呼び出し元と生成したオブジェクトを二つのアドレスに配置してリンクし、Unicorn 上で実行する。各境界の引数、戻り値、スタックポインターと保存レジスターを確認し、結果を共通 IR の参照実行器と照合する。実機への書き込みは行わない。
