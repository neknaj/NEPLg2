# Cortex-M0 で NEPL の関数を実行する最小例

[main.nepl](main.nepl) の `main` は `core/math/i32/arith` の `add` で 123 と 456 を加算する。[startup.S](startup.S) の `Reset_Handler` が `main` を呼び、戻り値を RAM の先頭（`0x20000000`）に保存する。CPU が `halt` に達したとき、この位置の 32 ビット値は 579（`0x00000243`）である。

[メモリ配置](memory.ld)はアドレス 0 から 128 KiB の ROM、`0x20000000` から 16 KiB の RAM を仮定する。先頭の 2 語には初期スタックポインタとリセットハンドラのアドレスを置く。OS、libc、Wasm ランタイムは使用しない。

## ビルド

リポジトリのルートで次のコマンドを実行する。Clang は Arm バックエンドを含むものを使用する。`nepl-cli` が LLVM IR を出力し、[Clang](https://clang.llvm.org/docs/CrossCompilation.html) が Thumb 命令を生成する。[LLD](https://lld.llvm.org/ELF/linker_script.html) が起動処理と結合して ELF とバイナリを出力する。

```sh
cargo build --locked -p nepl-cli
target/debug/nepl-cli -i examples/embedded/cortex_m0/main.nepl --profile release --target llvm --emit llvm -o target/nepl-m0
clang --target=thumbv6m-none-eabi -mcpu=cortex-m0 -mthumb -ffreestanding -c examples/embedded/cortex_m0/startup.S -o target/startup-m0.o
clang --target=thumbv6m-none-eabi -mcpu=cortex-m0 -mthumb -ffreestanding -O2 -c target/nepl-m0.ll -o target/nepl-m0.o
ld.lld -T examples/embedded/cortex_m0/memory.ld target/startup-m0.o target/nepl-m0.o -o target/nepl-m0.elf
ld.lld --oformat=binary -T examples/embedded/cortex_m0/memory.ld target/startup-m0.o target/nepl-m0.o -o target/nepl-m0.bin
```

Clang と LLD 21.1.0 を使用した場合、バイナリの大きさは `-O0` で 58 バイト、`-O2` で 48 バイトになった。[Unicorn](https://www.unicorn-engine.org/docs/tutorial.html) 2.1.4 の Cortex-M0 モデルにバイナリを配置し、先頭の 2 語からスタックポインタと実行開始位置を設定した。両方のバイナリで RAM に 579 が記録され、スタックポインタが初期値に戻った。

この例はスタックの巻き戻しを行わない。リンカスクリプトは例外処理用の表を除外する。`-O0` の ELF のシンボル表には `__aeabi_unwind_cpp_pr0` が残る。オブジェクトファイルでこの名前を参照するのは [Arm の例外処理仕様](https://github.com/ARM-software/abi-aa/blob/main/ehabi32/ehabi32.rst) が定める `.ARM.exidx` の `R_ARM_NONE` だけである。実行コードからの呼び出しはない。

## 実機への移植範囲

この例が検証するのは、リセットハンドラからスカラー演算を行う NEPL の関数を呼び出し、結果を保存する経路である。実機のブート ROM、フラッシュの配置、割り込みベクタ、周辺機器の初期化はボードごとに定める必要がある。[Arm の起動コード](https://arm-software.github.io/CMSIS_6/latest/Core/startup_c_pg.html) を参照し、使用する機器の仕様に合わせて起動処理とリンカスクリプトを用意する。

`result` は読み出す前に必ず上書きするため、この例では `.data` の転送と `.bss` のゼロ初期化を省いた。大域変数の初期値に依存するプログラムには両方の処理が必要になる。現行の LLVM バックエンドは文字列リテラルや集成型の実体を格納する際に 64 MiB の線形メモリを使用する。この構成の RAM に収まるのは線形メモリを必要としない例に限られる。
