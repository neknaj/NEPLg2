# SQLite のメモリ内処理の比較

## 計測条件

[SQLite 3.55.0](https://www.sqlite.org/releaselog/3_55_0.html) の同じ `sqlite3.c` と[測定用の C コード](sqlite-browser.c)を Clang の `-O3` でコンパイルする。両対象とも [`SQLITE_OS_OTHER=1`](https://sqlite.org/compile.html#os_other) でファイル操作を拒否する共通の VFS を登録する。単一スレッドとし、`SQLITE_TEMP_STORE=3` で一時データもメモリに置く。VFS はこの測定専用で、乱数、時計、待機を利用する SQL を扱わない。

初回は SQLite 本体の初期化を含む。毎回、新しい [`:memory:` データベース](https://sqlite.org/inmemorydb.html)を開く。再帰共通テーブル式で顧客 1,024 件と注文 100,000 件を作成し、注文番号が 17 の倍数の注文に 75 を加算する。顧客番号と金額の複合索引を作成してコミットする。金額が 20,000 以上の注文を顧客と結合し、地域別に件数、合計、最大値を求める。合計の降順、同額なら地域番号の昇順に並べ、結果を C の配列に格納して接続を閉じる。

| 項目 | Windows | Chrome |
|---|---|---|
| 対象 | x86_64-pc-windows-msvc | wasm32-wasip1 |
| 実行 | 64 ビットの実行ファイル、Windows の C ランタイム | V8 による 32 ビットの Wasm、wasi-libc |
| 計時 | [QueryPerformanceCounter](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps) | 分離したページの [performance.now](https://developer.mozilla.org/en-US/docs/Web/API/Performance/now) |
| 計時区間 | C の `run` の呼び出し | JavaScript から Wasm の `run` への呼び出し |

Wasm は [wasi-sdk](https://github.com/WebAssembly/wasi-sdk) の [`crt1-reactor.o`](https://github.com/WebAssembly/wasi-libc/blob/main/libc-bottom-half/crt/crt1-reactor.c) とリンクする。Chrome のインスタンス化後に `_initialize` を 1 回呼び出す。ビルド時と実行時に Wasm のインポートを検査する。ポインター幅、メモリの確保方法、コード生成、V8 による実行時最適化は対象ごとに異なる。この結果の範囲は、この SQL と設定によるメモリ内処理に限る。

## 再現手順

Windows x64、Clang、MSVC のリンク環境、Rust 付属の `rust-lld`、wasi-sdk の sysroot、Node.js 24、`web` の依存パッケージ、Google Chrome を用意する。[公式の配布物](https://www.sqlite.org/2026/sqlite-amalgamation-3550000.zip)の SHA3-256 は `d1ae05ff834bde94ce8d795034d3727ea12fae09711b96703539ba580b824214` である。展開後の `sqlite3.c` と `sqlite3.h` の SHA-256 を各コマンドで照合する。SQLite 本体はリポジトリに含めない。

```powershell
$env:SQLITE_ROOT = 'tmp/sqlite-amalgamation-3550000'
$env:WASI_SYSROOT = 'tmp/wasi-sysroot-27.0'
$out = 'tmp/benchmarks/sqlite'
node benchmarks/sqlite-browser.mts build $out
node benchmarks/sqlite-browser.mts verify $out
node benchmarks/sqlite-browser.mts measure $out
```

`CHROME_PATH` で Chrome の実行ファイルを指定できる。CPU を固定する場合は親プロセスの割り当てを事前に設定する。`NEPL_BENCH_AFFINITY` に期待するマスクを 16 進数で指定すると、Node.js、Windows 実行ファイル、Chrome、レンダラーの割り当てを照合する。

## 出力と検証

`verify` は各対象で 1 回実行する。`measure` は初回の後に予備実行 2 回と反復 8 回を行う。回数は `NEPL_BENCH_WARMUP` と `NEPL_BENCH_ROUNDS` で変更できる。各対象でプロセスを維持し、Chrome は同じ Wasm インスタンスを使う。反復ごとに実行順を入れ替える。

計時を終えてから、[JavaScript の集計](sqlite-browser.mts)で独立に求めた 64 行 4 列の値と順序を毎回検証する。入力の読み込み、結果の転送、検証は計時区間の外に置く。`build.json` は生成条件とハッシュ、`verify.json` と `measure.json` は検証済みの出力と各試行を記録する。`startup` に起動、ページの準備、Wasm のコンパイル、インスタンス化、初期化の時間を記録する。`stats` の中央値、最小値、最大値は反復だけから求める。値の単位はミリ秒である。
