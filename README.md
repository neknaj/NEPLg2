# NEPLg2.1 - Neknaj Expression Prefix Language General-purpose 2

<p align="center">
  <img src="NEPLg2.png" alt="NEPLg2.1 のロゴ画像" width="660">
</p>

[![CI](https://img.shields.io/github/actions/workflow/status/neknaj/NEPLg2/ci.yml?branch=main&label=CI)](https://github.com/neknaj/NEPLg2/actions/workflows/ci.yml?query=branch%3Amain)
[![License](https://img.shields.io/github/license/neknaj/NEPLg2)](LICENSE)
[![標準ライブラリのドキュメント](https://img.shields.io/badge/docs-stdlib-blue)](https://neknaj.github.io/NEPLg2/doc/stdlib/index.html)
[![Web Playground](https://img.shields.io/badge/Playground-Web-0A7EA4)](https://neknaj.github.io/NEPLg2/)

NEPL は式指向の静的型付きプログラミング言語である。括弧なしの前置記法とオフサイドルールを採用している。最新版の **NEPLg2.1** は [Web Playground](https://neknaj.github.io/NEPLg2/) で利用できる。

[入門チュートリアル](https://neknaj.github.io/NEPLg2/tutorials/getting_started/00_index.html) · [プログラム例](#プログラム例) · [実行方法](#実行方法) · [作業進捗](doc/neplg2/implementation_progress.md)

## 五つの設計原則

1. **前置記法による構文の統一**

   式、型、関数定義、制御構造に前置記法を用いる。算術演算子や比較演算子も通常の関数として扱う。引数の個数と型から式の範囲を決め、字下げでブロックの範囲を示す。

2. **オーバーロードによる関数名の統一**

   同種の操作には同じ関数名を用いる。コンパイラは引数の型と期待される結果型から、呼び出す関数を静的に決定する。

3. **関数の評価機構の統一**

   コンパイル時と実行時で関数定義を共有し、呼び出しごとに評価時点を決める。マクロは構文木や定義を操作する関数として記述する。マクロの展開、定数畳み込み、部分評価に共通の評価器を用いることを目指す。

4. **静的検査の統合**

   型、所有権、借用、effect を静的に検査する。検査で得た情報を安全性の保証とコードの最適化に利用する。

5. **処理系と生成コードの移植性**

   コンパイラの動作環境と生成コードの実行環境を独立に選択できるようにする。PC、ブラウザ、ベアメタル環境で解析処理とコード生成器を共有することを目指す。

## プログラム例

### 前置式とブロック

`add x mul 2 3` は、`x` に `2` と `3` の積を加える式である。`mul` は引数を二つ取るため、`mul 2 3` 全体が `add` の第 2 引数となる。

比較も同じ規則に従う。次の例では、`ge score 90` で点数が 90 以上かどうかを判定する。`if` は条件に応じて選択した式の値を返す。

```neplg2
#entry main
#indent 4
#target std

#import "core/math" as *
#import "std/stdio" as *

fn grade %fn i32 str \score:
    if ge score 90:
        "A"
        else:
            if ge score 70:
                "B"
                else:
                    "C"

fn main %impure fn void unit \void:
    let score %i32 85
    let label %str grade score
    println label
```

`grade` は点数を受け取って成績を返す純粋関数である。`main` は標準出力を使用するため `impure` と宣言する。この例では点数が 85 のため、`B` を出力する。

### 期待型による関数選択

型注釈 `%T e` は式 `e` の結果型を `T` に制約する。例えば、文字列を浮動小数点数に変換する [`parse`](stdlib/core/str/float/parse.nepl) には、単精度と倍精度の実装がある。

```neplg2
let text "1.25"
let single %Result f32 FloatParseError parse text
let double %Result f64 FloatParseError parse text
```

同じ `parse text` に対し、コンパイラは期待型に応じて単精度の実装と倍精度の実装を選び分ける。成功時の値の型は`single` では `f32`、`double` では `f64` となる。失敗時のエラー型はどちらも `FloatParseError` である。

## 対応環境と実装状況

| 項目 | 対応範囲 |
|---|---|
| コンパイラの動作環境 | Rust 版コンパイラを PC のコマンドラインとブラウザで利用できる。 |
| コード生成 | WebAssembly を直接生成し、WASI Preview 1 にも対応する。ネイティブコードの生成には LLVM IR を利用する。 |
| 組み込み環境 | PC 上で [Cortex-M0](examples/embedded/cortex_m0/README.md) や [RP2350](examples/embedded/rp2350/README.md) 向けにコードを生成できる。RP2350 単体でのコンパイルは開発目標である。 |
| コンパイル時評価 | Wasm 生成器は整数定数の伝播と条件分岐の簡約を行う。マクロの展開と利用者定義関数の部分評価に用いる[共通の評価器](https://github.com/neknaj/NEPLg2/wiki/compile_time_evaluation_neplg2_1)は設計段階にある。 |

## 実行方法

### ブラウザ

[Web Playground](https://neknaj.github.io/NEPLg2/) のエディタに[成績判定のプログラム](#前置式とブロック)を貼り付け、`Run` を選択する。実行結果は端末に表示される。

### コマンドライン

Rust と Cargo の導入後、リポジトリのルートから次のコマンドで [Hello World](examples/helloworld.nepl) をコンパイルして実行する。

```bash
cargo run -p nepl-cli -- --run --input examples/helloworld.nepl --target std
```

```text
Hello World!
こんにちは世界!
```

`--run` を `--check` に変更すると、プログラムの静的検査のみを行う。

## 標準ライブラリ

[標準ライブラリ](https://neknaj.github.io/NEPLg2/doc/stdlib/index.html)は、動的メモリ確保とホスト API への依存に応じて構成されている。

| モジュール群 | 主な機能 |
|---|---|
| [`core`](stdlib/core/) | 動的メモリ確保やホスト API に依存しない基本型、算術演算、比較、`Option`、`Result` |
| [`alloc`](stdlib/alloc/) | 動的メモリ確保を利用する `Vec`、`String`、各種コレクション |
| [`std`](stdlib/std/) | 標準入出力、ファイル操作、タイマーなどの共通 API |
| [`platforms`](stdlib/platforms/) | WASI、WASIX、ブラウザ、端末などの環境別実装 |

## コンパイラ基盤とセルフホスト

[セルフホストコンパイラ](stdlib/neplg2/)と[共通コンパイラ基盤](stdlib/compiler/)を NEPLg2.1 で開発している。各言語の処理系が型検査後のプログラムを共通の中間表現に変換することで、複数の言語で最適化とコード生成の処理を共有できる。

共通基盤のコード生成対象は WebAssembly、x86、AMD64、Arm、RISC-V である。対象ごとの対応命令と実機での検証範囲は[作業進捗](doc/neplg2/implementation_progress.md)に記載している。

## NEPL3 との関係

NEPLg2.1 の後継言語として構想された **NEPLg3** の開発計画は、[NEPL3](https://github.com/neknaj/NEPL3) に統合された。NEPL3 では、後継言語の実装に先立ち、括弧なしの前置記法を共有する複数のドメイン固有言語（DSL）を相互に埋め込む仕組みを検証している。

## 関連文書

| 分野 | 文書 |
|---|---|
| 言語 | [入門チュートリアル](https://neknaj.github.io/NEPLg2/tutorials/getting_started/00_index.html) · [構文](doc/neplg2/neplg21_syntax_migration_plan.md) · [引数を取らない関数](doc/neplg2/zero_arg_void_marker_spec.md) |
| 開発環境 | [Web Playground](doc/web_playground.md) · [エディタ向け解析 API](doc/lsp_api.md) · [差分検査とホットリロード](doc/neplg2/live_execution.md) |
| ライブラリ | [標準ライブラリ](https://neknaj.github.io/NEPLg2/doc/stdlib/index.html) · [GUI と TUI の仕様](doc/neplg2/gui_standard_library_spec.md) · [実行例](examples/) |
| 処理系 | [セルフホストコンパイラ](doc/neplg2/self_host_neplg21_compiler_design.md) · [共通コンパイラ基盤](doc/neplg2/compiler_infrastructure.md) · [性能比較](doc/neplg2/performance_comparison.md) |
| 開発 | [テスト手順](doc/testing.md) · [作業進捗](doc/neplg2/implementation_progress.md) |

[旧 Issue 台帳](https://github.com/neknaj/NEPLg2/tree/b4c4eda1174482fd1b7f6d3c287d8ce50f9dcee6/issues)を収録した最後のコミットは `b4c4eda1174482fd1b7f6d3c287d8ce50f9dcee6` である。現在の課題と検証結果は[作業進捗](doc/neplg2/implementation_progress.md)で管理する。
