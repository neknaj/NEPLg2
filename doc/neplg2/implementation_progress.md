# NEPLg2.1 の作業進捗

基準日 2026-12-28

[実装方針](https://github.com/neknaj/NEPLg2/wiki/implementation_policy_neplg2_1)と[レビュー](https://github.com/neknaj/NEPLg2/wiki/review_20261224)を起点に、[12 月 27 日の再検査](https://github.com/neknaj/NEPLg2/wiki/review_20261227)と追加要望を反映した。起点のソースは [661affde6](https://github.com/neknaj/NEPLg2/tree/661affde601b8947bcadee1ba597995024c65caa) である。既存機能の修正と新規実装を完了条件ごとに数える。作業別と計画別は同じ項目を二つの観点で集計したものである。項目の規模は異なり、残りの工数や未発見の不具合の数はこの比率から推定できない。

公開する実装の基準は [6cd7878b8](https://github.com/neknaj/NEPLg2/commit/6cd7878b85d51ced47a60f9c052e84be69e5b5da) である。各項目で「手元」と記した検証中の変更はこのコミットに含まれない。[分野 L の実装の配置](compiler_language_coverage.md#実装の配置)に公開済みの範囲と検証中の範囲を示す。

<!-- progress:start -->
**全 121 件のうち 80 件を検証済み（66.1%）。残り 41 件。**

### 修正進捗

| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |
|---|---:|---:|---:|---:|---:|---:|
| A　仕様と共通テスト | 7 | 6 | 1 | 0 | 0 | 85.7% |
| B　名前解決と型検査 | 14 | 14 | 0 | 0 | 0 | 100.0% |
| C　標準ライブラリと利用例 | 15 | 13 | 2 | 0 | 0 | 86.7% |
| D　Resource IR と所有権 | 13 | 13 | 0 | 0 | 0 | 100.0% |
| E　コンパイルと実行 | 7 | 5 | 2 | 0 | 0 | 71.4% |
| F　セルフホスト版 | 2 | 2 | 0 | 0 | 0 | 100.0% |
| G　エディタと検査基盤 | 6 | 5 | 1 | 0 | 0 | 83.3% |
| 小計 | 64 | 58 | 6 | 0 | 0 | 90.6% |

### 新規実装進捗

| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |
|---|---:|---:|---:|---:|---:|---:|
| C　標準ライブラリと利用例 | 5 | 4 | 1 | 0 | 0 | 80.0% |
| E　コンパイルと実行 | 4 | 2 | 2 | 0 | 0 | 50.0% |
| F　セルフホスト版 | 6 | 1 | 5 | 0 | 0 | 16.7% |
| H　形式証明 | 5 | 1 | 2 | 2 | 0 | 20.0% |
| I　コンパイラ基盤 | 13 | 10 | 2 | 1 | 0 | 76.9% |
| J　差分検査・JIT・ホットリロード | 6 | 4 | 2 | 0 | 0 | 66.7% |
| K　出力先別の AOT・JIT | 6 | 0 | 6 | 0 | 0 | 0.0% |
| L　NEPL の言語機能と共通 IR | 12 | 0 | 5 | 7 | 0 | 0.0% |
| 小計 | 57 | 22 | 25 | 10 | 0 | 38.6% |

### 当初の計画

| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |
|---|---:|---:|---:|---:|---:|---:|
| A　仕様と共通テスト | 5 | 5 | 0 | 0 | 0 | 100.0% |
| B　名前解決と型検査 | 9 | 9 | 0 | 0 | 0 | 100.0% |
| C　標準ライブラリと利用例 | 12 | 10 | 2 | 0 | 0 | 83.3% |
| D　Resource IR と所有権 | 6 | 6 | 0 | 0 | 0 | 100.0% |
| E　コンパイルと実行 | 8 | 6 | 2 | 0 | 0 | 75.0% |
| F　セルフホスト版 | 5 | 1 | 4 | 0 | 0 | 20.0% |
| G　エディタと検査基盤 | 6 | 5 | 1 | 0 | 0 | 83.3% |
| H　形式証明 | 5 | 1 | 2 | 2 | 0 | 20.0% |
| 小計 | 56 | 43 | 11 | 2 | 0 | 76.8% |

### 追加項目

| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |
|---|---:|---:|---:|---:|---:|---:|
| A　仕様と共通テスト | 2 | 1 | 1 | 0 | 0 | 50.0% |
| B　名前解決と型検査 | 5 | 5 | 0 | 0 | 0 | 100.0% |
| C　標準ライブラリと利用例 | 8 | 7 | 1 | 0 | 0 | 87.5% |
| D　Resource IR と所有権 | 7 | 7 | 0 | 0 | 0 | 100.0% |
| E　コンパイルと実行 | 3 | 1 | 2 | 0 | 0 | 33.3% |
| F　セルフホスト版 | 3 | 2 | 1 | 0 | 0 | 66.7% |
| I　コンパイラ基盤 | 13 | 10 | 2 | 1 | 0 | 76.9% |
| J　差分検査・JIT・ホットリロード | 6 | 4 | 2 | 0 | 0 | 66.7% |
| K　出力先別の AOT・JIT | 6 | 0 | 6 | 0 | 0 | 0.0% |
| L　NEPL の言語機能と共通 IR | 12 | 0 | 5 | 7 | 0 | 0.0% |
| 小計 | 65 | 37 | 20 | 8 | 0 | 56.9% |

[従来の Issue 台帳](../../issues/index.md)は全 1463 件。検証済み（verified）316 件、修正済み（fixed）1084 件、対応見送り（wontfix）1 件、調査中 3 件、未対応 59 件である。未解決 62 件の内訳は P0 が 1 件、P1 が 41 件、P2 が 18 件、P3 が 2 件。対象の重複と判定基準の違いがあるため、上の件数には加えない。
<!-- progress:end -->

検証済みの項目だけを分子に含める。実装と対象のテストを照合し、その不具合に依存していた迂回策も利用側から除いた時点で検証済みとする。後続の別の処理系や未調査の利用例は別項目で追跡する。一部対応は実装または検証が途中の項目、未着手は対処すべき条件が判明している項目、未判定は変更の要否や仕様の判断が残る項目を指す。

[性能比較](./performance_comparison.md)に各項目の測定日と比較対象を示す。初回コンパイル、生成した Wasm の初回と反復時の実行、メモリ使用量、描画時間を区別する。

## 実装方針の六段階

各段階の判定条件と検証の状況を示す。複数の段階に関わる作業があるため、段階の数は作業件数に含めない。

| 段階 | 判定条件と検証の状況 | 関連項目 |
|---|---|---|
| 1 仕様と共通テスト | 整数演算と数値変換の境界値について、Wasm と LLVM の値とトラップを検証した。 | A01〜A05 |
| 2 型検査 | 等価な式で選択した定義、具体型、effect を照合する。 | B07、B09 |
| 3 標準ライブラリ | 循環を解き、必要な層だけで基本演算と描画を実行する。失敗時の所有者を検査する。 | C01〜C13 |
| 4 Resource IR | 別名を含む経路でも正当な回収を受理し、不正な再利用を拒否する。 | D03〜D07 |
| 5 再利用と性能 | キャッシュの有無で意味を比較し、同一入力で時間とメモリ使用量を測る。 | E01〜E05 |
| 6 セルフホスト版 | 同じ入力の受理、診断、型、実行結果を両処理系で照合する。 | F01〜F05 |

## 判定の根拠

### A　仕様と共通テスト

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| A01 | 検証済み | 複行文字列で URL、引用符、行末の空白を保持する。 | [Rust 版の字句解析](../../nepl-core/tests/lexer.rs)と[共通入力](../../nodesrc/test_selfhost_lexer_rust_parity.cts)で、LF・CRLF・改行のない最終行の本文と UTF-8 のバイト範囲を照合した。 |
| A02 | 検証済み | 未知のエスケープに続く 2〜4 バイトの文字を一つ読み、次のトークンの解析を続ける。 | `ffafb68eb`。[nepl-core/tests/lexer.rs](../../nepl-core/tests/lexer.rs) で診断の両端と後続の入力を確認した。Rust 版の Wasm でも停止しない。 |
| A03 | 検証済み | 前置呼び出しとパイプに同一の期待値と拒否例を与える。 | `de221f1e5`、`d522df091`。[tests/compiler/pipe_overload.n.md](../../tests/compiler/pipe_overload.n.md) を両処理系に入力した。セルフホスト版の誤判定は F02 で扱う。 |
| A04 | 検証済み | シフト幅、ゼロ除算、符号付き最小値の商と剰余を共通テストで規定する。 | [整数演算の 19 例](../../tests/compiler/numeric_integer.n.md)で、加減算と乗算の下位 32 ビット、シフト幅、剰余の符号、ゼロ除算、符号付き除算の上限を Wasm と LLVM で照合した。[Resource IR の比較と値域](numeric_semantics.md)では上限が未知の積を非負と判定しない。 |
| A05 | 検証済み | NaN と表現範囲の境界で通常変換と飽和変換を区別する。 | [変換とトラップの 28 例](../../tests/compiler/numeric_conversion.n.md)に NaN、無限大、下限をまたぐ負の小数、符号なし整数の境界を含めた。[入力範囲](./numeric_semantics.md)は小数部を除いた値から定めた。 |
| A06 | 検証済み | 基数を指定した整数の不正な桁を別の引数として受理せず、式とパターンの双方で位置を示す。 | [基数と引数の境界](numeric_semantics.md#整数リテラルの基数と引数の境界)を定め、[Wasm と LLVM](../../tests/compiler/integer_radix.n.md)で 11 例を検査した。負号と数値の間に空白を挿入しても、[不正な桁の位置](../../nepl-core/tests/type_labels.rs)を保持する。 |
| A07 | 一部対応 | 式、型、宣言とコンパイル指令で丸括弧を拒否し、前置式、パイプ、字下げで呼び出しの範囲を決める。 | [実装範囲](compiler_language_coverage.md#実装の配置)のうち、丸括弧を拒否する変更は手元で検証中である。Rust 版は最初の丸括弧に `parser.parentheses_not_allowed` を報告する。セルフホスト版では公開関数の型を比較する際も仮引数の個数を使う。テストに埋め込んだソースと GUI の利用例の照合を継続している。 |

### B　名前解決と型検査

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| B01 | 検証済み | 式内で `%Vec .` の要素型を決定し、手掛かりのない new を拒否する。 | `6b6ae6ec2`。[tests/compiler/type_wildcards.n.md](../../tests/compiler/type_wildcards.n.md) で受理と拒否を確認した。[vec/storage/fill.nepl](../../stdlib/alloc/collections/vec/storage/fill.nepl) の重複した指定を除いた。 |
| B02 | 検証済み | 名前付き型パラメータの宣言範囲を守り、同名の型を独立に具体化する。 | `6b6ae6ec2`、`b21fcbf09`。[nepl-core/tests/type_labels.rs](../../nepl-core/tests/type_labels.rs) と [tests/compiler/nested_generics.n.md](../../tests/compiler/nested_generics.n.md) で未宣言の型と矛盾も検査した。 |
| B03 | 検証済み | 仮引数、let、match の `_` に名前を与えず、右辺の評価と所有権の移動を保つ。 | [型と値のワイルドカード](../../tests/compiler/type_wildcards.n.md)で右辺の評価回数と移動後の再利用を検査した。[領域の所有権](../../nepl-core/tests/resource_ir/owner_discard.rs)では `let _` と `Result::Ok _` による未解放を `_` の位置で検出し、同じ式の診断を一件にまとめた。 [unit を渡す呼び出し](../../tests/compiler/unit_arguments.n.md)では実引数を順に一度ずつ評価する。Wasm と LLVM はどちらも標準出力が `ABCD`、終了コードが `42` となった。 |
| B04 | 検証済み | 入れ子の関数が定義位置の変数を取り込み、同名の局所変数と区別する。 | `b21fcbf09`。[nepl-core/tests/type_labels/nested_functions.rs](../../nepl-core/tests/type_labels/nested_functions.rs) で兄弟関数、孫関数、再帰と関数値の呼び出しを確認した。 |
| B05 | 検証済み | パイプと前置式で外側の期待型を new、unwrap_ok、push に伝える。 | `fab8479c9`、`d522df091`。[Vec と Stack の識別](../../nepl-core/tests/overload/pipe_chain.rs)を検証し、両者の用例から冗長な型引数を削除した。[分岐内で借用を渡す例](../../nepl-core/tests/if.rs)では、型注釈のない `let` でも最も内側の関数の仮引数を使う。 [match の分岐の末尾](../../nepl-core/tests/overload/match_results.rs)にも外側の期待型を伝える。照合対象と途中の文は個別に検査する。 [式末の呼び出し](../../tests/compiler/overload_arity.n.md)では引数を取らない同名関数を候補に含める。宣言と取り込みの順を変えて前置式、入れ子の呼び出し、パイプを検査した。 手元の検査では、[後続の引数](../../nepl-core/tests/overload/following_arguments.rs)に複数の呼び出しと引数なしの関数を含めても、先行する呼び出しの型が宣言順によらず一致した。 |
| B06 | 検証済み | 同じブロックの再宣言と最初の使用を区別し、非 mut の初期化を一度だけ行う。 | `2e235d55f`。[tests/compiler/shadowing.n.md](../../tests/compiler/shadowing.n.md) の 10 例で出力順、循環、可変変数への依存を照合した。分岐内の参照はその文の直前に初期化する。 |
| B07 | 検証済み | 選択した定義、型引数、引数型、結果型、effect を一組で HIR に渡す。 | [関数値の選択](../../nepl-core/tests/overload/function_values.rs)では、宣言順を入れ替えても同じ候補を選ぶ。入れ子の呼び出しと[パイプ](../../tests/compiler/function_value_arguments.n.md)を含む 12 例で Wasm 版と LLVM 版の値が一致した。[代入と関数値の呼び出し](../../nepl-core/tests/let_bindings.rs)では、同名の関数が存在しても変数の型を使う。[メモリ操作の判定](operation_effects.md)では定義の検査結果を単相化後も保持し、外部関数は接続先のシンボルから effect を求める。[trait 制約と型引数](../../nepl-core/tests/overload/trait_arguments.rs)では、直接の呼び出し、入れ子、パイプの HIR で定義、型引数、引数型、結果型、effect を照合した。関数値でも制約を調べ、宣言順を入れ替えて検査した。 [LLVM の同名関数](../../nepl-core/src/codegen_llvm/raw_tests.rs)は、引数と戻り値の表現が共通する `bool` と `i32` でも選択済みの関数を呼ぶ。 [引数の個数が異なる前置式](../../tests/compiler/overload_arity.n.md)は、短い候補の末尾までに引数の型で区別できる場合に受理する。 [文字リテラルの型注釈](../../nepl-core/tests/overload/pipe_chain.rs)がある場合は指定の型で候補を選択する。 [内側の呼び出しの期待型](type_ascription_expected_check_plan.md)を先行引数とパイプから推論し、宣言順を反転して照合した。 [コールバックの候補](../../tests/compiler/overload_trait_arguments.n.md)は外側の関数の制約を考慮する。型引数を指定した場合も、先行引数が `Copy` を満たすときに限って値渡しの候補を残す。 [無名関数の期待型](../../tests/compiler/lambda_results.n.md)から引数型、結果型、effect を推論する。パイプの後続位置でも本体が呼ぶオーバーロードの候補を結果型で絞り込む。 [列挙型の構築](../../tests/compiler/driver_declaration_diagnostics.n.md)では、短い名前、修飾名、関数の別名で同じバリアントを選択し、同名の型との宣言順で結果が変化しない。 結果型の注釈が入れ子になると、内側の式が完了した時点で外側の期待型を復元する。`%i32 cast add first %i64 cast second` の外側の候補は 5 件から 1 件に絞られる。 [総称関数の直接呼び出しと関数値](../../tests/compiler/function_value_arguments.n.md)で同じ特殊化を共有する。単相化を再度実行しても型引数を重複して適用しない。 手元の[関数を返すオーバーロードの検査](../../nepl-core/tests/overload/function_values.rs)では、戻り値を直ちに呼び出す場合と、外側の関数が関数値を受け取る場合を区別する。 |
| B08 | 検証済み | CLI と Web で原因、該当範囲、訂正方法を一致させる。 | [CLI](../../nepl-cli/tests/cli_output.rs) と [Web API](../../nodesrc/test_structured_diagnostics.cts) で共通の入力から、引数と結果の型、候補の定義、移動元、生存中の借用位置、訂正方法を照合した。[LSP](../../nepl-lsp/src/document_tests.rs) は UTF-16 の位置を用いる。Chrome では複数行、絵文字、全角文字、LF・CRLF を含む 24 例で解析結果とエディタに渡す診断が一致した。[型引数と trait 制約](compiler_diagnostics_redesign_plan.md#型引数と-trait-制約)と[分岐ごとの結果型](../../tests/compiler/overload_match_results.n.md)も区別する。依存先での字句エラーは元の診断を保持する。 |
| B09 | 検証済み | 戻り値から決まらない型だけを指定する方法を定める。 | [型指定](../../nepl-core/tests/type_labels/type_arguments.rs)には `%Result Vec . StdErrorKind` のような部分注釈を使い、`.` を現在の式内で推論する。対象の型が結果に現れないサイズとアラインメントには `size_of %i64`、`align_of %i64` を使う。未定義の名前と推論が完了しない型変数を別々に診断する。通常の関数の引数にも結果にも現れない型パラメータには引き続き明示指定を要する。 |
| B10 | 検証済み | 型引数で配置が変わる構造体でも、`.` と `field::get` が同じ値を読み出す。 | [型検査と単相化の分担](field_access.md#型引数によって変わる配置)を統一した。[共通テスト](../../tests/compiler/dotted_fields.n.md)では入れ子のフィールドと所有者の移動を Wasm と LLVM で照合し、存在しないフィールドと領域の内部表現への直接アクセスを拒否した。 |
| B11 | 検証済み | `@merge` で結合したファイル間の名前と型引数の個数を、読み込み順によらず解決する。 | [結合範囲の規則](name_resolution.md#merge-によるファイルの結合)に従い、親と兄弟の宣言を孫から参照する例と、外部から非公開名を参照する例を検査した。[ローダー](../../nepl-core/src/loader.rs)は結合した型の引数の個数が変わると、解析結果と依存先の公開宣言の情報を再計算する。 [公開名の検査](../../nepl-core/tests/resolve/export_overloads.rs)では改名、選択的なインポート、複数の再公開経路を通して同一の定義を一度だけ参照する。 [型名の解決](../../tests/compiler/imported_type_names.n.md)ではモジュールの別名と選択 import 先の型名を公開元の宣言に結び付ける。型引数の個数、再公開、ローカル型の優先、複数の宣言の衝突、非公開名の診断を検査した。 [列挙型のパターンと戻り型](../../tests/compiler/imported_type_names.n.md)は、宣言元のファイルで別名を解決する。同名のバリアントがある場合は修飾名と照合対象の型を併用する。 |
| B12 | 検証済み | ブロックの結果型を型注釈と照合し、if の両分岐の不一致を検出する。 | [ブロックと分岐の検査](type_ascription_expected_check_plan.md#block-の末尾と-if-の分岐)で期待型を末尾に伝え、両分岐の型を統一する。[診断位置の検査](../../nepl-core/tests/overload/match_results.rs)では、末尾の `;` による値の破棄と注釈違反を区別した。 |
| B13 | 検証済み | 構造体と列挙型のコンストラクタを関数値として渡し、具体型ごとに直接構築と同じ権限を検査する。 | [関数値の 11 例](../../tests/compiler/constructor_function_values.n.md)で定義の別名、引数のないバリアント、複数の具体型、高階関数を検査した。[型引数が確定した後の検査](../../nepl-core/src/typecheck/constructor_access.rs)で `RegionToken` を使う不正な構築を拒否し、対応する `i32` の例を受理する。Wasm と LLVM で値と診断が一致した。 |
| B14 | 検証済み | 独立したモジュールにある同名の型を区別し、同じモジュールの重複宣言を拒否する。 | [型の宣言と import の照合](../../nepl-core/tests/import_clause.rs)では、公開名の衝突を別名と修飾名で解消し、`@merge` した同一モジュールの重複宣言を拒否した。異なる型を渡した診断には定義元を併記する。出力処理の共通化前に、[五つの生成器](../../tests/compiler/backend_targets.n.md)がそれぞれ非公開型 `Output` を定義する場合も、一つの検証済み関数を共有できた。 |

### C　標準ライブラリと利用例

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| C01 | 検証済み | 整数の比較だけで alloc/string を読み込む依存を解消する。 | [等値比較の依存先](stdlib_string_operations.md)は自身を含めて 100 件から 45 件、さらに 13 件に減少した。`alloc` に属するモジュールは 42 件から 0 件になった。[整数・文字列](../../nodesrc/test_core_str.cts)と [StdErrorKind・浮動小数点数](../../nodesrc/test_std_error_eq.cts)の実行検査でホスト関数を使用せず、UTF-8 の文字境界、49,999 バイトの入力、`NaN` と 11 種類のエラーの全組み合わせを検査する。 |
| C02 | 検証済み | 配置の計算とヒープ確保を分離し、core の循環を解く。 | [単独 import の検査](../../nepl-core/tests/neplg2.rs)で、配置計算と値の操作を含む 6 モジュールが `core/mem/allocator` と `core/mem/raw` を読み込まないことを確認した。`core/field`、`core/option` からの逆向きの依存を除き、10 モジュールの循環を解消した。 |
| C03 | 検証済み | Vec の内部から公開モジュールを読み戻す循環を解く。 | ソート実装から `vec` への直接の参照を 8 件から 0 件に減らし、12 モジュールの循環を解消した。[依存経路](../../nodesrc/test_stdlib_layers.cts)と[各実装の単独読み込み](../../nodesrc/test_vec_sort_imports.cts)を検査した。利用側は [`vec` のみを読み込む例](../../tests/stdlib/sort_simple.n.md)と[並べ替え後の値と再利用](../../tests/stdlib/sort.n.md)を実行した。 |
| C04 | 一部対応 | フォントの描画結果をホストの有無にかかわらず同じピクセル列にする。 | 手元では表示を要求する処理を `std/gui` に移し、`alloc/gui` に字形と画素の計算を残した。4 画像を 3 経路で照合した。[ホストを使わない検査](../../tests/stdlib/gui_font_bare_headless_resource.n.md)に加え、丸括弧の移行後の `fill` の effect 検査とブラウザ・ネイティブ環境の比較が残る。 |
| C05 | 検証済み | 診断文の生成を alloc で完結させ、出力先を std が選ぶ。 | [診断文の整形](../../stdlib/alloc/diag/diag.nepl)の依存先は `core` と `alloc` だけになった。標準出力への書き込みは [`std/diag`](../../stdlib/std/diag.nepl) が担当する。[同じ診断 2 件](../../nodesrc/test_diag_output.cts)で、ホスト関数なしで生成した文字列と標準出力の UTF-8 表現を照合した。 |
| C06 | 一部対応 | 値引数で型が決まる呼び出しから重複する指定と型名付きの迂回用 API を除く。 | `d522df091`。Vec と Stack の一部を移行した。[P0 の構文移行](../../issues/items/ISS-20260524T085928138Z-NEPLG2-1-CORPUS-MIGRATION-NEEDS-SEMA-42A21754.md) の標準ライブラリと用例が残る。 整数と文字列を [print と println](../../stdlib/std/stdio/print.nepl) に統一した。[同じ入力の比較](compiler_performance_cache_design.md#整数の十進出力でホストを呼び出す回数)で、整数 1 万行を出力するホスト呼び出しは 12 万回から 1 万回に減った。 [セルフホストの利用例](../../tests/stdlib/selfhost_req.n.md)では `Vec u8` とハッシュ表の構築にパイプを使い、同じハッシュ値を持つキーを区別する。 [文字列操作](stdlib_string_operations.md)は比較を eq、長さを len に統一し、JSON の quote は追記先の有無を引数型から判定する。 [`u8` の 11 演算](numeric_semantics.md#整数の幅は引数型から決定する)を `i32` と同名に統一した。全 65,536 組を Wasm と LLVM で検査し、型の異なる引数を拒否した。 [セルフホスト版の診断出力](../../stdlib/neplg2/cli/reporter.nepl)は、単件、複数件、ドライバの結果を引数型で区別する。[確保と出力に失敗する場合](../../nodesrc/test_selfhost_cli_reporter.cts)も元の診断を再利用できる。 [Vec の整列](stdlib_collection_mem_string_static_safety_design.md#vec-の整列と所有権)は所有者と借用を引数型で区別する。BTreeMap と BTreeSet の探索、領域管理、失敗時の回収を共通の関数名に移行した。 Vec の [`any`、`all`、`count`](../../stdlib/alloc/collections/vec/query/predicate.nepl) は述語の引数型から値渡しと借用を選択する。[同名の述語を渡す例](../../tests/stdlib/vec_query_overloads.n.md)で、両方が適合する場合の診断と `Drop` のみを実装した要素の借用を照合した。 `StringBuilder` の [`try_append`](../../stdlib/alloc/string/builder/append.nepl) は `str`、`char`、`i32` を区別する。セルフホスト版では[リテラルの検査結果](../../stdlib/neplg2/core/check/expr/argument_payload.nepl)を 5 種の値引数で選択する。 [Vec の更新](../../tests/stdlib/vec_mutation_overloads.n.md)では `Copy` と `Drop` の制約から、初期化済みの要素を置換、破棄する処理を選択する。 [Vec の分割結果](../../tests/stdlib/vec_transform_overloads.n.md)は `matched` と `rest` で借用し、既存の `len`、`get`、`free` を用いる。`try_clone` は借用した `Vec` の要素数分の領域を確保する。 [ByteBuf の比較](../../tests/stdlib/bytebuf_range.n.md)では `eq` の第 2 引数に `&ByteBuf` と `str` を指定できる。`from_str_range` は UTF-8 の文字境界を確認してから範囲を複製する。 [UTF-8 変換](stdlib_string_operations.md)は `from_utf8 buf` でバッファの所有権を受け取り、`from_utf8 &buf start end` で区間を借用する。[入力の解放](../../nodesrc/test_bytebuf_range.cts)は変換失敗と確保失敗を含めて検査した。 [前置式の後続引数](../../nepl-core/tests/overload/following_arguments.rs)から、先行する `new` の要素型を同じ式内で推論する。`Vec` の 24 例中 8 例で必要だった明示指定を省けるようになった。 [コレクションの実装](../../stdlib/alloc/collections/hashmap.nepl) 10 モジュールの 308 箇所と使用例の 35 箇所で、通常の呼び出しに付けていた型引数を省略した。変更前後で選択された関数、型引数、戻り型、effect が一致した。[公開範囲](../../tests/stdlib/collection_cleanup_contract.n.md)と[使用済みの Hasher](../../tests/stdlib/traits_hash.n.md)も意図した診断だけが出ることを確認した。 [Vec の追加](../../stdlib/alloc/collections/vec/mutation/push.nepl)・差し替え・変換・整列のエラーを引数型で区別し、`error_kind`、`into_owner`、`into_rejected`、`with_rejected`、`with_error` に統一した。セルフホスト版、標準ライブラリ、チュートリアルも移行した。 |
| C07 | 検証済み | JSON と HTML で日本語、結合文字、補助平面の文字を保持する。 | [JSON と HTML の出力](../../nodesrc/test_text_escape.cts)で日本語、結合文字、補助平面の文字を照合した。両形式が使う [append_escaped](../../stdlib/alloc/string/escape.nepl) は、置換する ASCII 文字の前後で入力を分割する。 |
| C08 | 検証済み | JSON の全出力経路で U+0000〜U+001F をエスケープする。 | [JSON の引用処理](../../stdlib/alloc/encoding/json/escape.nepl)を通常の出力、nm、セルフホスト版の診断、テスト報告で共有する。[復号検査](../../nodesrc/test_text_escape.cts)で 32 種類の制御文字、引用符、逆斜線を照合した。 |
| C09 | 検証済み | JsonValue::Bool の値を bool に限定する。 | [`JsonValue::Bool`](../../stdlib/alloc/encoding/json/types.nepl) は `bool` を直接保持する。[型と直列化の検査](../../tests/stdlib/json_typed_values.n.md)で `Bool 2` を拒否した。真偽両方のコピーと読み出し、`Vec` の隣接要素に数値と真偽値を格納して取り出した結果が Wasm と LLVM で一致した。 |
| C10 | 検証済み | JSON 配列とオブジェクトの連続追加で既存の本文を毎回コピーする処理を除く。 | [構築と確定](stdlib_string_operations.md#json-の配列とオブジェクトを組み立てる)を分け、バッファが足りないときに容量を倍増する。[連続追加の比較](performance_comparison.md#json-の連続追加で要求した容量)では、512 要素の配列の出力は 1,025 バイトで一致し、終了時の線形メモリは 896 KiB から 576 KiB になった。128 要素では 64 KiB 増えた。 |
| C11 | 検証済み | JSON の確保失敗を呼び出し側へ返し、構築中の領域を回収する。 | [確保位置ごとの検査](../../nodesrc/test_json_builder.cts)で配列、オブジェクト、整数、文字列の失敗時に `OutOfMemory` が返り、確保済みの各領域を一度だけ解放することを確認した。コンパイラが集成型用に要求する領域は対象外とした。 |
| C12 | 検証済み | 検査した文字列と読み出す文字列を一致させる。 | [stdlib/alloc/string/byte_index.nepl](../../stdlib/alloc/string/byte_index.nepl) で文字列と添字を一緒に保持する。[tests/stdlib/string_byte_index.n.md](../../tests/stdlib/string_byte_index.n.md) で再代入後の読み出しと、別の文字列を渡す呼び出しの拒否を確認した。 |
| C13 | 検証済み | `StreamWriter` の未処理の出力を検出し、書き込みの失敗時には再試行か明示的な破棄を選択できる。 | [出力先の所有権](../../stdlib/std/streamio/writer/state.nepl)を未処理の出力とともに移す。[書き込みの再試行](../../nodesrc/test_stream_writer_retry.cts)では、UTF-8 の文字の途中でも未出力分から再開した。[文書テスト](../../tests/stdlib/streamio_writer.n.md)は書き込み失敗後の再試行と破棄、未処理の値を失う場合の診断を区別する。 |
| C14 | 検証済み | 同順位の要素を含む Vec を整列し、各要素の個数と安定ソートにおける相対順序を保持する。 | [11 種類の整列](../../nodesrc/test_vec_sort.cts)で 3 種類のキーからなる長さ 0〜6 の全 1,093 列を検査した。単調列と全要素が等しい列でもクイックソートの再帰が入力長に比例しないことを確認した。[順序の条件](../../tests/stdlib/traits_order.n.md)では NaN を含む比較と型ごとの実装を検査した。 |
| C15 | 検証済み | BTreeMap と BTreeSet で比較不能なキーを拒否し、既存の要素と所有権を保持する。 | [順序と容量の検査](../../tests/stdlib/btree_order.n.md)で NaN と独自の順序を持つキー、満杯時の同順位の挿入、容量の倍増と探索区間の境界を照合した。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| C16 | 検証済み | 入出力の種類と型に応じて read、write、writeln、flush、close を選択する。 | [独自の入出力型](../../tests/stdlib/io_trait_overloads.n.md)に対し、読み取り結果の型と書き込む値の型による選択、曖昧な場合の診断、出力先と本文が同じ型の場合の順序を Wasm と LLVM で確認した。[所有権の検査](../../nodesrc/test_io_ownership.cts)では出力の失敗と未読入力の終了時にバッファの解放を確認した。 |
| C17 | 検証済み | 範囲と符号を指定して整数・浮動小数点数を読み、不正な桁の位置と丸めの境界を保持する。 | [数値の範囲](../../stdlib/core/str/number.nepl)と `parse` の戻り型から `u8`、`i32`、`i64`、`u128`、`i128`、`f32`、`f64` を選択する。[整数解析](../../stdlib/core/str/integer/parse.nepl)の 515 例で値、失敗の原因と元の文字列のバイト位置を検査した。[浮動小数点数](../../nodesrc/test_stdlib_string_number.cts)はゼロ、非正規化数、正規化数、無限大の境界で丸めを照合した。 |
| C18 | 検証済み | 符号付き、符号なしの LEB128 を共通 API で出力し、符号と桁数の境界を検査する。 | [LEB128 の長さと追記](../../stdlib/alloc/io/leb128.nepl)は `i32` と `u32` でオーバーロードする。[符号と桁数の検査](../../nodesrc/test_leb128.cts)で、符号ビットが変わる境界と両端の値を含む 11 件が通過した。 |
| C19 | 検証済み | 固定長整数のリトルエンディアン表現をバイト列に追記し、指定位置から復元する。 | [リトルエンディアンの読み書き](../../stdlib/alloc/io/endian/little.nepl)を [IR のキャッシュ](../../stdlib/compiler/ir/binary.nepl)で使用する。[境界の検査](../../tests/stdlib/endian_little.n.md)では、読み出し位置の負数、末尾の不足、オフセット計算時のオーバーフローを扱う。 |
| C36 | 一部対応 | `i32` と `i64` の検査付き加減乗算と飽和加減乗算をオーバーロードで提供する。 | 2026-12-28 23:27:45 JST　[検査付き演算](../../stdlib/core/math/checked.nepl)は範囲外で `None`、[飽和演算](../../stdlib/core/math/saturating.nepl)は上限または下限を返す。[任意精度整数との照合](../../nodesrc/test_core_integer_overflow.cts)と 13 件の文書テストが直接生成の Wasm で通過した。LLVM 経由の照合と従来の個別実装の移行が残る。 |

### D　Resource IR と所有権

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| D01 | 検証済み | Vec の拡張に成功した経路だけで要素を移し、失敗時に元の所有者を回収する。 | [再確保と所有者の回収](../../nepl-core/tests/resource_ir.rs)を成功・失敗の経路別に検査した。[初期化済みの範囲](resource_return_aliases.md)を追跡し、[選別時と解放時の破棄順序](../../tests/stdlib/vec_filter_drop.n.md)を空の入力、全件除外、一部選択、全件選択で照合した。 [追加できなかった要素の回収](../../stdlib/alloc/collections/vec/mutation/replace.nepl)では `into_owner` を `Copy` 要素に限定し、`Drop` を持つ要素は所有者と併せて回収する。 |
| D02 | 検証済み | タプルの一要素を移動してもほかの要素を利用できる。 | `d522df091`。[nepl-core/tests/resource_ir.rs](../../nepl-core/tests/resource_ir.rs) で別要素の利用を確認し、resource_ir_rejects_a_second_move_from_the_same_tuple_field で同一要素の再利用を拒否した。 |
| D03 | 検証済み | 分岐の合流点で、全経路に共通するアドレスだけを初期化の根拠に使う。 | [分岐と呼び出しの検査](resource_return_aliases.md)で、二つの引数からの選択、引数と新規領域からの選択、列挙型のペイロードを区別した。[解放の検査](../../nepl-core/src/resource/initialized_path_state_tests.rs)では、別名を介して到達する範囲を無効化する。 [MemPtr の比較](../../nepl-core/tests/resource_ir/alias_paths.rs)では、型 ID が異なっても全経路で同じ位置を指す場合に限り、移動済みの状態を引き継ぐ。 [整数の選択](../../nepl-core/tests/resource_ir/owner_discard.rs)では、実引数から選択を確定できる場合だけ戻り値と同じアドレスを記録し、選ばれなかった領域の解放漏れを検出する。 |
| D04 | 検証済み | 呼び出し先が初期化する範囲を戻り値の分岐に対応させる。 | [バリアント別の検査](../../nepl-core/tests/resource_ir/variant_paths.rs)で、同じバリアントを返す経路に共通する初期化を検査した。[参照先の復元](resource_return_aliases.md)では、親と子を初期化する順序、領域の部分的な重なり、実際の読み込み量と読み出す型の幅を区別した。 |
| D05 | 検証済み | 再帰する戻り値の別名を有限回で要約し、上限超過を診断する。 | [再帰する戻り値](../../tests/compiler/effect_recursive_returns.n.md)で、整数の加算によって別名の経路が増え続ける問題を修正した。[六つの解析の停止条件](resource_return_aliases.md#再計算回数の上限)を統一し、未確定の要約が残る場合は `resource.summary_limit` で解析の種類と関数の位置を示す。[上限を 0 とした試験](../../nepl-core/src/resource/summary_limit_tests.rs)では、同じキャッシュを使用して再度コンパイルした Wasm が初回の生成物と一致した。 [仮引数から派生する別名](../../nepl-core/src/resource/effect_summary_seed_alias.rs)は、適用先の型に存在する経路へ絞る。[回帰検査](../../nepl-core/src/resource/effect_summary_seed_alias_tests.rs)では型が未確定の場合と生メモリの参照を保持する。 |
| D06 | 検証済み | 非 Copy 要素の移動後の再利用、二重解放、借用中の解放を検出する。 | [resource_ir.rs](../../nepl-core/tests/resource_ir.rs) で実際の非 Copy 要素の移動、再初期化、解放を照合した。[move_check.n.md](../../tests/compiler/move_check.n.md) で分岐後の診断を区別し、[region_release.n.md](../../tests/compiler/region_release.n.md) で最後の読み出し後の解放だけを受理した。 [戻り値](../../tests/compiler/borrow_return_paths.n.md)、[再借用](../../tests/compiler/borrow_reborrow.n.md)、[親の参照](../../tests/compiler/borrow_parent.n.md)、[ループ](../../tests/compiler/borrow_loop.n.md)の 44 例で参照を利用できる範囲を照合した。 [フィールドに保存した参照](../../tests/compiler/field_escape.n.md)の 22 例は、再借用、関数の引数への書き込み、交換後の参照先を含む。 [組み込み関数の検査](../../nepl-core/tests/effects.rs)で解放時の要素型の不一致を拒否し、[初期化範囲の検査](../../nepl-core/tests/collection_slot_full_range.rs)でループによる解放の範囲を照合した。[再帰型](../../nepl-core/tests/repro_recursive.rs)では `Vec` 全体を構造体と列挙型に移動して取り出せる。[所有者を含む型](../../tests/compiler/owned_struct.n.md)の `Copy` 実装、二重格納、借用からの解放を拒否した。 [入出力での所有権移動](resource_return_aliases.md#文字列とバイト列を含む列挙型)では、列挙型に含まれる文字列の共有と `ByteBuf` の移動を区別した。未読の入力と出力失敗の計 4 経路で未解放のバッファは 0 件だった。 [移動位置の検査](../../nepl-core/tests/move_check/diagnostic_sites.rs)は、移動後に使用した式と、そこに到達する各分岐の移動元を示す。再初期化前の移動と到達しない分岐は除外する。 [暗黙の破棄](../../nepl-core/src/monomorphize/implicit_drops.rs)でも型に対応する `Drop` 実装を選択する。[破棄の検査](../../nepl-core/tests/drop.rs)では同名の通常関数、明示的な破棄、関数引数の移動を区別する。 |
| D07 | 検証済み | Rust 版が線型値の未処理、上書き、二重使用を検出し、関数や複合型を介した引き渡しを受理する。 | [線型型](linear_types.md)の[共通入力](../../tests/compiler/linear.n.md)のうち正常終了 21 例と拒否 32 例を両バックエンドに適用した。正常終了時の戻り値の比較を含む 127 件が通過した。[所有権の移動](../../nepl-core/tests/resource_ir/owner_discard.rs)では分岐やループで更新した列挙型の解放と解放漏れを区別し、パイプと関数値を介した転送を検査する。[呼び出し結果を返す分岐](resource_return_aliases.md#呼び出しの結果を別の関数から返す)では、関数内で確保した値の引き渡しと、追記に失敗して解放した経路を区別する。 |
| D08 | 検証済み | コレクションの要素を借用している間は、同じ領域に対する移動や更新を拒否する。 | [借用範囲の検査](../../nepl-core/src/resource/borrow_slot.rs)では、関数を経由する操作も借用元とバイト範囲で照合する。[回帰テスト](../../nepl-core/tests/resource_ir/collection_queries.rs)では、直接呼び出し、別の関数を経由した呼び出し、関数値のいずれでも借用中の移動を拒否し、隣接する要素の操作と最終参照後の移動を受理した。反復回数が 0 と確定する場合と上限が不明な場合も区別した。 |
| D09 | 検証済み | 整数の返却と領域の消費を区別し、入れ子の列挙型では各経路の解放義務を保存する。 | [整数の条件分岐](../../nepl-core/src/resource/owner_summary_tests.rs)で、添字を返す関数の引数に誤って解放義務を課す問題を修正した。[戻り値が入れ子の Result となる場合](resource_return_aliases.md#入れ子の列挙型に所有者を移動する)は、外側のどちらの分岐で解放を省いても検出する。セルフホスト版の[結果と診断列](../../stdlib/neplg2/core/infra/outcome.nepl)でも、`Vec` を含む `Ok` と `Err` の各経路で追加、置換、確保失敗時の[解放](../../nodesrc/test_selfhost_outcome.cts)を検査した。[二つの整数から選択する例と再帰呼び出し](../../tests/compiler/owner_integer_returns.n.md)は両方とも 2 を返す。[別々の確保領域](../../nepl-core/tests/resource_ir/variant_paths.rs)からの選択では、選択結果だけを解放しても元の領域の解放義務を失わない。[互いに独立した要素の移動](../../nepl-core/src/resource/owner_leaf_transfer/tests.rs)で、逐次処理との間で所有権の状態、別名集合、領域の由来を照合した。借用、間接参照、親子の重複、解放済みの要素を含む場合は逐次処理を用いる。[文字位置を表す整数の組](../../tests/compiler/owner_integer_returns.n.md)は、`Copy` 構造体を列挙型に格納しても呼び出し元の領域を消費しない。変数を介した場合と式を直接渡した場合を[要約の検査](../../nepl-core/src/resource/owner_summary_tests.rs)で照合した。[失敗した段階に応じて所有者を回収する例](../../tests/compiler/pending_owner_returns.n.md)では、関数の結果を直接返す経路でも外側の `match` で確定した移動を保持する。途中の失敗と最終段階の失敗を区別し、解放漏れと二重使用を拒否する。[エラー候補と添字の返却](resource_return_aliases.md#整数を複数のエラー候補に格納する場合)で整数の移動が解放義務として伝搬する問題を修正した。[セルフホスト版の代入の検査](../../stdlib/neplg2/core/codegen/memo_call_backend_scope_inventory_part.nepl)の誤診断は 2 件から 0 件になり、生成した Wasm の返り値は 0 だった。 |
| D10 | 検証済み | Vec の容量拡張と末尾の更新をまたいで、初期化済みの要素と移動した要素を区別する。 | [領域の移動と合流の検査](../../nepl-core/tests/resource_ir/collection_growth.rs)で、拡張に成功した経路で選択された領域だけに初期化済みの範囲を引き継ぐことを確認した。空の領域、移動後の要素、範囲外の読み取りを拒否する。長さに依存する添字は、経路ごとに等値性を確認してから合流する。 |
| D11 | 検証済み | 借用した構造体の文字列を再帰呼び出しに渡すとき、初期化判定を収束させる。 | [直接再帰と相互再帰](../../tests/compiler/raw_init_recursive_ranges.n.md)は Wasm と LLVM で `AあB` の長さ 5 を返した。[初期化範囲の更新](../../nepl-core/src/resource/cell_state_raw_range.rs)では、同じ呼び出しが保証する複数の読み取り条件を保持し、呼び出し前の重複する範囲だけを除去する。セルフホスト版の列挙型を検索する 3 例も通過した。 |
| D12 | 検証済み | ヒープの拡張に必要な長さとページ数を検査し、解放時に隣接領域と分割できなかった端数を再利用する。 | [上限を超える要求](../../tests/stdlib/allocator_bounds.n.md)を拒否し、[隣接する空き領域](../../tests/stdlib/allocator_coalesce.n.md)の両側を結合する。解放時の構造体生成を除去すると、[1,024 組の反復](performance_comparison.md#アロケータの再利用とヒープの増分)でヒープ終端の増分が 73,728 バイトから 40 バイトに減少した。 |
| D13 | 検証済み | 外部メモリに依存しない Wasm の数値計算で、集成型を反復更新しても一時領域を累積させない。 | [一時領域の管理](../../nepl-core/src/codegen_wasm/aggregate_frame.rs)と[再配置の証明](../../verification/README.md#wasm-の反復間で保持する集成型)を追加した。[8,192 回の反復](performance_comparison.md#構造体を更新する-wasm-の一時領域)でヒープ終端の増分が 65,544 バイトから 0 バイトになった。[実行検査 7 件](../../nodesrc/test_wasm_aggregate_frames.cts)で値の交換と入れ子のループ、適用対象外の挙動を確認した。 |

### E　コンパイルと実行

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| E01 | 一部対応 | 通常のプログラムの初回コンパイルを 500 ms 未満にする。 | Web 版の初回コンパイルの中央値は `str_slice` が 1,223 ms、`json_escape` が 2,367 ms だった。ネイティブ版のセルフホスト検査プログラムでは、[関数名の索引](../../nepl-core/src/typecheck/env.rs)の導入前後で型検査が 17.18 秒から 3.77 秒になった。各 1 回の測定で、生成した Wasm は一致した。 [フォント解析のコンパイル](compiler_performance_cache_design.md#別名の転送とフォント解析のコンパイル時間)では、別名集合の併合時に重複する探索を除き、中央値を 68.151 秒から 30.363 秒へ短縮した。6 回の Wasm 出力は全バイトが一致した。 [GUI 再開処理](compiler_performance_cache_design.md#gui-再開処理の所有権検査)では列挙型の射影を索引化した。格納サイズの再利用前後で 928 件の所有権の要約を生成し、Wasm が一致した。 [所有者の索引](compiler_performance_cache_design.md#所有権検査で参照する位置の索引)の導入前後で、GUI の Wasm 870,638 バイトと、分岐ごとの実行結果が一致した。並行ビルド中の所要時間は比較から除外した。 [整数の戻り値に至る経路](../../nepl-core/src/resource/i32_scalar_return_facts.rs)は共通の接頭部を除いて重複を調べる。3,066 経路を含む例で変更前後の Wasm は一致した。 [分岐後の別名集合の統合](../../nepl-core/src/resource/effect_pointer_alias_merge.rs)を 4,063 回記録した標本で、位置の比較は 374,663,257 回から 6,652,831 回、複製は 1,158,062 回から 450,597 回になった。生成した Wasm の全 93,208 バイトが一致した。 [算術命令への置換後の再測定](performance_comparison.md#算術命令への置換前後の初回コンパイル)では、整数比較の初回コンパイルは中央値 493 ms、最大 580 ms、UTF-8 の部分文字列は中央値 1,830 ms であった。 12 月 27 日 12:20 ビルドの [Web 版の再測定](performance_comparison.md)では、`str_slice` の中央値は 1,336 ms だった。 |
| E02 | 一部対応 | 同一セッションの最小編集を 10 ms 未満にする。 | レビューでは演算単体で 5.22 ms、core/math で 72.14 ms。同じ本文の再取得を除き、読み込みと型検査を減らす。 |
| E03 | 検証済み | 公開オーバーロードの追加時に .neplmeta の候補を再計算する。 | [公開宣言の復元](../../nepl-core/src/artifact.rs)では同じ公開名を持つ全候補を型付き宣言から復元する。[一括・選択インポートの検査](../../nepl-core/tests/neplmeta_overloads.rs)で候補の追加、戻り値の型変更、削除を行い、24 通りの呼び出しについて HIR の型と診断コードをキャッシュなしの場合と照合した。非公開関数の本体だけを変更した場合は公開宣言のハッシュを維持した。 |
| E04 | 検証済み | 本体、依存する要約、検査規則の変更で .neplproof を無効化する。 | [要約の再検証](../../nepl-core/tests/neplproof.rs)で、本体、呼び出し先の要約、検査規則、依存先の公開宣言、権限の変更を検出した。import 順だけを変えた場合に再検査した関数は 5 件から 0 件になった。[CLI](../../nepl-cli/tests/cli_output.rs)で旧形式の拒否、再生成、再利用を検査した。 [整数フィールドの判定](../../nepl-core/src/resource/owner_summary_i32_leaf.rs)と[関数の戻り値を経由する所有権の移動](../../nepl-core/src/resource/owner_summary_variant_paths.rs)を反映し、要約の検査規則を第 9 版とした。 |
| E05 | 検証済み | 型引数、ターゲット、機能が異なる .neplobj の誤用を防ぐ。 | [非総称関数の直接呼び出し](../../nepl-core/tests/neplmeta_overloads/neplobj.rs)について、型、定義位置、ターゲット、機能、プロファイル、標準ライブラリを照合する。依存先を変更した際は再配置先の断片がそろうまで再生成する。[Web 版](../../tests/compiler/tree/20_compiler_session_outputs_cache.js)で標準ライブラリの定義元を一時的に差し替え、復元とキャッシュ消去を含めて実行結果を確認した。総称関数の特殊化はソースから再生成する。 |
| E06 | 検証済み | Wasm の算術呼び出しを減らし、実行時間と生成サイズを比較する。 | [算術命令への置換](../../nepl-core/src/codegen_wasm/arithmetic.rs)を pure で二つの引数を順に読む関数の直接呼び出しに限定した。[加算 10 万回](performance_comparison.md#算術命令への置換による-wasm-の変化)は直接呼び出しが 3 箇所から 0 箇所、wasmi の fuel が 3,000,027 から 1,500,022、生成物が 209 B から 206 B になった。[初回実行](performance_comparison.md#算術命令への置換前後の実行時間)の中央値は 2.072 ms から 0.251 ms に短縮した。反復時は範囲が重なる。 |
| E07 | 検証済み | LLVM の演算が A04、A05 と同じ値またはトラップを返す。 | [数値演算の規則](./numeric_semantics.md)に従い、47 例を Wasm と Linux x86-64 向け LLVM で照合した。Clang 21.1.0 の `-O0` と `-O2` で各 12 例の戻り値と 35 例のトラップが一致した。[オーバーロード、丸め、参照渡しの 5 例](../../tests/compiler/llvm_overload.n.md)は Windows 上でも一致した。 [値を返さない分岐](../../nepl-core/tests/intrinsic.rs)では、`unreachable` で終わる関数、`if` と `match` で全経路が停止する場合、片方が値を返す場合を区別した。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| E08 | 検証済み | 複数の言語から同じ計算を共通 IR に変換し、実行結果とトラップを照合する。 | [2 言語の実行検査](../../nodesrc/test_selfhost_wasm_pipeline.cts)で、NEPL の前置式、パイプと逆ポーランド記法による `3x + 1` から同一の Wasm を得た。入力 0〜255 の結果と符号付き除算、剰余の境界を照合した。[参照実行器との比較](../../nodesrc/test_multilang_wasm.cts)も通過した。 [複数引数の 6 組](../../nodesrc/test_multilang_targets.cts)について 2 言語から生成した各形式のバイト列も照合した。 |
| E09 | 一部対応 | RP2350 の Arm Cortex-M33 で NEPL の関数を実行し、USB シリアルから与えた入力に対する戻り値を実機で照合する。 | [Pico 2 / Pico 2 W 向けの実行例](../../examples/embedded/rp2350/README.md)で ELF と UF2 の転送内容が一致した。UF2 内の `transform` を Cortex-M33 エミュレータで実行し、256 通りの戻り値を照合した。実機での起動と USB の応答は未確認である。 |
| E10 | 検証済み | CLI の `--check` で検査済みの入力だけを再利用する。 | [依存ファイルの照合](../../nepl-cli/src/check_cache.rs)を入力ごとに 1 回実行する。[結合テスト](../../nepl-cli/tests/check_cache.rs)では、同じバイト数の変更、ファイルの欠損、リンク先の変更、異なるオプション、壊れた一覧を区別した。[性能比較](performance_comparison.md)で RPN の再利用は 12 回中 0 回から 12 回になり、4 並列の照合では CLI 全体が 95.90 ms から 73.85 ms になった。 |
| E11 | 一部対応 | 標準ライブラリに解析済みのバイナリを同梱し、ソースからの初回解析と結果を照合する。 | 試作版で読み込み済みの構文木を再利用した。依存先の型引数の個数、ソース、形式の版が変わる場合を検査し、全件の初回解析も独立して計測する。 |

### F　セルフホスト版

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| F01 | 検証済み | 複行文字列と不正な入力の本文、診断、範囲を Rust 版と共通の期待値に合わせる。 | [共通入力](../../nodesrc/test_selfhost_lexer_rust_parity.cts)で 9 例の 203 トークンと、不正なエスケープを含む 35 件の診断コードと範囲を両処理系で照合した。[復号](../../stdlib/neplg2/core/syntax/escape.nepl)では UTF-8 の文字境界を保つ。[長い入力の検査](../../nodesrc/test_selfhost_lexer_scans.cts)は 32,768 バイトの空白と識別子、4,096 個のトークンを扱う。 [整数の診断](../../tests/stdlib/neplg2_negative_literal.n.md)では負号と数値を別々のトークンとして処理し、不正な桁に `type.literal.int_invalid` を表示する。Rust 版と 12 例の診断範囲が一致した。 |
| F02 | 一部対応 | 前置式、パイプ、型ワイルドカードで共通の定義と型を選択する。 | [共通入力](../../nodesrc/test_selfhost_delimiter_parity.cts)の括弧・宣言 23 例と `_` の 22 例が期待と一致した。[引数検査](../../tests/stdlib/neplg2_grouped_argument.n.md)のコンパイル時間の中央値は 66.36 秒から 43.79 秒に短縮した（`d6e674e1c`、各 3 回）。`compiler_check` は前置式と型ワイルドカードの 18 例中 6 例、[関数値](../../tests/compiler/function_value_arguments.n.md)と[遅延変換](../../tests/compiler/iterator_pipeline.n.md)の 19 例中 6 例を誤って受理した。 [パイプの検査](../../stdlib/neplg2/core/check/expr/stage1_pipe.nepl)は左辺の欠落を演算子の位置で報告する。[型パラメータと具体型](../../nodesrc/test_selfhost_type_labels.cts)の名前を区別し、引数の型と戻り値から候補を絞る。 [パイプとブロック](../../tests/stdlib/neplg2_expr_pipe.n.md)で変数や呼び出しを左辺に置き、候補の宣言順と選択した定義の ID を照合した。[確保失敗の検査](../../nodesrc/test_selfhost_expr_allocation.cts)で 3 例の計 81 箇所を調べ、解放漏れは 0 件であった。 [型の縮約](../../stdlib/neplg2/core/resolve/type_resolver/reduce.nepl)では入力を読み取る処理を共通化し、`%.T x` の型注釈と後続の値を分ける。関数型を注釈した場合の消費位置と値を省いた場合の診断を[検査](../../tests/stdlib/neplg2_type_resolver_type_parameters.n.md)した。 [関数の候補の検査](../../nodesrc/test_selfhost_function_pipeline.cts)に関数値、型引数、参照、同じ名前の型、pure 関数からの呼び出しを追加した。119 例で Rust 版と照合した。別に固定した 1,071 例では受理・拒否の一致が 673 件から 724 件に増えた。誤受理 331 件、誤拒否 16 件が残り、受理した例のうち 833 件は未検査の式を含む。 手元では、丸括弧を診断するセルフホスト版と公開関数の仮引数の個数を検査している。 |
| F03 | 一部対応 | 局所関数の型パラメータと取り込みを検査する。 | [局所関数](../../stdlib/neplg2/core/check/module/function_body.nepl)の型パラメータを宣言位置と相対的な深さで区別する。[捕捉の検査](../../stdlib/neplg2/core/check/module/captures.nepl)は選択した関数の呼び出しをたどり、間接的に必要な変数も検出する。[入れ子の総称関数](../../tests/compiler/nested_generics.n.md)の 14 例のうち、trait 制約の第 13 例が残る。 |
| F04 | 一部対応 | 初期化順序と移動を検査し、不正な前方参照を拒否する。 | [初期化の順序](../../stdlib/neplg2/core/check/module/initializers.nepl)を依存関係から決め、循環と未初期化の可変変数を診断する。[前方参照の型](../../nepl-core/tests/let_bindings.rs)では初回の使用位置と初期化式を照合する。[局所関数を介する依存関係](../../stdlib/neplg2/core/check/module/captures.nepl)では、直接・間接に呼び出した関数が参照する外側の変数を検査する。局所関数の宣言より後に定義した不変変数も参照できる。[局所束縛の実行検査](../../nodesrc/test_selfhost_function_pipeline.cts)に加え、線形値の移動に関する照合が残る。 |
| F05 | 一部対応 | 所有権の判定、診断位置、生成コードの値を同じ入力で比較する。 | セルフホスト版の `compiler_check` は[借用](../../tests/compiler/borrow_loop.n.md)の 44 例中 28 例、[フィールドの操作](field_access.md)の 70 例中 39 例を誤って受理した。[線型値](../../tests/compiler/linear.n.md)の 53 例では 32 例を誤って受理した。診断位置と生成コードの比較が残る。 |

#### 修正

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| F06 | 検証済み | 入れ子の型適用と関数型で、引数の階層と順序を型の識別と複製に反映する。 | [型のキー](../../stdlib/neplg2/core/ty/ty/key.nepl)は直接の引数を連続した領域に保存する。[射影と複製の検査](../../tests/stdlib/neplg2_type_key.n.md)で `Box i32` と `Box Box i32` を区別し、後続の引数が型適用の場合も照合した。未解決の推論変数と不正な引数区間を拒否する。 [列挙型の束縛](../../nodesrc/test_selfhost_enum_definition.cts)は 8,192 件の入力を反復処理し、[式の種別の比較](../../nodesrc/test_selfhost_expr_kind_eq.cts)は 6,291 組を検査した。 |
| F07 | 検証済み | セルフホスト版で呼び出しの引数列を式木に格納し、借用元を保持したまま式木を複製する。 | [検査済みの式木](../../stdlib/neplg2/core/check/expr/checked_tree.nepl)は所有する引数列を移動し、借用した列の複製には必要な容量を一度に確保する。[実行検査](../../nodesrc/test_selfhost_checked_tree.cts)で 1 件と 32,768 件の確保回数が一致した。空の式木、自己参照、空ブロック、各確保位置での失敗も検査した。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| F08 | 一部対応 | Rust 版が生成した Wasm と LLVM の両方でセルフホスト版を起動し、受理・拒否・位置を検査する。 | [セルフホスト版の検査](../../nodesrc/test_selfhost_function_pipeline.cts)に用いるプログラムを Rust 版で Wasm と LLVM に出力した。正常な関数の解析結果と、引数の型が合わない場合の `type.overload.no_match`、バイト範囲 105〜109 が一致した。次世代のコンパイラの再構築と生成物の照合が残る。 |

### G　エディタと検査基盤

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| G01 | 検証済み | LSP が未保存の依存先を参照し、閉じた文書の内容を破棄する。 | [未保存の依存先と再解析](../lsp_api.md#編集中の文書と依存先)を検査した。変更文書と推移的な依存元 2 件を各 1 回検査し、無関係な文書は対象から除いた。[文書の終了通知](../../nepl-lsp/src/document_tests.rs)で未保存の本文と診断を破棄し、以後はディスク上の内容を参照する。 |
| G02 | 検証済み | エディタの文書の版と型検査・所有権検査の診断を対応させる。 | [型検査と所有権検査](../lsp_api.md#型検査と所有権検査)は同じ読み込み結果を使用する。依存先の版 3 の変更を依存元の版 8 に通知し、遅れて届いた版 2 の変更は破棄した。[移動後の使用](../../nepl-lsp/src/document_tests.rs)では使用位置と移動元、修正後は空の診断を確認した。 |
| G03 | 検証済み | GUI 再開テストが照合前の終了を検出する。 | [Web フォントの描画再開](../../nodesrc/test_gui_font_web_registered_budgeted_run_polling_loop_runtime.js)を 3 個の Wasm インスタンスで検査した。タイマー登録失敗で `13`、イベント取得失敗で `14`、再開成功で `12` を返し、各ホスト関数の呼び出し回数が一致した。[親プロセス](../../nodesrc/test_gui_runtime_child.js)は終了コード 0 でも結果の欠落、不完全な JSON、回数の相違を拒否する。 [イベント駆動の再開](../../nodesrc/test_gui_font_web_registered_budgeted_run_loop_runtime.js)では、待機、即時実行、タイマーによる再開、異常時の終了を含む 12 例の戻り値とタイマーの設定を照合した。 |
| G04 | 検証済み | Resource IR のモジュール検査で存在しない宣言を拒否し、同じファイルの再読を省く。 | `526880ea5`。[nodesrc/test_resource_checker_responsibility.js](../../nodesrc/test_resource_checker_responsibility.js) の宣言 5 例で検査した。497 ファイルの読み出しは 243,153 回から 497 回になった。 |
| G05 | 検証済み | チュートリアルの本文を総ルビに統一し、表示を確認する。 | [入門編](../../tutorials/getting_started/00_index.n.md)の全 30 ファイルに 1,022 件のルビを付けた。[表示検査](../../nodesrc/test_tutorial_getting_started_render.js)では通常版とプレイグラウンド版の全 60 ページを Chrome で幅 1,280 px と 390 px で確認した。リンクのラベルに含むルビ、目次の順序、本文の折り返しを検査した。実行例 24 件が通過した。 標準ライブラリの [NM パーサ](../../stdlib/nm/parser/scanner.nepl)でも入門編 125 行を検査し、HTML と JSON の両方でルビとその前後の文字列が一致した。 |
| G06 | 一部対応 | 文書テストが実際の返り値、エラー、出力を検査する。 | [tests/compiler/shadowing.n.md](../../tests/compiler/shadowing.n.md) の停止中の例を復帰した。[StreamWriter](../../stdlib/std/streamio/writer/state.nepl) と追記処理の文書テスト 15 件で標準出力を照合した。[JSON の組み立て](../../stdlib/tests/json.n.md)は 13 件の値、標準出力と終了コードを検査する。 [core/field](../../stdlib/core/field.nepl) の 4 例を Wasm と LLVM で検査した。 [WASI コマンド](wasi_command.md)の非ゼロ終了とトラップを区別し、Wasmer の有無を変えて TUI を含む 10 件の終了と出力を照合した。 [LLVM の戻り値](wasi_command.md#llvm-の戻り値とプロセスの終了状態)は 32 ビットで記録し、Windows と WSL で `256`、`-1`、`i32` の両端を Wasm と照合した。 [並行検査](wasi_command.md#並行検査の完了条件)では、完了通知の重複と検査結果の欠落を検出する。Wasm と LLVM の各 175 件で予定したテスト ID と結果が一致した。 [コンパイラがトラップした場合](wasi_command.md#コンパイラのトラップ)は `compile_fail` を失敗とし、[停止した Worker](../../nodesrc/test_tests_worker_results.cts) を後続の検査から除く。 [標準ライブラリの指定](wasi_command.md#テストで使用する標準ライブラリ)を両バックエンドで共有し、指定先を読み込めない場合は `compile_fail` の検査を成功とみなさない。 [セルフホスト版の文書検査](../../nodesrc/test_selfhost_documentation_contract.js)で、モジュールおよび宣言の説明の欠落は 0 件になった。文書テストの有無と記載内容の検査は区別している。 [文字を追加する例](../../tests/stdlib/string_char.n.md)では実行時の出力 3 件と、型を省いた文字が複数の候補に適合する場合の診断を区別して検査する。 [GUI の通常ビルド](../../nodesrc/test_gui_font_registered_join_geometry_normal_compile.js)は 37 モジュール 122 関数について、診断の種類、ファイル名と参照位置を照合し、テスト専用の関数が見える場合や依存先で別のエラーが発生した場合に失敗する。 |

### H　形式証明

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| H01 | 検証済み | 無効なエスケープの処理が文字境界と前進を保ち、末尾を越えないことを証明する。 | [検証方法と証明の範囲](../../verification/README.md)を参照。字句解析器が直接呼ぶ `escape_end` と `next_char_boundary` を Verus で検証した。全 1,112,064 個の Unicode スカラー値で復帰位置が Rust の UTF-8 符号化と一致した。入力の妥当性と開始位置の文字境界は事前条件である。 |
| H02 | 一部対応 | メモリ配置と添字の範囲を証明する。 | [静的文字列とバイト添字](../../verification/README.md#静的文字列の配置とバイト添字)の 4 件と[ヒープの終端と空きブロック](../../verification/README.md#ヒープの終端と空きブロック)の 6 件を Verus で検証した。静的文字列の配置には Rust の実装を使用し、NEPL の算術は数理モデルで検証した。空きリスト全体の不変条件と領域の生存期間の証明が残る。 [反復中の一時領域](../../verification/README.md#wasm-の反復間で保持する集成型)について、確保された範囲内での転送と値の保存を検証した。 |
| H03 | 未着手 | 型の単一化と置換で選択した型が保存されることを証明する。 | B07 の呼び出しと候補の巻き戻しを対象にする。 |
| H04 | 未着手 | 所有者の移動と解放が経路ごとに一度であることを証明する。 | D01 の成功と回収を分け、D03 で合流する場合を含める。 |
| H05 | 一部対応 | 最適化と検査結果の再利用でプログラムの意味が保存されることを証明する。 | [Wasm で集成型を移動するモデル](../../verification/aggregate_frame.rs)で、転送元が重なる場合を含め、各変数の値と先行領域の保存を検証した。最適化対象の選択と E03〜E06 の検査結果・生成コードの同値性が残る。 |

### I　コンパイラ基盤

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| I01 | 検証済み | 言語に依存しない IR を検査し、命令列をメモリ内で後段へ渡す。 | [検証器](../../stdlib/compiler/ir/verify.nepl)は `Vec IrInstruction` を順に検査し、成功時に同じ命令列を `IrFunction` に移す。失敗時には領域を解放する。[異常系の検査](../../tests/compiler/backend_ir.n.md)では不正な参照、範囲、型、返却命令と、未検証の関数の直接構築を拒否した。 [引数の検査](../../tests/compiler/backend_arguments.n.md)では宣言した個数、参照位置と実行時の入力数を区別する。 |
| I02 | 検証済み | 参照実行器で整数演算、比較、選択、トラップを再現する。 | [参照実行器](../../stdlib/compiler/ir/interpreter.nepl)で `i32` 演算、比較と評価済みの値の選択を実装した。[実行検査](../../tests/compiler/backend_rpn.n.md)ではゼロ除算、最小値を −1 で割った場合の商と剰余、選択前の停止位置を照合した。 |
| I03 | 検証済み | セルフホスト版の検査結果から共通 IR を構築する。 | [NEPL からの変換](../../stdlib/neplg2/core/lower/ir.nepl)では 0〜4 個の `i32` を受け取り `i32` を返す純粋関数を扱う。[仮引数](../../stdlib/neplg2/core/lower/ir/parameters.nepl)を定義 ID で識別し、未使用の `_` を含めて宣言上の位置を保つ。[前置式とパイプの検査](../../tests/compiler/backend_nepl.n.md)では名前の重複と型の誤りも照合した。 |
| I04 | 検証済み | 第二の入力言語として逆ポーランド記法を共通 IR に変換する。 | [逆ポーランド記法の実装例](../../examples/compiler/rpn/frontend.nepl)を `examples/compiler/rpn/` に置いた。[基盤の依存関係](../../nodesrc/test_compiler_layers.cts)を検査し、各言語の文法を共通 IR と出力処理から分離した。[構文と型の検査](../../tests/compiler/backend_rpn.n.md)で整数の範囲、オペランドの過不足、型、UTF-8 のバイト位置を確認した。 |
| I05 | 検証済み | 共通 IR から直接 Wasm を生成し、参照実行器と照合する。 | [Wasm 生成器](../../stdlib/compiler/backend/wasm.nepl)は検証済み関数を借用し、ホスト関数に依存しないモジュールを生成する。[参照実行器との比較](../../nodesrc/test_multilang_wasm.cts)で演算とトラップを照合し、局所変数とセクション長の境界を検査した。 |
| I06 | 検証済み | 共通 IR を版付きバイナリで保存し、読み込み時に整合性を検査する。 | [NIR 形式](../../stdlib/compiler/ir/binary.nepl)の第 1 版は命令数、長さと検査値を保持し、復元時に参照順と型を再検査する。[保存と復元の検査](../../nodesrc/test_multilang_cache.cts)は途中で切れた入力、不正な型や参照、確保失敗と書き込み失敗を含む 8 件が通過した。 0 引数と 2〜4 引数を保存する第 2 版はヘッダに引数の個数を加えた。1 引数には第 1 版を使用する。 |
| I07 | 検証済み | Arm Cortex-M33 用の Thumb 命令を生成し、参照実行器と照合する。 | [Thumb 生成器](../../stdlib/compiler/backend/arm/thumb.nepl)が生成した単一関数を [Cortex-M33 のエミュレータ](../../nodesrc/test_multilang_thumb.cts)で実行した。2 か所のコード配置、結果と停止理由、保存レジスタとスタックを照合した。`3x + 1` の一時領域は [値の参照範囲](../../stdlib/compiler/backend/common/frame.nepl)から 8 バイトと求めた。実機は I08 で扱う。 |
| I08 | 未着手 | RP2350 単体でソースを読み、AOT コンパイルしたプログラムを Flash から XIP で実行する。 | SD カードまたは UART を入力とする。SRAM と Flash の使用範囲、既存のプログラムの保護、実行結果を実機で検査する。PC でコンパイルする E09 と分けて判定する。 |
| I09 | 検証済み | 括弧なしの前置式で、引数ごとに言語や文脈を切り替える。 | 手元の[前置式の構築](../../stdlib/compiler/syntax/prefix.nepl)は各引数の文脈と親のソース位置を保持する。[境界の検査](../../tests/compiler/prefix_context.n.md)で 64 引数、深さ 4,096、内側から外側への復帰、未完の式と余分な入力を確認した。 |
| I10 | 検証済み | 異なる言語で検証した純粋な整数関数をメモリ上で合成する。 | 手元の[関数合成](../../stdlib/compiler/ir/compose.nepl)は型番号と引数の個数を検査し、元の評価順とソース位置を保持する。[NEPL と逆ポーランド記法の両方向](../../nodesrc/test_ir_composition.cts)で参照実行器と Wasm の値、停止理由、停止位置を照合した。対象は 0〜4 引数の直線的な命令列である。 |
| I11 | 検証済み | 一つの前置式で同じ語に異なる引数の個数と演算規則を与え、複数の出力先で結果を照合する。 | 手元の[二つの言語を混ぜる例](language_composition.md)では、`minus` が位置に応じて単項の符号反転と二項の減算になる。[26 式と 14 入力](../../nodesrc/test_mixed_language.cts)で期待値、参照実行器、Wasm が一致した。混在式 6 例を含む 17 入力を[機械語 7 種、各 2 配置](../../nodesrc/test_multilang_targets.cts)で照合した。 |
| I12 | 一部対応 | 共通 IR の式全体をテキストとバイナリの両方で括弧なしの前置順に保存する。 | [直線的な関数](ir_prefix.md)について、[321 関数の照合](../../nodesrc/test_ir_prefix_order.cts)で全 13,399 命令の演算、値、参照先、ソース位置が一致した。[NIR 第 4 版](ir_prefix.md#バイナリ形式-nir-第-4-版)は[固定例 9 件と書き込み障害 208 通り](../../nodesrc/test_ir_prefix_binary.cts)を検査した。分岐と関数呼び出しの前置表現が残る。 |
| I13 | 一部対応 | NEPL3 へコンパイラ基盤を移す際に、既存の IR、実行結果、診断位置を再現できるようにする。 | 手元で[NEPL3 の構文規則](https://github.com/neknaj/NEPL3/blob/5e615c8b924d7808921e92be4f2ea898835766a2/doc/spec/00-contract.md#L46-L53)に従い、[共通 IR の文法](ir_prefix.md#nepl3-への移行)を登録した。20 例の 101 語で演算とソース位置が一致し、正常な 11 例で命令数と実行結果が一致した。独立した実装による保存形式の互換性と診断の照合が残る。 |

### J　差分検査・JIT・ホットリロード

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| J01 | 検証済み | コンパイラ基盤を使う全言語に共通の差分検査と実行準備を提供する。 | [編集ごとの検査](../../web/src/runtime/live-program.ts)では、関数 ID、ソース、依存先、処理系が同じ関数を再利用する。[2 言語の統合検査](../../nodesrc/test_live_cli.mts)で片方を編集したときの再検査は 1 件、同じ入力の実行時は 0 件だった。[コンパイラの交代と依存先の変化](../../nodesrc/test_live_program.mts)も再検査の対象である。 [同梱コンパイラの再構築](../../nodesrc/test_live_sources.mts)では間接的な依存先の変更も検出する。 |
| J02 | 検証済み | `nepl check --watch` がファイルの変更を監視し、依存先を含む最新版の検査と実行準備を行う。 | [監視処理](../../nodesrc/live/watch.mts)はソース、依存ファイル、外部コンパイラの変更を検出する。[統合検査](../../nodesrc/test_live_cli.mts)でファイルの置換、削除、復元、UTF-8 の誤りとコンパイラの交代を確認した。起動前に関数の型を照合し、監視側では利用者のプログラムを実行しない。 |
| J03 | 検証済み | `nepl jit` が別プロセスで検査済みの最新版を実行する。 | [実行プロセス](../../nodesrc/live/run.mts)は初回に全関数を取得し、その後は[変更された関数](../../nodesrc/live/protocol.mts)だけを受信する。[CLI の検査](../../nodesrc/test_live_cli.mts)で初回接続、検査失敗後の新規起動の拒否、監視なしでの起動、終了コード 7 と 23 を確認した。 |
| J04 | 一部対応 | エディタの Run までに差分解析と JIT の準備を終え、実行要求後の再検査とコード生成を 0 件にする。 | [解析用 Worker](../../web/src/language/neplg2/neplg2-analysis-worker.ts)が検査した HIR から Wasm を生成し、`WebAssembly.Module` を準備する。[通常のビルドとの比較](../../nodesrc/test_editor_preparation.mts)では依存先を変えた 3 例で診断と Wasm が一致した。[Chrome](../../web/test_playground.cts)で未保存の値 17 を 2 回実行した際のコンパイル要求は 0 件、ファイルを 23 に変更した場合は 1 件だった。実行を指定してから最初の出力を得るまでの実時間の測定が残る。 |
| J05 | 検証済み | ループの反復と GUI のフレームの境界でホットリロードし、プログラムの状態を保持する。 | [端末での反復](../../nodesrc/test_live_cli.mts)と [GUI の連続描画](../../web/test_live_view.mts)で、NEPL の更新関数と逆ポーランド記法の描画関数を呼び出した。型エラーの間は両方の旧関数を維持し、修正後の次のフレームで同時に切り替えた。状態は `i32` 1 個である。[実行例](live_execution.md#gui-のホットリロード)では `nepl jit --gui` でフレームごとの値と版を確認できる。 |
| J06 | 一部対応 | 検査に失敗した版、古い版と互換性のない版の差し替えを拒否する。 | [版と関数の照合](../../nodesrc/test_live_program.mts)で型の不一致、関数 ID の変更、差分の欠落、読み込み失敗、検査完了順の逆転を検出した。失敗時は実行中の関数と状態を維持する。現在共有できる状態は `i32` 1 個である。構造体の配置が変わる場合の検査が残る。 |

### K　出力先別の AOT・JIT

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| K01 | 一部対応 | WebAssembly（Wasm）の AOT 出力と JIT 実行を提供する。 | [Wasm 生成器](../../stdlib/compiler/backend/wasm.nepl)は wasm32 の関数を直接出力する。生成したモジュールを保存して実行する経路と、[メモリ上で実行する経路](../../web/src/runtime/live-program.ts)を確認した。WASI と WASIX の入出力を個別に検査する。 [0〜4 引数の出力](../../nodesrc/test_multilang_arguments.cts)では、未使用の引数を含めて宣言の順序を保持する。 |
| K02 | 一部対応 | x86（IA-32）の AOT と JIT に対応する。 | [x86 生成器](../../stdlib/compiler/backend/x86.nepl)の i386 System V ABI を[エミュレータ](../../nodesrc/test_multilang_x86.cts)で検査した。681 入力を 2 か所で実行し、1,362 回で参照実行器と一致した。[ELF32](../../tests/compiler/backend_elf.n.md) を WSL の GNU ld で C とリンクし、65,538 入力を実行した。ネイティブの JIT と差し替えが残る。 |
| K03 | 一部対応 | AMD64（x86-64）の AOT と JIT に対応する。 | [AMD64 の機械語](../../tests/compiler/backend_x86.n.md)は System V ABI の 1,362 回と Windows x64 の 1,354 回で結果、停止理由と保存レジスタを照合した。[ELF64 と COFF](../../tests/compiler/backend_object.n.md) を C とリンクし、Linux の GNU ld、Windows の LLD と link.exe の各構成で 65,538 入力の結果が一致した。実機での JIT と差し替えが残る。 [引数と ABI の検査](../../nodesrc/test_multilang_arguments.cts)で 0〜4 引数の関数を実行した。全 9 対象の ELF と COFF は計 179 個で、各 2 か所に配置した。 手元の[Windows x64 の配置](../../stdlib/compiler/backend/x86/home.nepl)は直線的な命令列で同時に使う値を数え、8 個までを受理する。9 個目が必要な位置も検査した。 |
| K04 | 一部対応 | Arm Cortex-M33 の Thumb 命令で AOT と JIT を実行する。 | [エミュレータ](../../tests/compiler/backend_thumb.n.md)で 659 入力を 2 か所に配置し、1,318 回実行した。正常終了 1,284 回、ゼロ除算 30 回、商の範囲外 4 回である。[ELF32 のリンク検査](../../tests/compiler/backend_elf.n.md)で Thumb の属性と C からの呼び出しを確認した。実機の SRAM 上の JIT と外部 Flash からの XIP は未検証である。 |
| K05 | 一部対応 | Arm AArch64 の AOT と JIT に対応する。 | [AArch64 の生成器](../../stdlib/compiler/backend/arm/aarch64.nepl)を [AAPCS64 の検査](../../nodesrc/test_multilang_aarch64.cts)で照合した。エミュレータで 679 入力を 2 か所に配置し、正常復帰 1,324 回、ゼロ除算 30 回、商の範囲外 4 回が一致した。[ELF64](../../tests/compiler/backend_elf.n.md) を LLD で C とリンクし、2 か所に配置して実行した。実機の命令キャッシュの同期と差し替えが残る。 |
| K06 | 一部対応 | RISC-V の RV32 と RV64 で AOT と JIT を実行する。 | [RISC-V 生成器](../../stdlib/compiler/backend/riscv.nepl)は RV32I、RV32IM、RV64I、RV64IM を区別する。[実行検査](../../tests/compiler/backend_riscv.n.md)では各幅 688 入力を 2 か所で実行し、各 1,376 回の結果と停止理由が一致した。[ELF32 と ELF64](../../tests/compiler/backend_elf.n.md) の属性、C からの呼び出しと RV64 の符号拡張を確認した。実機での実行と差し替えは未検証である。 |

### L　NEPL の言語機能と共通 IR

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| L01 | 一部対応 | 関数型を含む引数列と結果型を表し、各出力先の ABI に従って渡す。 | [型と関数の配置](compiler_language_coverage.md#実装の配置)に従い、手元のモジュール型表に `i32`、`bool`、関数型を登録した。引数、戻り値、effect を照合し、Wasm では関数表の添字を渡す。各 CPU の ABI における関数値の検査が残る。 |
| L02 | 一部対応 | 複数の関数、直接呼び出し、再帰、前方参照を扱う。 | [手元の変換処理と参照実行器](compiler_language_coverage.md#実装の配置)では、宣言を本体に先立って登録する。前方参照、再帰後の値の保持、相互再帰の上限を確認した。各 CPU の呼び出し規約との照合が残る。 |
| L03 | 一部対応 | 高階関数の引数、返却、保持と間接呼び出しを実行する。 | [手元の高階関数の検査](compiler_language_coverage.md#関数値の指定)で引数、返却、返却直後の適用を確認した。直接・間接呼び出しを含む 5 関数から 216 バイトの Wasm を生成し、41 に対して 42 と 40 を得た。関数を返す関数を引数に取る型の照合、集約型への格納と各 CPU の間接呼び出しが残る。 |
| L04 | 未着手 | 局所関数の捕捉とクロージャ環境の寿命、所有権を検査して実行する。 | [局所関数の検査](../../tests/compiler/functions.n.md)では、現行の Rust 版も環境を捕捉した関数の値化を拒否する。借用した環境の持ち出し、移動した値の再利用と二重破棄を防ぐ。 |
| L05 | 一部対応 | 基本型、数値変換、比較、境界値と停止経路を扱う。 | [参照実行器](../../stdlib/compiler/ir/interpreter.nepl)は `i32` と比較結果を扱う。[NEPL の型](../../nepl-core/src/types.rs)に従い `unit`、`never`、`bool`、`u8`、`char`、`f32` も検査する。 |
| L06 | 未着手 | 構造体、タプル、列挙型の構築、射影、分解と受け渡しを実行する。 | [関数型のフィールド](../../nepl-core/tests/resource_ir/function_fields.rs)を含む集約型で、配置、引数、戻り値、タグとペイロードを照合する。 |
| L07 | 一部対応 | 条件分岐、`match`、ループ、途中の復帰を実行する。 | [手元の分岐の検査](compiler_language_coverage.md#実装の配置)で分岐先と合流位置を照合する。条件を満たす側だけを実行することを参照実行器で確認した。`match`、ループ、途中の復帰が残る。 |
| L08 | 未着手 | 文字列、バイト列、参照、Box、動的配列、確保と解放を扱う。 | [Vec の map](../../stdlib/alloc/collections/vec/transform/map.nepl)と [filter](../../stdlib/alloc/collections/vec/transform/filter/select.nepl)を含む実装で、借用、移動と失敗時の所有者を照合する。 |
| L09 | 未着手 | オーバーロード、総称関数、trait 実装の選択を具体化後まで保持する。 | [関数値と型引数](../../nepl-core/tests/overload/function_values.rs)の定義、型、effect を照合する。選択済みの定義を ID で渡し、再帰する実体を重複生成しない。 |
| L10 | 未着手 | モジュール間の呼び出し、外部関数、組み込み演算と実行環境の入出力を扱う。 | [import の検査](../../nepl-core/tests/import_clause.rs)を参照し、ホスト非依存の構成、WASI、WASIX、ネイティブを区別する。 |
| L11 | 未着手 | 関数参照を含むモジュールを保存し、依存先の変更に応じて再検査する。 | [保存と復元の条件](compiler_language_coverage.md)に従い、関数 ID、署名、型の配置と依存先を検査する。単一関数の NIR は I06 で扱う。 |
| L12 | 未着手 | 共通基盤で標準ライブラリ、サンプル、セルフホスト版を構築し、再構築する。 | [移行条件](compiler_language_coverage.md)に従い、初期コンパイラとその後の各世代で受理、診断、実行結果、生成物を照合する。言語機能を省いた検査用プログラムは中間段階として扱う。 |

## 更新方法

同一の反例は一つの ID で追跡する。関連するテストを増やしても分母は増やさない。独立した条件を追加した場合は新しい ID を割り当てる。再発した項目は同じ ID を一部対応に戻す。新旧の比較には ID と基準日を使う。

この文書の基準日、状態、根拠を更新し、リポジトリ直下で次のコマンドを実行する。集計には Node.js 24 を使う。判定の根拠は人が確認する。集計処理はテストを実行しない。

```sh
node nodesrc/implementation_progress.cts --write
node nodesrc/implementation_progress.cts --check
node nodesrc/implementation_progress.cts --html tmp/implementation_progress.html
node nodesrc/implementation_progress.cts --json
```

Chrome で `node --test web/test_implementation_progress.cts` を実行すると、全項目の一覧と詳細にあるリンク、文書内の参照先、履歴、項目の区分と画面幅による表示を検査する。検査用の HTTP サーバーは実行時に空きポートを選択し、終了時に停止する。

左欄の「作業別」では「修正進捗」と「新規実装進捗」を区別する。既存機能の不具合や性能の改善を修正に、新しい API、検査機能、処理系、形式証明の追加を新規実装に分類する。判定表では分野ごとに `#### 修正` または `#### 新規実装` の見出しを指定する。分野の先頭は既定で修正とする。「計画別」では[進捗表の初版](https://github.com/neknaj/NEPLg2/commit/8c32a8ea6997e0ca444801fcfd226c0cef18a67b)に掲載した 56 件を「当初の計画」、以後に登録した項目を「追加項目」として別々に集計する。初版の ID は固定し、根拠の追記や判定の変更後も区分を維持する。各表の行は分野、列は項目番号を示す。右欄には全項目をまとめて表示し、作業の種類と「追加」の印を併記する。作業、計画、分野、状態を組み合わせて絞り込める。マスを選択すると該当する行と判定の根拠を表示する。状態や分野で絞り込んでも全体の分母は一定に保つ。再生成時に [Issue 台帳](../../issues/README.md)の各ファイルから従来の集計も更新する。根拠のファイルへのリンクには、HTML の出力先からの相対パスを用いる。

[この PC の作業進捗](http://127.0.0.1:4173/)は `node nodesrc/implementation_progress.cts --serve` で配信する。表示中のタブは 5 秒ごとに更新を確認する。新しい配信サーバーは HTTP の HEAD で版を照合し、既に起動していた旧版では HTML 内のデータを照合する。判定表、性能比較、HTML テンプレート、Issue 索引の更新日時、Git の HEAD に変更があり、再生成に成功した場合にだけ再読み込みする。検索条件、並び順、選択項目、スクロール位置は維持する。非表示のタブは表示を再開した時点で確認する。

通信や生成に失敗したときは直前の表示を保ち、次の周期に再試行する。配信対象は進捗ページと、生成時に根拠として指定したリポジトリ内のファイルに限る。`--html` で保存したファイルを直接開くと、その時点の内容をオフラインで参照できる。

左欄に HTML の生成日時、生成時の HEAD のコミット日時とハッシュ、未コミットの変更の有無を表示する。日時はすべて日本時間（JST）である。各項目の「実装」は根拠に明記したコミット、「判定」は判定表の状態や根拠を変更したコミット、「登録」は初回の判定表を作成したコミット、「追加」はその後に項目を追加したコミットを示す。いずれも Git のコミット日時を用いる。テストを実行した時刻は推定しない。

一覧の初期設定は「新しい順」である。判定表に未コミットの変更がある項目を先頭に置き、実装、判定、追加のうち直近のコミット日時で並べる。初回登録の記録しかない項目は末尾に置き、日時欄に「—」を表示する。未解決 Issue は台帳の更新日で並べる。同じ日時の項目は台帳順を保つ。「ID 順」または「番号順」で元の順序に戻せる。

「最近の更新」には、絞り込み条件に合う更新を一覧の並びにかかわらず最大 3 件表示する。項目を選択すると一覧の該当行に移動し、下欄に詳細を表示する。短縮ハッシュを選択すると、コミットの件名と完全なハッシュを確認できる。
