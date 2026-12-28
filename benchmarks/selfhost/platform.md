# セルフホスト版コンパイラの Windows と Chrome における実行時間

## 測定対象

[セルフホスト版 CLI](../../examples/compiler/neplc.nepl) と同じ [コンパイラ本体](../../stdlib/neplg2/core/codegen/wasm/binary.nepl) を Windows x64 と Chrome で実行する。両者に同じ NEPL の入力群を与え、ソース解析、型検査、共通 IR の構築、Wasm 生成、全バイトの照合、バッファの解放を含む一巡の時間を測る。ソースと照合値はメモリ中に保持する。

| 実行環境 | コンパイラ本体の生成方法 | 計時 |
|---|---|---|
| Windows x64 | Rust 版の `--target llvm-windows --llvm-library` と Clang の `-O3` | 常駐プロセス内の `QueryPerformanceCounter` |
| Chrome | Rust 版の `--target core` による Wasm 直接生成 | ページ内の `performance.now` |

両者とも `release` で同じ関数を生成する。生成方式と実行環境がともに変化するため、測定値には両方の差が含まれる。コンパイラのビルド、プロセスの起動、標準入出力、Wasm モジュールの作成、ホストとの通信は計時範囲から除外する。[Rust 版とセルフホスト版の比較](README.md)では、これらのコンパイラが出力したプログラム自体の実行時間も扱う。

## 入力と照合

[二分再帰と平方和](inputs.cts) に [高階関数の既存検査](../../nodesrc/higher_order_cases.cts) の全例を加える。関数値の受け渡しと返却、結果型によるオーバーロードの選択、前置式、パイプ、分岐が含まれる。各入力は単独のモジュールである。

準備時に実際の `neplc.wasm` を [標準入出力用のホスト](../../nodesrc/compiler_stdio.cts) に接続する。各入力に対する生成物を実行し、複数の引数に対する戻り値が期待値と一致することを確かめる。この生成物を参照値とする。

[測定用の関数](kernel.nepl) は入力ごとに `binary::compile` を呼ぶ。参照値を十六進表記で保持し、生成したバッファの長さと全バイトを照合する。照合時に別のバッファは確保しない。生成失敗と不一致のいずれも成功件数に算入しない。毎回、成功件数が入力数と一致することを検査する。

## 実行手順

Windows x64、Node.js 24、Chrome、`web` の依存パッケージ、Windows SDK を利用できる Clang、`release` でビルドした `nepl-cli` を用意する。リポジトリのルートで実行する。

```powershell
node benchmarks/selfhost/platform.mts tmp/benchmarks/selfhost-platform build
node benchmarks/selfhost/platform.mts tmp/benchmarks/selfhost-platform run
```

第 1 引数は出力先である。第 2 引数は `prepare` で参照値と入力の準備、`build` で両対象の生成まで、`run` で生成済みの組の測定、`all` で全工程を実行する。既定値は `all` である。準備を含む場合は第 3 引数に既存の `neplc.wasm` を指定できる。省略時は当該リポジトリから生成する。`NEPL_CLI`、`CLANG`、`CHROME_PATH` で実行ファイルを指定できる。

測定中は他のビルド、検査、計時を停止する。初回の後に 2 回予備実行し、その後の 8 回を集計する。実行順は試行ごとに交替する。反復回数を変更する場合は `NEPL_BENCH_ROUNDS` を指定する。

`inputs.json` に入力名と期待値、`build.json` に生成条件と成果物の識別情報、`run.json` に実行環境、各試行の時間と成功件数、初回と反復の集計値を記録する。`round` の −3 は初回、−2 と −1 は予備実行、0 以降は反復実行である。
