# WASI コマンドの終了コードと NEPL の返り値

`#target std`、`#target wasi`、`#target wasix` のモジュールは、NEPL の入口を `main` として公開し、WASI コマンド用に引数も返り値も持たない `_start` を公開する。例えば `main` が `7` を返すと、ホストから直接呼び出した `main` は `7` を返し、`_start` は `wasi_snapshot_preview1.proc_exit(7)` で実行を終了する。どちらの呼び出しも標準出力には何も書かない。

## 何を終了コードとみなすか

[コード生成](../../nepl-core/src/codegen_wasm/command.rs)は、Wasm の値型に変換する前の NEPL の返り値型を参照する。`bool` も `i32` も Wasm では `i32` になるため、Wasm 上のシグネチャだけで判定すると、真を返したプログラムが終了コード 1 で失敗する。

| NEPL の入口の結果 | ホストが `_start` を呼んだときの動作 |
|---|---|
| `i32` の 0 | 呼び出し元へ戻る。終了コードは 0 になる。 |
| `i32` の非ゼロ値 | 値を `proc_exit` に渡す。ホストが返った場合は `unreachable` で停止する。 |
| `unit` | 入口をそのまま `_start` として公開する。 |
| その他の返り値 | 入口を一度呼び、返り値を破棄する。 |
| 実行中のトラップ | 呼び出しが中断する。終了コードは得られない。 |

`#target core` と `#target wasm` はこの変換の対象外である。WASI の関数を追加せず、従来の入口の返り値を保持する。WASI コマンドでは引数を必要とする入口を拒否する。引数列は標準ライブラリを介して取得する。

## どの入口を検査するか

[文書テスト](../../tests/compiler/wasi_entry.n.md)の `exit_code` はコマンドの終了コードを指定する。`ret` は `main` を直接呼び出せる実行環境で NEPL の返り値を検査する。例えば `proc_exit 9` の後に `2` を返す式があっても、実行はそこに到達しない。1 回の検査で両方の入口を実行すると、出力やファイルの更新も 2 回生じる。各検査では目的に応じた入口を 1 回だけ呼び出す。

[Node.js の実行処理](../../nodesrc/run_test.js)は [wasi.start](https://nodejs.org/api/wasi.html#wasistartinstance) で終了コードを取得する。[CLI](../../nepl-cli/src/main.rs) と [Web Worker](../../web/src/runtime/worker.ts) は `proc_exit` による終了と Wasm のトラップを区別する。Wasmer のコマンドを起動する場合はプロセスの終了コードを取得する。移植性を要する検査では 0〜255 を用いる。

Wasmer の標準エラー出力にはプログラムの出力と実行環境の診断が混在する。現行の検査器は `RuntimeError` と Wasm の呼び出し位置を組み合わせてトラップを識別する。同じ形式の文字列をプログラムが出力した場合には判別できない。[Wasm の直接検査](../../nodesrc/test_wasi_command.cts)は `proc_exit` の引数、呼び出し回数、明示した外部関数との重複、入口の型を独立に照合する。

## LLVM の戻り値とプロセスの終了状態

[Linux の `wait`](https://man7.org/linux/man-pages/man2/wait.2.html) で取得できる正常終了時の値は下位 8 ビットである。[Windows の `GetExitCodeProcess`](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getexitcodeprocess) は終了状態を 32 ビットの `DWORD` として返す。例えば次の 4 件は、Linux の終了状態だけで区別すると 2 組に縮約される。

| NEPL の `i32` | Linux の終了状態 | Windows の終了状態 |
|---:|---:|---:|
| 256 | 0 | 256 |
| −2147483648 | 0 | 2147483648 |
| 2147483647 | 255 | 2147483647 |
| −1 | 255 | 4294967295 |

[LLVM の文書テスト](../../nodesrc/tests.js)で `ret` を指定すると、`--test-mode --llvm-test-entry` で起動関数を `nepl_test_main` として出力する。[テスト用の入口](../../nodesrc/llvm_test_main.c)はこの関数を 1 回呼び、戻り値をリトルエンディアンの 4 バイトでテストごとの作業領域に記録してから、同じ値を返す。検査器は記録の長さと終了状態の整合性を確認し、符号付きの値を期待値および Wasm の戻り値と照合する。記録が欠落した場合は検査に失敗する。標準入出力は検査対象のプログラムが使用する。

`exit_code` だけを指定した場合と `should_panic` を指定した場合は、通常のコマンドを実行する。[境界値の検査](../../tests/compiler/llvm_return.n.md)と[記録の欠落・不整合の検査](../../nodesrc/test_llvm_runner_return_value.js)を分け、プロセスの終了と関数からの復帰を区別する。

## 並行検査の完了条件

[文書テストの実行器](../../nodesrc/tests.js)は、実行前に各処理系の対象を確定する。Wasm のワーカーには一度に 1 件を割り当てる。制限時間を超えると、その割り当てを解除して時間切れを記録する。解除後に届いた以前の完了通知は、次のテストの成否や制限時間に影響しない。実行器を切り替える場合も、完了済みのテストを再実行しない。集計時には、予定したテスト ID とその出現回数が結果に一致するかを確認する。両処理系の実行結果の比較は、この確認の後に行う。

[LLVM 用のコンパイラ](../../nodesrc/llvm_cli.cts)は非同期にビルドし、同時に動作する Wasm の通知を受け付ける。[Cargo のメッセージ](https://doc.rust-lang.org/cargo/reference/external-tools.html#compiler-messages)から実行ファイルを特定し、同じディレクトリ内に検査ごとの複製を置く。これにより Windows で別の検査がビルドを開始しても、実行中のファイルを置換せずに済む。全ワーカーの終了時に複製を削除する。

`NEPL_LLVM_CLI_PROFILE` は NEPL コンパイラの Rust ビルドに適用する。既定値は `debug`、最適化したコンパイラを使用する場合は `release` を指定する。生成した LLVM IR に適用する最適化の設定は `NEPL_LLVM_OPT_LEVEL` である。各テストの制限時間は `NEPL_TEST_CASE_TIMEOUT_MS` で指定する。

[遅延通知と重複通知の検査](../../nodesrc/test_tests_worker_results.cts)では、先行するテストが時間切れになった後の正常な結果と、後続のテストが時間切れになる場合を区別する。[コンパイラの並行使用の検査](../../nodesrc/test_llvm_cli.cts)では、一方の検査が失敗しても他方が同じ実行ファイルを使い続けられることを確認する。

## コンパイラのトラップ

`compile_fail` が検査するのは、コンパイラが入力を拒否したときの診断である。コンパイラ自身がトラップした場合は `status` を `error`、`compiler_trapped` を `true` として記録する。生成したプログラムが実行時にトラップする `should_panic` とは区別する。

[実行器](../../nodesrc/run_test.js)はトラップの発生後にコンパイラの統計を取得しない。Wasm の停止時には Rust の借用が残る場合があり、同じインスタンスへの再入は最初のエラーと無関係な例外を発生させる。[並行検査](../../nodesrc/test_tests_worker_results.cts)では該当する Worker を終了し、別の Worker に残りの検査を割り当てる。[同一プロセスでの検査](../../nodesrc/test_run_test_compiler_trap.cts)では、次の入力を処理する前にコンパイラのインスタンスを再生成する。

## テストで使用する標準ライブラリ

`NEPL_STDLIB_ROOT` に、`core` や `alloc` を含むディレクトリを指定する。相対パスの基準は作業ディレクトリである。`nodesrc/tests.js` はこの指定を Wasm 版と LLVM 版の両方に適用する。`--with-stdlib` を指定した場合は、同じディレクトリから文書テストを収集する。`nodesrc/cli.js` もローカルの標準ライブラリを使用するコンパイルでこの指定を参照する。

Wasm 版は、ディレクトリを明示した場合に、その内容を仮想ファイルシステムに読み込む。指定したディレクトリが存在しない場合は読み込みに失敗する。`compile_fail` の判定対象はコンパイラが入力に対して報告するエラーである。[同名モジュールを切り替える検査](../../nodesrc/test_run_test_stdlib_root.cts)では、同じプロセスから二つの標準ライブラリを交互に指定し、各版の実行結果を照合する。
