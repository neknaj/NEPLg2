# 呼び出しとオーバーロードの移行

[作業進捗 C06](implementation_progress.md) は、値引数と期待型で実装を一意に選べる呼び出しを対象とする。コレクションの移行は `d522df091` から段階的に進めている。

## 型を決める位置

`%T e` は式 `e` の型を `T` と指定する。引数の型、束縛の型、関数の戻り値の型、後続の呼び出しが要求する型も候補を絞る条件になる。名前だけで処理を選んだり、宣言順で曖昧さを解消したりしない。

| 条件 | 記述例 | 根拠 |
|---|---|---|
| 値引数で決定できる | `dealloc_region region` | 領域の要素型は所有者の型に含まれる。 |
| 呼び出し全体の型が必要になる | `%Result i64 IntegerParseError parse text` | 同じ文字列を複数の整数型として解釈できる。 |
| 引数の一部が別の呼び出しである | `unwrap_ok push unwrap_ok new 42` | 後続の引数から要素型が決まる場合がある。 |

[後続引数の検査](../../nepl-core/tests/overload/following_arguments.rs)では、`Vec` の 24 例中 8 例で明示指定を省略できるようになった。式の境界と候補が一意に決まらない場合には、曖昧な式の位置を報告する。

## 整数リテラルと期待型

`%T e` は呼び出しの戻り値と整数リテラルの両方を制約する。複数の引数が同じ型変数を共有する場合は、すべての引数の型と値域を照合してから既定型を選ぶ。例えば、`add 1 2147483648` と `add 2147483648 1` は、どちらも `i64` の加算になる。`i32` が候補に残り、文脈から型を確定できないときは `i32` を優先する。

整数を一つ受け取り具体的な構造体または列挙型を返す純粋関数 `from_integer_literal` を呼び出し位置から参照できる場合は、その戻り値もリテラルの型の候補になる。候補の照合中には値を構築しない。適用する宣言の確定後、選択した構築関数を一度だけ呼び出す。

[飽和演算の例](../../tests/stdlib/core_math_saturating_value.n.md)では、`%Saturating i32 sub add 2147483647 1 1` の各リテラルと各演算の結果が `Saturating i32` になる。加算で上限に達した後に 1 を引くため、結果の値は 2147483646 である。すでに型が決まった変数はその型で照合する。異なる整数幅の混在や、通常の整数からの暗黙の変換は拒否する。

[型検査の試験](../../nepl-core/tests/integer_context.rs)では、型注釈、引数の順序、パイプ、trait の制約、呼び出しの effect を組み合わせる。戻り値が同じ手書きの定義同士では、署名の類似だけを理由にいずれかを優先しない。

## 標準ライブラリと利用例

| 分野 | 変更と検証範囲 |
|---|---|
| コレクション | [HashMap などの実装](../../stdlib/alloc/collections/hashmap.nepl) 10 モジュールの 308 箇所と使用例の 35 箇所で後置の型引数を省略した。移行前後で選択された関数、型引数、戻り値の型、effect が一致した。[公開範囲](../../tests/stdlib/collection_cleanup_contract.n.md)と[使用済みの Hasher](../../tests/stdlib/traits_hash.n.md)の診断も検査した。 |
| 述語と整列 | [any、all、count](../../stdlib/alloc/collections/vec/query/predicate.nepl) は述語の引数型から値渡しと借用を選ぶ。[同名の述語](../../tests/stdlib/vec_query_overloads.n.md)では両方が適合する場合の診断と `Drop` のみを実装した要素の借用を照合した。[Vec の整列](stdlib_collection_mem_string_static_safety_design.md#vec-の整列と所有権)は所有者と借用を区別する。 |
| 更新と回収 | [Vec の更新](../../tests/stdlib/vec_mutation_overloads.n.md)は `Copy` と `Drop` の制約から置換と破棄を選ぶ。[追加](../../stdlib/alloc/collections/vec/mutation/push.nepl)、差し替え、変換、整列に伴うエラーから `error_kind`、`into_owner`、`into_rejected`、`with_rejected`、`with_error` で原因や所有者を取得する。BTreeMap と BTreeSet の探索、領域管理、失敗時の回収にも同じ命名規則を適用した。 |
| 分割と複製 | [Vec の分割結果](../../tests/stdlib/vec_transform_overloads.n.md)は `matched` と `rest` で借用し、既存の `len`、`get`、`free` を用いる。`try_clone` は借用した `Vec` の要素数分の領域を確保する。 |
| 数値 | [u8 の 11 演算](numeric_semantics.md#整数の幅は引数型から決定する)を `i32` と同名に統一した。全 65,536 組を Wasm と LLVM で検査し、型の異なる引数を拒否した。[整数解析](../../nodesrc/test_core_integer_parse.cts)は 5 型について、文字列全体と区間、基数の有無、関数値経由の結果を照合する。 |
| 文字列 | [文字列操作](stdlib_string_operations.md)の比較は `eq`、長さは `len` を用いる。JSON の `quote` は追記先の有無を引数型から決める。`StringBuilder` の [try_append](../../stdlib/alloc/string/builder/append.nepl) は `str`、`char`、`i32` を区別する。`sb_append` と `sb_append_result` は `str` と `i32` を受け取る。整数を十進表記で追記する操作と、同じ型の値を 1 バイトとして追記する `sb_append_byte` は区別する。 |
| 解析と復元 | [共通入力の検査](../../nodesrc/test_core_parse.cts)では、`bool`、`u8`、`i32`、`i64`、`u128`、`i128`、`f32`、`f64` の 8 型を同時に読み込み、`parse` と `deserialize` を期待型から選択した。Wasm の 79 例にホストの関数を使用していない。 |
| 借用と解放 | [ByteBuf](../../stdlib/alloc/io/bytebuf.nepl) を借用する `len`、`ptr`、`data_ptr`、`byte_at` と、所有権を受け取る `free` を引数型で選ぶ。[部分追記](../../nodesrc/test_byte_builder_slice.cts)の `push_slice` は `str` または `&ByteBuf` を受け取る。後者では不正な範囲と確保失敗を含む 231 例で、入力の再利用と解放を確認した。 |
| バッファ | [ByteBuf の比較](../../tests/stdlib/bytebuf_range.n.md)は第 2 引数に `&ByteBuf` と `str` を受け取る。`from_str_range` は UTF-8 の文字境界を確認してから範囲を複製する。`from_utf8 buf` は所有権を受け取り、`from_utf8 &buf start end` は区間を借用する。[入力の解放](../../nodesrc/test_bytebuf_range.cts)は変換失敗と確保失敗を含めて検査した。 |
| 入力 | [StreamScanner](../../stdlib/std/streamio/scanner.nepl) の `read` と `read_result` は期待型から文字列、整数 4 型、浮動小数点数 2 型を選ぶ。数値型別の `scan_T_impl` と `scan_T_result`、文字列の `scan_token_impl` と `scan_token_result` は同じ 2 操作に統合した。[連続した読み取りと失敗時の検査](../../tests/stdlib/streamio.n.md#stream_scanner_failure_preserves_the_owner_and_token_start)では入力位置と所有者の再利用を確認する。失敗の原因が必要な場合は `read_result` を用いる。 |
| 出力 | 整数と文字列の出力を [print と println](../../stdlib/std/stdio/print.nepl) に統一した。[整数 1 万行の比較](compiler_performance_cache_design.md#整数の十進出力でホストを呼び出す回数)ではホスト呼び出しが 12 万回から 1 万回に減った。 |
| セルフホスト版 | [リテラルの検査結果](../../stdlib/neplg2/core/check/expr/argument_payload.nepl)を 5 種の値引数で選択する。[診断出力](../../stdlib/neplg2/cli/reporter.nepl)は単件、複数件、ドライバの結果を引数型で区別し、[確保と出力に失敗した後](../../nodesrc/test_selfhost_cli_reporter.cts)も診断を保持する。[利用例](../../tests/stdlib/selfhost_req.n.md)ではパイプでバッファとハッシュ表を構築し、同じハッシュ値を持つキーを区別する。 |

## 検証方法

型引数の省略前後で、型付き中間表現に記録された呼び出し先、型引数、引数型、戻り値の型、effect を照合する。型注釈だけが異なる場合も同じ意味の式は同じ定義を選ぶ。失敗時に所有者を返す操作では、失敗原因、回収可能な値、解放回数を確認する。

[処理系間の比較](../../nodesrc/test_selfhost_ascription.cts)は正常例と異常例を同じソースから生成し、宣言順を反転する。未検査の式を成功件数に含めない。標準ライブラリと利用側の残作業は[構文移行の課題](https://github.com/neknaj/NEPLg2/blob/b4c4eda1174482fd1b7f6d3c287d8ce50f9dcee6/issues/items/ISS-20260524T085928138Z-NEPLG2-1-CORPUS-MIGRATION-NEEDS-SEMA-42A21754.md)に従う。
