# 多言語のコンパイル時間と実行時間

## 測定範囲

- [Rust 版とセルフホスト版の比較](selfhost/README.md)では同じ純粋関数をコンパイルし、生成した Wasm の実行時間と呼び出し費用を測定する。対象は `#target core` である。
- [演算の比較](run.mts)では引数をソースに埋め込み、標準入出力を省く。NEPL の Wasm 直接生成、NEPL の LLVM IR を Clang で最適化した Wasm、C、Rust を同じ V8 で実行する。コンパイル、インスタンス化と呼び出しを分ける。JavaScript の再帰計算は参考値である。
- [標準出力の比較](stdio/run.mts)ではソースの読み込み、処理系の起動、必要なリンク、生成物の保存を計時する。実行は別プロセスで測る。終了コードと、CRLF を LF に変換した後の UTF-8 出力を照合する。入出力にはパイプを使う。画面の描画時間は含まない。
- 演算と標準出力の比較で使う NEPL、C、Rust の Wasm は WASI Preview 1 を対象とする。C のリンクは wasi-sdk の sysroot と Rust 付属の rust-lld を使う。Rust は [wasm32-wasip1](https://doc.rust-lang.org/rustc/platform-support/wasm32-wasip1.html) に同梱された libc を用いる。実行は同じ Wasmtime を使う。C と Rust のホスト向け実行ファイルは直接起動する。
- JavaScript の事前変換は Node.js で [vm.Script.createCachedData](https://nodejs.org/api/vm.html#scriptcreatecacheddata) を呼び、コードキャッシュを保存する。V8 に `--no-lazy` を指定する。Python は [py_compile](https://docs.python.org/3/library/py_compile.html) を使ってバイトコードを保存する。両者とも実行時間の計測には元のソースを使い、生成物も別に実行して出力を検査する。キャッシュ生成時間は通常の実行に加算しない。
- 初回は別に記録する。各回で処理系の起動順を循環させ、予備実行後の中央値と範囲を比較する。OS のファイルキャッシュは保持する。専有計測では他のビルド、検査、計時を同時に実行しない。

## 入力と照合値

| 課題 | 入力 | 照合値 |
|---|---|---:|
| [英語と日本語の出力](../examples/helloworld.nepl) | 固定文字列 | 2 行 |
| [二分再帰の Fibonacci](recursive-fibonacci/main.nepl) | 35 | 9,227,465 |
| [fannkuch-redux](fannkuch-redux/main.nepl) | 7 | 29,200 |
| fannkuch-redux | 10 | 9,369,126 |
| fannkuch-redux | 12 | 507,910,465 |

fannkuch-redux は [Benchmarks Game の仕様](https://benchmarksgame-team.pages.debian.net/benchmarksgame/description/fannkuchredux.html)の順序で順列を列挙する。反転回数の交互和を 128 倍し、最大反転回数を加えて一つの返り値とする。入力 7 は [公開出力](https://benchmarksgame-team.pages.debian.net/benchmarksgame/download/fannkuchredux-output.txt)の 228 と 16 に対応する。NEPL、C、Rust は順列を 64 ビット整数に格納し、JavaScript と Python は配列を使う。コンパイラによる定数の伝播、入力の扱い、ランタイムの最適化が異なる。公開ランキングの再現や言語一般の評価には使用しない。

## 再現手順

リポジトリのルートから実行する。Node.js 24、Rust、Clang と Python 3 を使う。標準出力の比較には Wasmtime と [wasi-sdk](https://github.com/WebAssembly/wasi-sdk) の sysroot が必要である。PowerShell では `WASI_SYSROOT` に展開したディレクトリの絶対パスを指定する。CLI のパスは `NEPL_CLI`、コンパイラ等は `CLANG`、`RUSTC`、`PYTHON`、`WASMTIME` で変更できる。

```powershell
rustup target add wasm32-unknown-unknown wasm32-wasip1
cargo build --locked --release -p nepl-cli -j 2
node benchmarks/run.mts recursive-fibonacci 35
node benchmarks/run.mts fannkuch-redux 7
node benchmarks/run.mts fannkuch-redux 10
node benchmarks/run.mts fannkuch-redux 12
$env:NEPL_BENCH_ROUNDS = '7'
node benchmarks/stdio/run.mts tmp/benchmarks/stdio hello fib f7
```

出力先は計測専用のディレクトリを指定する。各コマンドは同名のソースと生成物を更新する。`stdio/run.mts` の `f10`、`f12` は実行時間が長いため、各生成方法で 1 回ずつ照合する。コンパイルに限る場合は `NEPL_BENCH_COMPILE_ONLY=1` を指定する。

## 測定記録

[2026 年 12 月 28 日の測定値](results/2026-12-28.json)の時刻は UTC、時間は ms、サイズはバイト単位である。[性能比較](../doc/neplg2/performance_comparison.md)では日本時間で表記した。

| キー | 内容 |
|---|---|
| coreExecution | 各生成物の初回、予備実行、反復時の呼び出し時間 |
| coreCompile | 標準入出力を含まないソースのコンパイル時間と各ツールの内訳 |
| stdioCompile | std のみ、未使用の import、個別モジュール、標準出力、既定の prelude の比較 |
| stdioStages | 段階別のログ出力を有効にした独立の試行 |
| languageCompile | 標準出力を含む 5 言語の生成時間 |
| languageRun | 標準出力を含む 5 言語の起動、計算、終了までの時間 |

`firstRound` が −1 の場合、配列の先頭が初回である。`core` と `std` は対象だけを切り替え、`import` は `std/stdio` を読み込む。`print` は `std/stdio/print`、`out` は `std/stdio` の `println` を使う。`normal` は `out` と同じ処理に既定の prelude を加える。各段階の中央値は個別に算出する。内訳に重複する区間があるため、各段階を合計して総時間を算出しない。

## コア数とコンパイルの並列度

[Windows 用の比較](cores.py)は `GetLogicalProcessorInformationEx` で物理コアと Windows の EfficiencyClass を確認する。同一クラスの各物理コアから論理 CPU を 1 個だけ選ぶ。子プロセスも [プロセスの affinity](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-setprocessaffinitymask) を継承する。

```powershell
python benchmarks/cores.py session tmp/benchmarks/session --single 0x400 --multiple 0x4444 --rounds 4
python benchmarks/cores.py batch tmp/benchmarks/batch --single 0x400 --multiple 0x4444 --rounds 4 --names nepl c rust js py
```

マスクは 2026 年 12 月 28 日に使用した PC の例である。実行環境のコア構成に合わせて指定する。出力先は計測専用とし、実行ごとに分ける。

- `session` は [Hello World](../examples/helloworld.nepl) を [コンパイルの反復測定](../nodesrc/measure_compile_loop.cts) に渡す。Web 版は Node.js 上で Web 配布版のコンパイラ Wasm を読み込み、同じ `CompilerSession` を維持する。CLI は各回で起動する。初回、英語の 1 文字を置換した場合、同じ入力を再度与えた場合の出力を検査する。Web 版のセットアップにはファイルの読み込み、Wasm のインスタンス化とセッション作成を含め、各回のコンパイル時間と分ける。`--base-web` と `--base-cli` には比較元の配布ディレクトリと CLI の実行ファイルを指定できる。
- `batch` は 1 件の Hello World と 4 件の独立したソースを測る。4 件は Hello World、Fibonacci 35、fannkuch-redux 7、同 10 である。1 コアでは 4 件を順番に処理し、4 コアでは 4 件を並列に処理する。1 件の測定は指定したコア集合で 1 ジョブだけを動かす。生成した Wasm を全バイト比較し、最終生成物を実行して出力を照合する。1 件内の並列化と、独立した複数件の同時処理を区別する。
- 各構成の最初の 1 組は集計から除く。時刻は UTC、時間は ms で記録する。計測中は同じ PC で他のビルドと検査を行わない。

[同日のコア別測定](results/2026-12-28-cores.json)に、各条件の全試行を記録した。session は初回、編集、同一入力を区別し、同じ値が続く件数を一つにまとめた。stages は CLI の段階別計測を有効にした 1 コアの別試行である。batch の初版は言語の順序と構成の並びが連動していた。現行の比較では各言語で 4 組ごとに全構成が 1 回ずつ先頭になる。

実行環境は Python 3.10 以上、64 ビット Windows、単一の CPU グループを前提とする。batch は対象を絞った場合も全言語の計測環境と WASI_SYSROOT を用意する。標準出力を含まない 4 入力を反復ビルドする場合は `node benchmarks/run.mts --repeat-builds tmp/benchmarks/compile` を実行する。各経路で 9 回分の Wasm を初回の生成物とバイト単位で照合する。

## Windows と Chrome での計測

### 共通の準備

リポジトリのルートから Windows x64 の PowerShell で実行する。Node.js 24 と Google Chrome を使う。Chrome は `web` の Playwright から起動する。実行ファイルは `CHROME_PATH` で指定できる。各例は次の出力先を共有する。

```powershell
$out = (New-Item -ItemType Directory -Force -Path 'tmp/benchmarks/browser').FullName
npm.cmd --prefix web ci
$env:NEPL_BENCH_ROUNDS = '8'
$env:NEPL_BENCH_WARMUP = '2'
```

計時中はほかのビルドや検査を止める。各処理系の起動、Chrome との通信、結果の保存は計時区間の外に置く。初回と予備実行を除いた反復の中央値と範囲をミリ秒で示す。実行環境を比較する場合は、処理内容と入力が同じ組の値を使う。

[演算の測定記録](results/2026-12-28-runtime.json) の `normal` と `idle` は、起動元の通常優先度と低優先度の別を示す。実測時の CPU マスクは `0x400` である。条件を固定する場合は、測定専用の PowerShell で実行前に次を設定する。マスクは使用する CPU に合わせて選ぶ。別条件の出力先は分ける。

```powershell
$process = Get-Process -Id $PID
$process.ProcessorAffinity = [IntPtr]0x400
$process.PriorityClass = 'Normal'
$env:NEPL_BENCH_AFFINITY = '0x400'
```

低優先度の試行では `PriorityClass` に `Idle` を指定する。`NEPL_BENCH_AFFINITY` は Rust、SQLite、Web 版コンパイラの測定器が各プロセスの CPU マスクを照合するための値である。

### Rust と SQLite

[Rust](rust-browser.mts) は同じソースを Windows x64 と `wasm32-unknown-unknown` 向けに `-Copt-level=3` で生成する。[SQLite](sqlite-browser.mts) は [3.55.0 の公式ソース](https://www.sqlite.org/2026/sqlite-amalgamation-3550000.zip) を Clang の `-O3` で両対象に変換する。MSVC のリンク環境、Rust 付属の `rust-lld` と wasi-sdk の sysroot を使う。パスは展開先に合わせる。

```powershell
node benchmarks/rust-browser.mts build "$out/rust"
node benchmarks/rust-browser.mts verify "$out/rust"
node benchmarks/rust-browser.mts measure "$out/rust"

$env:SQLITE_ROOT = 'tmp/sqlite-amalgamation-3550000'
$env:WASI_SYSROOT = 'tmp/wasi-sysroot-27.0'
node benchmarks/sqlite-browser.mts build "$out/sqlite"
node benchmarks/sqlite-browser.mts verify "$out/sqlite"
node benchmarks/sqlite-browser.mts measure "$out/sqlite"
```

[共通の測定器](browser-runner.mts) はソースと生成物のハッシュを `build.json` と照合する。`verify` は両環境で 1 回ずつ検査する。`measure` は入力ごとに起動したプロセスと Wasm インスタンスを維持し、初回、予備 2 回、反復 8 回を実行する。`measure.json` の `results` には入力ごとに起動と Wasm の準備時間、各試行、集計を記録する。中央値と範囲には `phase` が `repeat` の `msPerCall` を使う。

| 対象 | 1 回の計時範囲 | 検査方法 |
|---|---|---|
| Rust | 共通の計算関数に実行時引数を渡す。Fibonacci 35 と fannkuch-redux 7、10 を対象とする。7 の予備と反復では 256 回分をまとめ、経過時間を 256 で割る。 | すべての戻り値の 32 ビット和を、入力の照合値と呼び出し回数の積の下位 32 ビットと照合する。 |
| [SQLite のメモリ内処理](sqlite-browser.md) | 毎回新しい DB を開き、顧客 1,024 件と注文 10 万件を作成する。更新、索引作成、結合、地域別集計、並べ替え、結果の配列への格納、接続の終了までを含む。 | 計時後に出力を取り出し、JavaScript で独立に求めた 64 行 4 列の値と順序を照合する。 |

### JavaScript、Python と TypeScript

[演算の測定器](managed-browser.mts) と [TypeScript の測定器](typescript-browser.mts) には次のパッケージを使う。比較用の TypeScript は `lib/typescript.js` を含む版を専用のディレクトリに置く。Python の比較には Windows の CPython も必要である。

```powershell
New-Item -ItemType Directory -Force -Path "$out/packages" | Out-Null
npm.cmd --prefix "$out/packages" install --no-save --package-lock=false pyodide@0.29.5 typescript@5.9.3
$env:PYODIDE_ROOT = "$out/packages/node_modules/pyodide"
$env:TYPESCRIPT_ROOT = "$out/packages/node_modules/typescript"
node benchmarks/managed-browser.mts "$out/js.json" --language js --rounds 10 fib f7 f10
node benchmarks/managed-browser.mts "$out/py.json" --language py --rounds 4 f7 fib f10
node benchmarks/typescript-browser.mts "$out/ts.json" --rounds 6
```

各 JSON の `samples` では `round = -1` が初回、0 以降が反復である。各組は実行順を交互に入れ替える。

- JavaScript は Node.js と Chrome、Python は Windows の CPython と Chrome の Pyodide で同じ関数を呼び出す。`fib` は Fibonacci 35、`f7` と `f10` は fannkuch-redux 7 と 10 を表す。プロセスとページを維持して入力を順に切り替え、入力ごとの最初の呼び出しを初回とする。関数の呼び出しだけを測り、毎回戻り値を照合する。
- TypeScript は Node.js と Chrome に同じコンパイラと仮想ファイル群を渡し、SHA-256 を照合する。対象は `web/src` の `.spec.ts` を除く TypeScript ファイルで、既存の `@ts-nocheck` を維持する。初回は `MIN_WINDOW_WIDTH` を 160 に設定し、反復ごとに 1 増やす。新しい `Program` の作成、診断の取得、メモリへの出力を測る。読み込んだファイル一覧、診断、出力名と全文を両環境で比較し、変更した値の出力も検査する。型不一致による TS2322 の検査結果は `diagnosticCheck` に分ける。

### セルフホスト版コンパイラ

[Windows と Chrome の比較](selfhost/platform.md) は、上記の `release` 版 `nepl-cli` と Clang を使う。Windows 版は LLVM IR を Clang の `-O3` でコンパイルし、Chrome 版は Wasm を直接生成する。測定値はコード生成方式と実行環境の両方の影響を受ける。

```powershell
node benchmarks/selfhost/platform.mts "$out/selfhost" build
node benchmarks/selfhost/platform.mts "$out/selfhost" run
```

`build` は参照用の `neplc.wasm` が生成したプログラムを実行して、各引数の期待値を検査する。`run` で測る 1 回は、二分再帰、平方和、高階関数の計 24 入力を一巡する時間である。解析、型検査、共通 IR の構築、Wasm 生成に加え、参照値との全バイト比較とバッファの解放を含む。毎回、成功件数と入力数の一致を確認する。`run.json` の `round` は −3 が初回、−2 と −1 が予備、0 以降が反復である。予備は 2 回固定で、反復回数は `NEPL_BENCH_ROUNDS` で指定する。

### Chrome 上の Rust 版コンパイラ

[Web 版の測定器](compiler/browser.mts) は Trunk の配布物を Chrome で初期化する。入力は UTF-8 の原文と、Unicode スカラー値を一つだけ挿入、削除、置換した版の組である。次の例では英語の出力の末尾を置換する。

```powershell
trunk build
$entry = 'examples/helloworld.nepl'
$edited = "$out/hello-edit.nepl"
$text = Get-Content -LiteralPath $entry -Raw -Encoding utf8
$text = $text.Replace('println "Hello World!"', 'println "Hello World?"')
[System.IO.File]::WriteAllText($edited, $text, [System.Text.UTF8Encoding]::new($false))
$env:NEPL_BENCH_ROUNDS = '3'
node benchmarks/compiler/browser.mts dist $entry $edited "$out/compiler"
```

`result.json` の `samples` に、同じ仮想パスと `release` 設定での `compile_source_with_vfs_and_profile` の呼び出し時間を記録する。セッションの作成、キャッシュ統計の取得、Wasm の検証と転送は計時区間の外に置く。

| `phase` | 入力とセッション | 上記の例での回数 |
|---|---|---:|
| `first` | 最初のセッションで原文を処理する。 | 1 |
| `fresh` | `NEPL_BENCH_ROUNDS` の回数だけ新しいセッションで原文を処理する。 | 3 |
| `edit` | 最後のセッションを維持し、編集後の入力を処理する。 | 1 |
| `repeat` | 同じセッションで編集後の入力を再度処理する。 | 1 |

全生成物を Chrome と転送先の Node.js で `WebAssembly.validate` に渡す。原文の生成物を初回の生成物と、編集後の生成物を独立した新規セッションで生成した参照値と全バイト照合する。生成した Wasm と各試行のキャッシュ統計を保存する。

## Web エディタの解析と実行準備

`trunk build --release --public-url /NEPLg2/` の後、リポジトリのルートで次のコマンドを実行する。

```sh
node benchmarks/compiler/editor.mts 3 gui_counter fib helloworld
```

[測定プログラム](compiler/editor.mts)は、同じコンパイラの汎用 API とエディタ用 API を各 3 回測定する。各組で呼び出し順を入れ替え、各 API を別の Node.js プロセスで実行する。初回と、同じセッションで文末にコメントを追記した直後を区別する。出力の JSON にはコンパイラ、入力、生成した Wasm のハッシュと、各段階の所要時間を記録する。入力、Wasm、字句、ハイライト、診断のいずれかが異なる場合は測定を中止する。

`ms.total` は解析、Wasm の生成とモジュールへの変換、エディタの表示データの作成、`structuredClone` による複製の合計である。コンパイラの読み込み、Worker の待ち時間、画面描画、生成したプログラムの実行は含まない。

## Web 版コンパイラのビルド間比較

[比較用プログラム](compiler/variants.mts)は、同じ入力から同じ Wasm を生成する複数の配布物を Node.js 上で比較する。上の Chrome 用の例と同じ原文と編集後のファイルを使う。出力先は試行ごとに新しいディレクトリを指定する。

```powershell
$env:NEPL_BENCH_ROUNDS = '3'
node benchmarks/compiler/variants.mts debug $entry $edited "$out/variants" dist-before dist-after
```

各組の先頭を順に交替する。全ビルドを同じ回数だけ先頭にするには、試行回数をビルド数の倍数とする。試行ごとに独立したプロセスで配布物を読み込む。`initMs` はファイルの探索と読み込み、JavaScript の読み込み、Wasm の初期化に要した時間である。ネットワーク転送とプロセスの起動時間を含まない。

`first` は初回、`fresh` は同じプロセスの新規セッション、`edit` はそのセッションでの編集、`repeat` は編集後の同一入力、`independent` は編集後の入力をさらに別のセッションで処理した結果である。各時間にはコンパイラの API 呼び出しだけを含める。繰り返し時の実行環境の最適化とセッション内の再利用を区別するため、5 区間を個別に記録する。

各試行の入力と配布物の同一性を検査する。生成した Wasm は入力ごとに全バイトを照合する。一致した場合に限り `results.json` を出力する。意味のある編集の影響を測る場合は、原文と編集後の出力が異なることも確認する。
