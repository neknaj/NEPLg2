# LSP 向け解析 API（暫定）

> **注意**: 本ファイルは現行 Bootstrap 実装（`nepl-core` Rust 製コンパイラ）の公開 API を記述している。
> `kind: "fn"` などの定義種別は NEPLg2.0 の宣言キーワード体系に基づいており、
> NEPLg3 仕様（宣言は `let` に統一）とは対応が異なる。
> NEPLg3 仕様については [neplg3/spec/declarations.md](./neplg3/spec/declarations.md) を参照。

## 編集中の文書と依存先

[NEPL の言語サーバー](../nepl-lsp/src/documents.rs)は LSP の全文同期を使用する。`didOpen` で受け取った文書の版と本文を保持し、`didChange` の版が保持中の版より大きい場合に本文を置き換える。`didSave` の通知には版が含まれないため、最後に受理した本文を検査する。

`#import` の解決時は、開いている文書の未保存の本文を優先する。`didClose` でその文書の診断と保持中の本文を破棄し、次の参照からディスク上のファイルを読む。読み込みに失敗したパスも依存先として記録し、そのファイルを開いた時点で依存元を再検査する。

変更時の検査対象は変更文書と、その文書を直接または間接に参照している文書である。複数の経路から参照されていても各文書を 1 回ずつ検査する。例えば依存先の版 3 の編集によって依存元の版 8 に型エラーが生じた場合、依存元に対する `publishDiagnostics` は版 8 を示す。版 2 の変更通知が遅れて届いても結果は変わらない。

## 型検査と所有権検査

[CheckedDocument](../nepl-language/src/document.rs) はコンパイラと共通の `prepare_module_for_codegen_with_source_map` を使用し、型検査と所有権検査の診断を同じ版に対応付ける。移動後の使用では使用位置を示し、関連情報を扱えるクライアントには移動元も通知する。閉じた依存先にエラーがある場合は、依存元の診断に依存先のパスを付し、実際の位置を関連情報で示す。

ホバー、定義への移動、インレイヒント、セマンティックトークンを初めて要求した時点で、同じ読み込み結果から単相化前の型と参照先を求める。以後は本文または依存先が更新されるまで結果を再利用する。[文書同期の回帰検査](../nepl-lsp/src/document_tests.rs)は古い版の破棄、未保存の依存先、閉じた後の再読込、型と所有権の診断を扱う。

## Web 版の解析 API

`nepl-web` は字句解析、構文解析、名前解決の結果を JSON で返す。

### analyze_lex

- シグネチャ: `analyze_lex(source: string): object`
- 返却内容:
  - `stage`: `"lex"`
  - `ok`: エラー診断がなければ `true`
  - `indent_width`
  - `tokens[]`
    - `kind`
    - `value`（一部 token のみ）
    - `debug`
    - `span`
      - `file_id`
      - `start`, `end`（byte offset）
      - `start_line`, `start_col`, `end_line`, `end_col`
  - `diagnostics[]`

### analyze_parse

- シグネチャ: `analyze_parse(source: string): object`
- 返却内容:
  - `stage`: `"parse"`
  - `ok`
  - `tokens[]`
  - `lex_diagnostics[]`
  - `diagnostics[]`
  - `module`
    - `indent_width`
    - `directives_count`
    - `root`（Block/Stmt/Expr/PrefixItem の木）
    - `debug`（AST の pretty 文字列）

### analyze_name_resolution

- シグネチャ: `analyze_name_resolution(source: string): object`
- 返却内容:
  - `stage`: `"name_resolution"`
  - `ok`
  - `diagnostics[]`
  - `definitions[]`
    - `id`
    - `name`
    - `kind`（`fn` / `let_hoisted` / `param` / `fn_alias` など）
    - `scope_depth`
    - `span`
  - `references[]`
    - `name`
    - `scope_depth`
    - `span`
    - `resolved_def_id`
    - `candidate_def_ids[]`
  - `by_name`
    - 識別子名ごとの `definitions[]` / `references[]` の index

### Node での利用

`nodesrc/analyze_source.js` から呼び出せる。

```bash
node nodesrc/analyze_source.js --stage lex -i tests/functions.n.md -o /tmp/functions-lex.json
node nodesrc/analyze_source.js --stage parse -i tests/functions.n.md -o /tmp/functions-parse.json
node nodesrc/analyze_source.js --stage resolve -i tests/functions.n.md -o /tmp/functions-resolve.json
```
