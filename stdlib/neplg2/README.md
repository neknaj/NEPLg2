# NEPLg2 Self-Host Compiler

`stdlib/neplg2/` は NEPLg2.1 の現行 Rust コンパイラを NEPLg2.1 自身で再実装するための正規ソースツリーです。

このツリーは NEPLg3 の設計実験ではありません。NEPLg2.1 の `%` 型注釈、prefix 型式、`\` 関数リテラル、`void` 0 引数 marker、`#test`、Resource IR 静的検査、compiler artifact、compile-time performance 改良を正とします。

正規設計は [../../doc/neplg2/self_host_neplg21_compiler_design.md](../../doc/neplg2/self_host_neplg21_compiler_design.md) を参照します。旧 `doc/neplg2/self_host_plan.md` は NEPLg2.0 時点の historical plan です。

## 層

- `core/`: filesystem、stdio、argv に依存しない純粋な compiler core。
- `cli/`: WASI / stdlib interface を使い、入力、diagnostic 表示、artifact 書き出しを担当する CLI 層。

## Stage 0 Skeleton / S1 Foundation

Stage 0 では各 pipeline stage の所有境界だけを固定し、各ファイルに実行可能な最小 doctest を置きます。実処理の移植は `selfhost/s0-infra-span-diag` 以降の issue で、依存順を崩さず追加します。

`core/infra/span.nepl` の `SelfhostSourceSpan` は UTF-8 のバイト位置でソース範囲を表す。`core/infra/text.nepl` は行頭位置の表を保持し、バイト位置を行番号と列番号に変換する。

`core/infra/diag.nepl` で定義する診断を、構文解析、名前解決、型検査、コード生成の各段階で共有する。診断コードを列挙型 `SelfhostDiagnosticCode` で保持し、表示と JSON 出力の際に `selfhost_diag_code_name` で文字列に変換する。

`core/infra/outcome.nepl` の `outcome` は `Result .T .E` と空の診断列をまとめる。診断列のバッファは最初の追加時に確保する。`push_diagnostic`、`diagnostic_count`、`diagnostic_at`、`has_errors` は診断列と `SelfhostOutcome .T .E` の両方で使用できる。`has_errors` は診断の重大度を検査するため、処理結果が `Err` でも診断が警告のみの場合は `false` を返す。

診断追加時のメモリ確保に失敗した場合、`push_diagnostic` は古い診断列を解放する。`SelfhostOutcome` を渡した場合は、エラーの原因と元の処理結果を `DiagnosticPushError .T .E` に格納して返す。呼び出し側は追加の成否にかかわらず `into_result` で処理結果を取得できる。結果の値が領域を所有する場合は取得後に解放する。

`core/syntax/lexer.nepl` は UTF-8 ソース上のバイト範囲を各トークンに保存する。識別子と予約語は元の文字列上で比較する。`0b`、`0o`、`0x` などの接頭辞を持つ整数リテラルでは、直後の ASCII 英数字と `_` を一つのトークンに含める。`0b102` には型検査で不正な桁を報告する。

`core/syntax/escape.nepl` は字句解析と型検査でエスケープの規則を共有する。`lex_all_with_file_id` は最初のエラーのコードと半開区間を返す。`core/check/expr/literal_payload.nepl` はコード生成に必要な値を復号する。文字列中にエスケープがなければ本文を直接複製し、エスケープを含む場合は前後の区間と復号した文字を 1 個のビルダーに追記する。`nodesrc/test_selfhost_literal_payload.cts` は各メモリ確保を順に失敗させ、文字列の復号を中断した際に中間領域が全て解放されることを検査する。

`nodesrc/test_selfhost_lexer_rust_parity.cts` は Rust 版とセルフホスト版に同じ入力を与え、トークンの種類と範囲、複行文字列の本文、最初のエラーを共通の期待値と照合する。診断後の解析の継続や全ディレクティブの検査は `ISS-20260428T084929443Z-SELF-HOST-LEXER-NEEDS-FULL-RUST-TOKE-E365D38B` で扱う。

## S2 Module Layer

`core/module/loader.nepl` は filesystem 非依存の in-memory VFS と single-module load entry を提供します。`core/module/import_spec.nepl` は parser が保持した import directive を `SelfhostImportSpec` に変換し、`core/module/stdlib_map.nepl` は stdlib root / user root から VFS logical path を解決します。`core/module/graph.nepl` は root module から import closure を構築して missing module と cycle を `SelfhostDiagnostic` として返し、`selfhost_build_module_graph_with_path_map` では `core/result` と `./util` のような import を同じ graph に載せます。

## S3 Type Layer

`core/ty/ty.nepl` は `SelfhostTypeId`、`SelfhostTypeKind`、`SelfhostTypeArena` を提供します。primitive type、`i64` / `f64` の named numeric primitive、function type を arena-local stable id として登録し、function type の引数列は arena の argument table に集約します。`selfhost_type_arena_types_equal` は同じ arena 内の valid `TypeId` を構造比較し、unify / overload / checker が record inspection を重複実装しないための入口です。struct / enum / type variable / effect / layout は、Rust 実装との parity fixture を作りながら後続 issue で追加します。

### 型検査済みの式木

`core/check/expr/checked_tree.nepl` の `selfhost_checked_expr_tree_new` は空の `SelfhostCheckedExprTree` を返す。ノード、引数、式 ID の各表が領域を取得するのは最初の追加時である。`selfhost_checked_expr_tree_add_direct_call` に `Vec SelfhostCheckedArgument` を渡すと所有権が移り、表が空ならその格納領域を再利用する。`&Vec SelfhostCheckedArgument` を渡すと表に要素を複製し、呼び出し側は元の列を保持する。更新結果から `expr_id` を読み、`into_tree` で更新後の式木を受け取る。

`selfhost_checked_expr_tree_fork` は候補ごとに独立した式木を作成する。各表に元の順序で値を格納するため、複製先でも同じ ID と範囲を用いてノードと引数を参照できる。複製に失敗した場合は確保した全ての中間領域を解放し、元の木を保持する。

## S4 Mono Foundation

`core/mono/mono.nepl` は generic instance の元定義を表す `SelfhostMonoDefId`、type argument table の範囲を表す `SelfhostMonoTypeArgRange`、cache lookup 用の `SelfhostMonoInstanceKey`、instance table index の `SelfhostMonoInstanceId`、登録済み cache entry を表す `SelfhostMonoInstanceRecord`、cache owner を表す `SelfhostMonoInstanceCache` を提供します。未割り当て状態は invalid sentinel ではなく `Option SelfhostMonoInstanceId` で表します。cache storage は `Vec SelfhostMonoInstanceRecord` の typed owner として保持し、lookup / intern は seed だけではなく full key equality で同一 instance を判定します。`intern` は invalid key を cache storage へ入れず、`SelfhostMonoInstanceCacheInternError::InvalidKey` と storage failure を typed enum で分けます。`selfhost_mono_instance_key_seed` は name mangling / cache bucket 用の deterministic seed です。trait impl lookup、HIR 複製、hash bucket 化は後続 issue で追加します。

## S6 CLI Boundary

`cli/args/types.nepl` は CLI driver / reporter / parser が共有する `SelfhostCliTarget`、`SelfhostCliEmitSet`、`SelfhostCliOptions` などの public option 型を提供します。`cli/args/classify.nepl` は argv token / option value の有限集合を hash dispatch と enum `match` で分類します。`cli/args/emit.nepl` は `--emit` の artifact set 合成、comma 区切り parser、emit 判定 helper を提供します。`cli/args/options.nepl` は parser state から `SelfhostCliOptions` を構築し、CLI option model を core compile option へ変換します。`cli/args/parse.nepl` は argv index 走査と usage error state machine を担当し、`cli/args/predicates.nepl` は target/error enum predicate を担当します。`cli/args.nepl` は既存 import path の compatibility facade として `args/types`、`args/emit`、`args/options`、`args/parse`、`args/predicates` を `pub #import` で再 export します。`cli/reporter.nepl` は診断の表示と JSON 出力を担当します。`cli/driver.nepl` は VFS と parsed options を受け取り、core pipeline の root load result を exit code と diagnostics に正規化します。`cli/file_io.nepl` は `std/fs` 依存を閉じ込め、root source の checked read から VFS への登録と text / binary artifact write を担当します。driver の artifact slice では、この file_io boundary を呼び出すだけにします。

### 診断の変換と出力

`render_human` と `render_json` は `&SelfhostDiagnostic` と `&SelfhostDiagnostics` の両方を受け取り、`Result str StdErrorKind` を返す。JSON の場合、診断 1 件はオブジェクト、診断列は配列で表す。空の診断列は表示用には空文字列、JSON では `[]` となる。

既存の `StringBuilder` に追記する場合は `append_human` または `append_json` を使う。全件を同じビルダーに追記し、途中で確保に失敗した場合はビルダーを解放して最初のエラーを返す。診断列の所有権は呼び出し側が保持する。

`write_human_stderr` と `write_json_stdout` は診断、診断列、`&SelfhostCliDriverResult` を借用できる。変換に成功した後にビルダーの使用範囲を直接出力し、書き込みの成否にかかわらずビルダーを解放する。診断と診断列の処理は `neplg2/cli/reporter`、ドライバーの処理結果に対する操作は `neplg2/cli/driver` から取り込む。

## 検証

```powershell
node nodesrc/tests.js -i stdlib/neplg2 --no-tree -o tmp/neplg2-selfhost-placeholder.json -j 2
node nodesrc/test_selfhost_lexer_rust_parity.cts
node --test nodesrc/test_selfhost_lexer_scans.cts nodesrc/test_selfhost_literal_payload.cts
node nodesrc/tests.js -i tests/stdlib/neplg2_call_reduce.n.md --assert-io --no-tree -o tmp/neplg2-call-reduce.json -j 1
node nodesrc/tests.js -i stdlib/neplg2 -i tests/stdlib/neplg2_lexer.n.md --no-tree -o tmp/neplg2-lexer-foundation-focused.json -j 1
node nodesrc/tests.js -i stdlib/neplg2 -i tests/stdlib/neplg2_text.n.md --no-tree -o tmp/neplg2-source-text-focused.json -j 1
node --test nodesrc/test_selfhost_outcome.cts nodesrc/test_selfhost_checked_tree.cts
node nodesrc/tests.js -i stdlib/neplg2 -i tests/stdlib/neplg2_diag_outcome.n.md --no-tree -o tmp/neplg2-diag-outcome-focused.json -j 1
node nodesrc/tests.js -i tests/stdlib/neplg2_module_graph.n.md --no-tree -o tmp/neplg2-module-graph-focused.json -j 1
node nodesrc/tests.js -i tests/stdlib/neplg2_stdlib_map.n.md --no-tree -o tmp/neplg2-stdlib-map-focused.json -j 1
node nodesrc/tests.js -i tests/stdlib/neplg2_type_arena.n.md --no-tree -o tmp/neplg2-type-arena-focused.json -j 1
node nodesrc/tests.js -i tests/stdlib/neplg2_mono.n.md --no-tree -o tmp/neplg2-mono-focused.json -j 1
node nodesrc/tests.js -i tests/stdlib/selfhost_cli_file_io.n.md --no-tree -o tmp/selfhost-cli-file-io-focused.json -j 1
node nodesrc/tests.js -i tests/stdlib/selfhost_cli_reporter.n.md -i tests/stdlib/selfhost_cli_driver.n.md --assert-io --no-tree -o tmp/selfhost-reporter.json -j 1
node --test nodesrc/test_selfhost_cli_reporter.cts nodesrc/test_text_escape.cts
```
