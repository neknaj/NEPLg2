# RP2350 で NEPL の関数を実行する

[Raspberry Pi Pico 2 または Pico 2 W](https://www.raspberrypi.com/documentation/microcontrollers/pico-series.html) の Arm Cortex-M33 で、[transform.nepl](transform.nepl) が USB から受け取った整数を変換する。USB CDC-ACM から 1 バイトの符号なし整数 `x` を受け取ると、`3x + 1` を 4 バイトのリトルエンディアン整数で返す。例えば `ff` に対する応答は `fe 02 00 00`（766）である。

[起動処理と USB 通信](src/main.rs)には [Embassy](https://docs.embassy.dev/embassy-rp/0.10.0/rp235xa/index.html) を使う。NEPL の関数は `core/math/i32/arith` の `mul` と `add` にだけ依存する。OS、Wasm ランタイム、ヒープを使用しない。Arm と RISC-V のうち、この例が対象とするのは Arm のみである。

## ファームウェアを生成する

リポジトリのルートから実行する。Rust の stable、Arm バックエンドを含む Clang、[elf2uf2-rs](https://github.com/JoNil/elf2uf2-rs/tree/f14bf2d981772cd9fbe5bac33b685719caac1add) の `convert --family rp2350-arm-s` に対応する版を使用する。Clang 21.1.0 と elf2uf2-rs 2.2.0 で検証した。古い elf2uf2-rs は RP2040 向けのファミリー ID を付与することがある。

```sh
rustup target add thumbv8m.main-none-eabihf
cargo build --locked -p nepl-cli
cargo build --locked --manifest-path examples/embedded/rp2350/Cargo.toml --target thumbv8m.main-none-eabihf --target-dir target/rp2350 --release
elf2uf2-rs convert --family rp2350-arm-s target/rp2350/thumbv8m.main-none-eabihf/release/nepl-rp2350 target/rp2350/thumbv8m.main-none-eabihf/release/nepl-rp2350.uf2
```

[build.rs](build.rs) は `nepl-cli --target llvm --llvm-library` で LLVM IR を生成し、Clang で Cortex-M33 用のオブジェクトに変換する。Cargo がこのオブジェクトを Rust のコードとリンクする。コンパイラの場所を変更する場合は `NEPL_CLI` と `NEPL_LLVM_CLANG_BIN` に各実行ファイルの絶対パスを指定する。

`--llvm-library` は `#entry transform` で指定した関数を同名で公開し、呼び出し元から引数を受け取る。この例の `%fn i32 i32` は Rust の `extern "C" fn(i32) -> i32` に対応する。通常の実行形式では起動関数が引数なしでエントリ関数を呼ぶため、この入力を拒否する。NEPL の配布用ライブラリを作る `--lib` は別の機能である。

[memory.x](memory.x) はフラッシュの先頭 4 MiB と SRAM の先頭 512 KiB を使用範囲とする。現行の LLVM バックエンドは文字列リテラルや集成型に 64 MiB の線形メモリを要求する場合があり、そのままではこの範囲に収まらない。

## 実機を接続せずに検査する

Python の仮想環境に [pyelftools](https://github.com/eliben/pyelftools) と [Unicorn](https://www.unicorn-engine.org/docs/tutorial.html) を導入する。以下のコマンドは USB ポートを開かない。

```sh
python -m pip install pyelftools==0.33 unicorn==2.1.4
python -B examples/embedded/rp2350/test_verify.py
python -B examples/embedded/rp2350/verify.py target/rp2350/thumbv8m.main-none-eabihf/release/nepl-rp2350 target/rp2350/thumbv8m.main-none-eabihf/release/nepl-rp2350.uf2
```

[verify.py](verify.py) は ELF のロード先と [UF2 のブロック](https://github.com/raspberrypi/pico-sdk/blob/2.3.1/src/common/boot_uf2_headers/include/boot/uf2.h) を照合する。初期スタックポインタ、リセットベクタ、フラッシュの先頭 4 KiB に置いた [RP2350 のイメージ定義](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf)を検査する。次に UF2 から取り出した `transform` の命令を Cortex-M33 エミュレータで実行し、0～255 のすべての入力で復帰先、スタックポインタ、戻り値を照合する。この検査はブート ROM、クロックの初期化、USB 通信を対象外とする。

## 実機で起動と応答を確認する

UF2 の書き込みはボード上の既存のファームウェアを上書きする。検証用ボードの BOOTSEL ボタンを押した状態で USB に接続し、表示された `RP2350` ドライブに `nepl-rp2350.uf2` をコピーする。再起動後、製品名 `NEPLg2.1 RP2350` のシリアルポートを確認する。USB の VID と PID（`c0de:cafe`）はローカル実験用である。

[pySerial](https://pyserial.readthedocs.io/en/latest/pyserial_api.html) を導入し、`COM7` を実際のポート名に置き換える。検査プログラムは指定したポートへバイナリデータを送信する。

```sh
python -m pip install pyserial==3.5
python -B examples/embedded/rp2350/verify.py target/rp2350/thumbv8m.main-none-eabihf/release/nepl-rp2350 target/rp2350/thumbv8m.main-none-eabihf/release/nepl-rp2350.uf2 --port COM7
```

ホストは 0～255 を 1、15、16、63、64、97 バイトに分けて送信し、順序を含めて 256 件の応答を照合する。送信量は、ファームウェアが一度に返す 15 要素と USB の最大パケット長 64 バイトの前後を含む。USB を一度抜き、BOOTSEL を押さずに再接続した後も同じ検査が通ることを実機での合格条件とする。
