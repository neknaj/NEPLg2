# NEPLg2.1 の作業進捗

基準日 2026-12-30

[実装方針](https://github.com/neknaj/NEPLg2/wiki/implementation_policy_neplg2_1)と[レビュー](https://github.com/neknaj/NEPLg2/wiki/review_20261224)を起点に、[12 月 27 日の再検査](https://github.com/neknaj/NEPLg2/wiki/review_20261227)と追加要望を反映した。起点のソースは [661affde6](https://github.com/neknaj/NEPLg2/tree/661affde601b8947bcadee1ba597995024c65caa) である。既存機能の修正と新規実装を完了条件ごとに数える。作業別と計画別は同じ項目を二つの観点で集計したものである。項目の規模は異なり、残りの工数や未発見の不具合の数はこの比率から推定できない。

この表は同じコミットに含む処理系、標準ライブラリ、利用例、検査を対象とする。「手元」は開発環境での検証を示す。GitHub Actions の結果は別に確認する。[分野 L の実装の配置](compiler_language_coverage.md#実装の配置)に各機能の実装先を示す。

<!-- progress:start -->
**全 182 件のうち 83 件を検証済み（45.6%）。残り 99 件。**

### 修正進捗

| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |
|---|---:|---:|---:|---:|---:|---:|
| A　仕様と共通テスト | 7 | 6 | 1 | 0 | 0 | 85.7% |
| B　名前解決と型検査 | 16 | 14 | 1 | 1 | 0 | 87.5% |
| C　標準ライブラリと利用例 | 21 | 13 | 8 | 0 | 0 | 61.9% |
| D　Resource IR と所有権 | 14 | 10 | 4 | 0 | 0 | 71.4% |
| E　コンパイルと実行 | 11 | 6 | 5 | 0 | 0 | 54.5% |
| F　セルフホスト版 | 4 | 2 | 2 | 0 | 0 | 50.0% |
| G　エディタと検査基盤 | 15 | 5 | 9 | 1 | 0 | 33.3% |
| 小計 | 88 | 56 | 30 | 2 | 0 | 63.6% |

### 新規実装進捗

| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |
|---|---:|---:|---:|---:|---:|---:|
| B　名前解決と型検査 | 4 | 0 | 3 | 1 | 0 | 0.0% |
| C　標準ライブラリと利用例 | 26 | 10 | 13 | 3 | 0 | 38.5% |
| D　Resource IR と所有権 | 2 | 0 | 2 | 0 | 0 | 0.0% |
| E　コンパイルと実行 | 10 | 2 | 8 | 0 | 0 | 20.0% |
| F　セルフホスト版 | 6 | 1 | 5 | 0 | 0 | 16.7% |
| H　形式証明 | 5 | 1 | 2 | 2 | 0 | 20.0% |
| I　コンパイラ基盤 | 17 | 9 | 6 | 2 | 0 | 52.9% |
| J　差分検査・JIT・ホットリロード | 6 | 4 | 2 | 0 | 0 | 66.7% |
| K　出力先別の AOT・JIT | 6 | 0 | 6 | 0 | 0 | 0.0% |
| L　NEPL の言語機能と共通 IR | 12 | 0 | 5 | 7 | 0 | 0.0% |
| 小計 | 94 | 27 | 52 | 15 | 0 | 28.7% |

### 当初の計画

| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |
|---|---:|---:|---:|---:|---:|---:|
| A　仕様と共通テスト | 5 | 5 | 0 | 0 | 0 | 100.0% |
| B　名前解決と型検査 | 9 | 9 | 0 | 0 | 0 | 100.0% |
| C　標準ライブラリと利用例 | 12 | 10 | 2 | 0 | 0 | 83.3% |
| D　Resource IR と所有権 | 6 | 3 | 3 | 0 | 0 | 50.0% |
| E　コンパイルと実行 | 8 | 6 | 2 | 0 | 0 | 75.0% |
| F　セルフホスト版 | 5 | 1 | 4 | 0 | 0 | 20.0% |
| G　エディタと検査基盤 | 6 | 5 | 1 | 0 | 0 | 83.3% |
| H　形式証明 | 5 | 1 | 2 | 2 | 0 | 20.0% |
| 小計 | 56 | 40 | 14 | 2 | 0 | 71.4% |

### 追加項目

| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |
|---|---:|---:|---:|---:|---:|---:|
| A　仕様と共通テスト | 2 | 1 | 1 | 0 | 0 | 50.0% |
| B　名前解決と型検査 | 11 | 5 | 4 | 2 | 0 | 45.5% |
| C　標準ライブラリと利用例 | 35 | 13 | 19 | 3 | 0 | 37.1% |
| D　Resource IR と所有権 | 10 | 7 | 3 | 0 | 0 | 70.0% |
| E　コンパイルと実行 | 13 | 2 | 11 | 0 | 0 | 15.4% |
| F　セルフホスト版 | 5 | 2 | 3 | 0 | 0 | 40.0% |
| G　エディタと検査基盤 | 9 | 0 | 8 | 1 | 0 | 0.0% |
| I　コンパイラ基盤 | 17 | 9 | 6 | 2 | 0 | 52.9% |
| J　差分検査・JIT・ホットリロード | 6 | 4 | 2 | 0 | 0 | 66.7% |
| K　出力先別の AOT・JIT | 6 | 0 | 6 | 0 | 0 | 0.0% |
| L　NEPL の言語機能と共通 IR | 12 | 0 | 5 | 7 | 0 | 0.0% |
| 小計 | 126 | 43 | 68 | 15 | 0 | 34.1% |

<!-- progress:end -->

検証済みの項目だけを分子に含める。実装と対象のテストを照合し、その不具合に依存していた迂回策も利用側から除いた時点で検証済みとする。後続の別の処理系や未調査の利用例は別項目で追跡する。一部対応は実装または検証が途中の項目、未着手は対処すべき条件が判明している項目、未判定は変更の要否や仕様の判断が残る項目を指す。

[性能比較](./performance_comparison.md)に各項目の目的、有効な比較、測定日と比較対象を示す。初回コンパイル、生成した Wasm の初回と反復時の実行、メモリ使用量、描画時間を区別する。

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
| A07 | 一部対応 | 式、型、宣言とコンパイル指令で丸括弧を拒否し、前置式、パイプ、字下げで呼び出しの範囲を決める。 | [構文の検査](../../nodesrc/test_nepl_source_syntax.cts)は標準ライブラリ、サンプル、文書テスト、埋め込みソースを対象とする。[両処理系の検査](../../nodesrc/test_selfhost_delimiter_parity.cts)では `#wasm` と `#llvmir` の宣言を含め、最初の丸括弧に `parser.parentheses_not_allowed` を報告し、UTF-8 の 1 バイトの範囲を示す。引用符を含む文字リテラルと後続のコメントも[字句解析](../../nepl-core/tests/lexer.rs)で検査した。GUI と文書全体の照合を継続している。 |

### B　名前解決と型検査

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| B01 | 検証済み | 式内で `%Vec .` の要素型を決定し、手掛かりのない new を拒否する。 | `6b6ae6ec2`。[tests/compiler/type_wildcards.n.md](../../tests/compiler/type_wildcards.n.md) で受理と拒否を確認した。[vec/storage/fill.nepl](../../stdlib/alloc/collections/vec/storage/fill.nepl) の重複した指定を除いた。 |
| B02 | 検証済み | 名前付き型パラメータの宣言範囲を守り、同名の型を独立に具体化する。 | `6b6ae6ec2`、`b21fcbf09`。[nepl-core/tests/type_labels.rs](../../nepl-core/tests/type_labels.rs) と [tests/compiler/nested_generics.n.md](../../tests/compiler/nested_generics.n.md) で未宣言の型と矛盾も検査した。 |
| B03 | 検証済み | 仮引数、let、match の `_` に名前を与えず、右辺の評価と所有権の移動を保つ。 | [型と値のワイルドカード](../../tests/compiler/type_wildcards.n.md)で右辺の評価回数と移動後の再利用を検査した。[領域の所有権](../../nepl-core/tests/resource_ir/owner_discard.rs)では `let _` と `Result::Ok _` による未解放を `_` の位置で検出し、同じ式の診断を一件にまとめた。 [unit を渡す呼び出し](../../tests/compiler/unit_arguments.n.md)では実引数を順に一度ずつ評価する。Wasm と LLVM はどちらも標準出力が `ABCD`、終了コードが `42` となった。 |
| B04 | 検証済み | 入れ子の関数が定義位置の変数を取り込み、同名の局所変数と区別する。 | `b21fcbf09`。[nepl-core/tests/type_labels/nested_functions.rs](../../nepl-core/tests/type_labels/nested_functions.rs) で兄弟関数、孫関数、再帰と関数値の呼び出しを確認した。 |
| B05 | 検証済み | パイプと前置式で外側の期待型を new、unwrap_ok、push に伝える。 | `fab8479c9`、`d522df091`。[Vec と Stack の識別](../../nepl-core/tests/overload/pipe_chain.rs)を検証し、両者の用例から冗長な型引数を削除した。[分岐内で借用を渡す例](../../nepl-core/tests/if.rs)では、型注釈のない `let` でも最も内側の関数の仮引数を使う。 [match の分岐の末尾](../../nepl-core/tests/overload/match_results.rs)にも外側の期待型を伝える。照合対象と途中の文は個別に検査する。 [式末の呼び出し](../../tests/compiler/overload_arity.n.md)では引数を取らない同名関数を候補に含める。宣言と取り込みの順を変えて前置式、入れ子の呼び出し、パイプを検査した。 手元の検査では、[後続の引数](../../nepl-core/tests/overload/following_arguments.rs)に複数の呼び出しと引数なしの関数を含めても、先行する呼び出しの型が宣言順によらず一致した。 |
| B06 | 検証済み | 同じブロックの再宣言と最初の使用を区別し、非 mut の初期化を一度だけ行う。 | 2026-12-28 14:11:59 JST　[可視な名前の優先](../../nepl-core/tests/let_bindings.rs)を検査し、局所変数の宣言に先行する引数なし関数の呼び出しを、後続の変数に対する前方参照として扱う問題を修正した。変数束縛の 21 件とメモリ転送・所有権の 27 件が通過した。`2e235d55f`。[tests/compiler/shadowing.n.md](../../tests/compiler/shadowing.n.md) の 10 例で出力順、循環、可変変数への依存を照合した。分岐内の参照はその文の直前に初期化する。 |
| B07 | 検証済み | 選択した定義、型引数、引数型、結果型、effect を一組で HIR に渡す。 | 2026-12-28 21:27:15 JST　[内側の戻り値と外側の引数](../../tests/compiler/overload_result_intersection.n.md)を候補の組ごとに照合した。単一の共通型を選ぶ 3 件を受理し、2 通りが成立する 1 件を拒否した。Rust 版のオーバーロード検査は 192 件が通過した。内側の関数に別名を付けた場合も[同じスコープの候補](../../nepl-core/tests/overload/function_boundaries/aliases.rs)を選ぶ。外側の関数を呼び出して 0 を返していた例は、意図した関数を選択して 42 を返した。未解決の参照位置と別名の循環を含む追加 5 件が通過した。[関数の別名と起動関数](../../nepl-core/tests/import_clause.rs)で、選択的 import による改名、型制約の異なる候補、同じ署名を持つ別モジュールの定義を区別した。変更前に失敗した 3 件と関連検査を含む 215 件が通過した。[関数値の選択](../../nepl-core/tests/overload/function_values.rs)では、宣言順を入れ替えても同じ候補を選ぶ。入れ子の呼び出しと[パイプ](../../tests/compiler/function_value_arguments.n.md)を含む 12 例で Wasm 版と LLVM 版の値が一致した。[代入と関数値の呼び出し](../../nepl-core/tests/let_bindings.rs)では、同名の関数が存在しても変数の型を使う。[メモリ操作の判定](operation_effects.md)では定義の検査結果を単相化後も保持し、外部関数は接続先のシンボルから effect を求める。[trait 制約と型引数](../../nepl-core/tests/overload/trait_arguments.rs)では、直接の呼び出し、入れ子、パイプの HIR で定義、型引数、引数型、結果型、effect を照合した。関数値でも制約を調べ、宣言順を入れ替えて検査した。 [LLVM の同名関数](../../nepl-core/src/codegen_llvm/raw_tests.rs)は、引数と戻り値の表現が共通する `bool` と `i32` でも選択済みの関数を呼ぶ。 [引数の個数が異なる前置式](../../tests/compiler/overload_arity.n.md)は、短い候補の末尾までに引数の型で区別できる場合に受理する。 [文字リテラルの型注釈](../../nepl-core/tests/overload/pipe_chain.rs)がある場合は指定の型で候補を選択する。 [内側の呼び出しの期待型](type_ascription_expected_check_plan.md)を先行引数とパイプから推論し、宣言順を反転して照合した。 [コールバックの候補](../../tests/compiler/overload_trait_arguments.n.md)は外側の関数の制約を考慮する。型引数を指定した場合も、先行引数が `Copy` を満たすときに限って値渡しの候補を残す。 [無名関数の期待型](../../tests/compiler/lambda_results.n.md)から引数型、結果型、effect を推論する。パイプの後続位置でも本体が呼ぶオーバーロードの候補を結果型で絞り込む。 [列挙型の構築](../../tests/compiler/driver_declaration_diagnostics.n.md)では、短い名前、修飾名、関数の別名で同じバリアントを選択し、同名の型との宣言順で結果が変化しない。 結果型の注釈が入れ子になると、内側の式が完了した時点で外側の期待型を復元する。`%i32 cast add first %i64 cast second` の外側の候補は 5 件から 1 件に絞られる。 [総称関数の直接呼び出しと関数値](../../tests/compiler/function_value_arguments.n.md)で同じ特殊化を共有する。単相化を再度実行しても型引数を重複して適用しない。 手元の[関数を返すオーバーロードの検査](../../nepl-core/tests/overload/function_values.rs)では、戻り値を直ちに呼び出す場合と、外側の関数が関数値を受け取る場合を区別する。 |
| B08 | 検証済み | CLI と Web で原因、該当範囲、訂正方法を一致させる。 | [CLI](../../nepl-cli/tests/cli_output.rs) と [Web API](../../nodesrc/test_structured_diagnostics.cts) で共通の入力から、引数と結果の型、候補の定義、移動元、生存中の借用位置、訂正方法を照合した。[LSP](../../nepl-lsp/src/document_tests.rs) は UTF-16 の位置を用いる。Chrome では複数行、絵文字、全角文字、LF・CRLF を含む 24 例で解析結果とエディタに渡す診断が一致した。[型引数と trait 制約](compiler_diagnostics_redesign_plan.md#型引数と-trait-制約)と[分岐ごとの結果型](../../tests/compiler/overload_match_results.n.md)も区別する。依存先での字句エラーは元の診断を保持する。 |
| B09 | 検証済み | 戻り値から決まらない型だけを指定する方法を定める。 | [型指定](../../nepl-core/tests/type_labels/type_arguments.rs)には `%Result Vec . StdErrorKind` のような部分注釈を使い、`.` を現在の式内で推論する。対象の型が結果に現れないサイズとアラインメントには `size_of %i64`、`align_of %i64` を使う。未定義の名前と推論が完了しない型変数を別々に診断する。通常の関数の引数にも結果にも現れない型パラメータには引き続き明示指定を要する。 |
| B10 | 検証済み | 型引数で配置が変わる構造体でも、`.` と `field::get` が同じ値を読み出す。 | 2026-12-28 16:27:49 JST　[フィールドへの共有借用](../../tests/compiler/dotted_field_borrow.n.md)で所有者を移動せず、入れ子の要素まで借用元を記録する。[診断位置の検査](../../nepl-core/tests/move_check/diagnostic_sites.rs)では同じ借用を二重に表示せず、分岐で異なる借用元をそれぞれ示す。実行時の添字による借用は添字の位置だけを指す。[型検査と単相化の分担](field_access.md#型引数によって変わる配置)を統一した。[共通テスト](../../tests/compiler/dotted_fields.n.md)では入れ子のフィールドと所有者の移動を Wasm と LLVM で照合し、存在しないフィールドと領域の内部表現への直接アクセスを拒否した。 |
| B11 | 検証済み | `@merge` で結合したファイル間の名前と型引数の個数を、読み込み順によらず解決する。 | [結合範囲の規則](name_resolution.md#merge-によるファイルの結合)に従い、親と兄弟の宣言を孫から参照する例と、外部から非公開名を参照する例を検査した。[ローダー](../../nepl-core/src/loader.rs)は結合した型の引数の個数が変わると、解析結果と依存先の公開宣言の情報を再計算する。 [公開名の検査](../../nepl-core/tests/resolve/export_overloads.rs)では改名、選択的なインポート、複数の再公開経路を通して同一の定義を一度だけ参照する。 [型名の解決](../../tests/compiler/imported_type_names.n.md)ではモジュールの別名と選択 import 先の型名を公開元の宣言に結び付ける。型引数の個数、再公開、ローカル型の優先、複数の宣言の衝突、非公開名の診断を検査した。 [列挙型のパターンと戻り型](../../tests/compiler/imported_type_names.n.md)は、宣言元のファイルで別名を解決する。同名のバリアントがある場合は修飾名と照合対象の型を併用する。 |
| B12 | 検証済み | ブロックの結果型を型注釈と照合し、if の両分岐の不一致を検出する。 | 2026-12-28 13:40:20 JST　[文字リテラルを含む分岐](../../nepl-core/tests/char.rs)に外側の期待型を伝える。字下げした式と 1 行の式で、型を明示した値を再解釈せず、両分岐の型を検査する。文字、型注釈、前置式、オーバーロードなどの Rust の検査 263 件が通過した。[ブロックと分岐の検査](type_ascription_expected_check_plan.md#block-の末尾と-if-の分岐)で期待型を末尾に伝え、両分岐の型を統一する。[診断位置の検査](../../nepl-core/tests/overload/match_results.rs)では、末尾の `;` による値の破棄と注釈違反を区別した。 |
| B13 | 検証済み | 構造体と列挙型のコンストラクタを関数値として渡し、具体型ごとに直接構築と同じ権限を検査する。 | [関数値の 11 例](../../tests/compiler/constructor_function_values.n.md)で定義の別名、引数のないバリアント、複数の具体型、高階関数を検査した。[型引数が確定した後の検査](../../nepl-core/src/typecheck/constructor_access.rs)で `RegionToken` を使う不正な構築を拒否し、対応する `i32` の例を受理する。Wasm と LLVM で値と診断が一致した。 |
| B14 | 検証済み | 独立したモジュールにある同名の型を区別し、同じモジュールの重複宣言を拒否する。 | [型の宣言と import の照合](../../nepl-core/tests/import_clause.rs)では、公開名の衝突を別名と修飾名で解消し、`@merge` した同一モジュールの重複宣言を拒否した。異なる型を渡した診断には定義元を併記する。出力処理の共通化前に、[五つの生成器](../../tests/compiler/backend_targets.n.md)がそれぞれ非公開型 `Output` を定義する場合も、一つの検証済み関数を共有できた。 |
| B15 | 未着手 | 値引数も結果型も型パラメータを含まない利用者定義の関数で、必要な型情報を前置記法で指定できるようにする。 | [型引数の検査](../../nepl-core/tests/type_labels/type_arguments.rs)と [サイズの取得](../../tests/compiler/sizeof.n.md)を基に、通常の関数でも型が一意に決まる例と情報不足を診断する例を区別する。個々の関数名に構文規則を設けない。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| B16 | 一部対応 | メモ化のキーと値について、構成要素と使用する操作が満たすべき条件を検査する。 | [Rust 版](../../nepl-core/src/typecheck/memo_call.rs)と[セルフホスト版](../../stdlib/neplg2/core/ty/ty/memo_trait.nepl)で、入れ子の集成型、借用、比較や複製に外部の状態を使う実装の受理と拒否を照合する。 |

#### 修正

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| B17 | 一部対応 | 引数の個数が異なるオーバーロードの後に別のオーバーロードをパイプで接続し、前置式と同じ候補を選択する。 | 2026-12-29 21:54:14 JST　[前置式とパイプの照合](../../nodesrc/test_selfhost_ascription.cts)で Rust 版とセルフホスト版の受理の可否と診断範囲を 970 入力で照合した。受理時の関数の定義 ID は両版で比較していない。引数が 1 個と 2 個の `make` から `show` を呼ぶ例を、前置式、パイプ、宣言順の正逆で比較した。[総称関数を挟む呼び出し](../../nepl-core/tests/overload/pipe_chain.rs)では、外側の各候補の仮引数型を内側へ伝え、後続の実引数が与えた型の制約も保つ。追加調査の 158 入力では 40 件の不一致を解消し、136 件を受理、22 件で同じ箇所を診断した。 総称関数を介してパイプを重ねると、後続の引数の制約が左辺に届かない例が残る。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| B18 | 一部対応 | 整数リテラルと関数の戻り値に同じ型制約を適用し、表現範囲と文脈から候補を選択する。 | 2026-12-30 00:39:22 JST　統合候補の浮動小数点リテラルについて、Rust 版の実行値 260 件と診断 28 件が期待値と一致した。セルフホスト版では、条件分岐とパイプで型の確定が早過ぎる例を確認した。 [引数と戻り値の制約](type_ascription_expected_check_plan.md)では、文字リテラルと `parse` を同じ型変数で結ぶ呼び出しを、引数順と宣言順を替えて検査した。総称関数と匿名の型注釈を含むセルフホスト版の 1,438 入力、Rust 版のオーバーロード 215 件、型注釈 25 件、総称関数 30 件が通過した。型が矛盾する入力で診断位置の照合が残る。[整数リテラルの型](overload_migration.md)は、表現範囲、引数と戻り値の型から選択する。引数順を替えても、同じ型を取る 1 と 2147483648 の組に i64 を選択した。[`Saturating i32` の例](../../tests/stdlib/core_math_saturating_value.n.md)は内側の演算にも型注釈が及ぶ。 |
| B19 | 一部対応 | コンパイル時関数で構文木と定義列を生成し、手書きの定義と同じ規則で検査する。 | 2026-12-29 19:48:16 JST　[関数定義の登録](../../nepl-core/src/typecheck/function_boundaries/plan.rs)で対象を一度だけ選択し、関数型の範囲、署名、本体の検査で共有した。重複した定義と条件付きの定義を含む検査が通過した。[マクロと定義の生成](https://github.com/neknaj/NEPLg2/wiki/compile_time_evaluation_neplg2_1)に従い、`derive` が元の定義と追加の定義を一度ずつ登録することを検査する。名前の衝突、循環依存、生成に失敗した場合の診断位置と資源の解放を含む。 |
| B20 | 未着手 | `derive Cascade` により、各引数に `Result` を受け取る同名のオーバーロードを導出する。 | 2026-12-29 16:22:30 JST　[Result とカスケード](https://github.com/neknaj/NEPLg2/wiki/result_cascade_neplg2_1)の利用者名の例と入れ子の加算で、選択した定義、引数の評価順、最初の失敗、所有値の破棄を照合する。失敗型の不一致と `map_err` による変換、ゼロ除算と商のオーバーフローを区別する。 |

### C　標準ライブラリと利用例

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| C01 | 検証済み | 整数の比較だけで alloc/string を読み込む依存を解消する。 | [等値比較の依存先](stdlib_string_operations.md)は自身を含めて 100 件から 45 件、さらに 13 件に減少した。`alloc` に属するモジュールは 42 件から 0 件になった。[整数・文字列](../../nodesrc/test_core_str.cts)と [StdErrorKind・浮動小数点数](../../nodesrc/test_std_error_eq.cts)の実行検査でホスト関数を使用せず、UTF-8 の文字境界、49,999 バイトの入力、`NaN` と 11 種類のエラーの全組み合わせを検査する。 |
| C02 | 検証済み | 配置の計算とヒープ確保を分離し、core の循環を解く。 | [単独 import の検査](../../nepl-core/tests/neplg2.rs)で、配置計算と値の操作を含む 6 モジュールが `core/mem/allocator` と `core/mem/raw` を読み込まないことを確認した。`core/field`、`core/option` からの逆向きの依存を除き、10 モジュールの循環を解消した。 |
| C03 | 検証済み | Vec の内部から公開モジュールを読み戻す循環を解く。 | ソート実装から `vec` への直接の参照を 8 件から 0 件に減らし、12 モジュールの循環を解消した。[依存経路](../../nodesrc/test_stdlib_layers.cts)と[各実装の単独読み込み](../../nodesrc/test_vec_sort_imports.cts)を検査した。利用側は [`vec` のみを読み込む例](../../tests/stdlib/sort_simple.n.md)と[並べ替え後の値と再利用](../../tests/stdlib/sort.n.md)を実行した。 |
| C04 | 一部対応 | フォントの描画結果をホストの有無にかかわらず同じピクセル列にする。 | 2026-12-30 05:37:03 JST　[字形の描画](../../stdlib/alloc/gui/font/paint.nepl)と[被覆マスクの合成](../../stdlib/alloc/gui/render2d/sample_mask.nepl)を NEPL で行う。横書き、縦書き、半透明色を含む[画素の試験](../../nodesrc/test_gui_bitmap_text.cts)で、独立に求めた合成結果と照合した。異なる書体と実機表示での比較が残る。 |
| C05 | 検証済み | 診断文の生成を alloc で完結させ、出力先を std が選ぶ。 | [診断文の整形](../../stdlib/alloc/diag/diag.nepl)の依存先は `core` と `alloc` だけになった。標準出力への書き込みは [`std/diag`](../../stdlib/std/diag.nepl) が担当する。[同じ診断 2 件](../../nodesrc/test_diag_output.cts)で、ホスト関数なしで生成した文字列と標準出力の UTF-8 表現を照合した。 |
| C06 | 一部対応 | 値引数で型が決まる呼び出しから重複する指定と型名付きの迂回用 API を除く。 | 2026-12-28 20:36:44 JST　[空の配列](../../stdlib/alloc/collections/vec/storage/view.nepl)を `empty` で生成する。型注釈と引数から `Vec` と `ByteBuf` を選択する例、同じ具体度の候補が複数残る場合に曖昧性を伝える例を含む[文書検査](../../tests/stdlib/vec_empty_overloads.n.md) 8 件が通過した。[整列済みの列の探索と重複除去](../../stdlib/kp/kpsearch.nepl)で型名を含む 7 操作を汎用化した。`contains_sorted` は整列済みの列を二分探索し、`contains` は任意の列を先頭から探索する。[文字列と整数の検査](../../tests/stdlib/kpsearch.n.md)を含む 8 件が Wasm で通過した。サンプルで使う `Stack` の操作でも、実引数の型から要素型を選択する。[128 ビット整数の同じ幅の符号変換](../../tests/stdlib/cast_shared_paths.n.md)を `cast`、[診断文の整形](../../stdlib/alloc/diag/diag.nepl)を `format` に統一した。型の重複指定を標準ライブラリ 41 箇所とサンプル 40 箇所から除去した。[ASCII の判定](../../tests/stdlib/ascii.n.md)では `char` と `i32` の両方に同じ述語を適用し、256 通りの入力を照合した。[逆ポーランド記法の電卓](../../examples/rpn.nepl)、[旧形式の電卓](../../examples/rpn_legacy.nepl)、[命令列の実行](../../examples/bf.nepl)とライブラリの 144 例が通過した。[型注釈の移行](../../nepl-core/tests/generics.rs)では、Rust 版の検査入力 22 ファイルの 1,209 箇所と JavaScript 版 6 箇所を `%T e` にそろえた。関数名の直後の型引数と式全体の型注釈を区別する。[文字変換](../../tests/stdlib/char_cast.n.md)を型で選択し、バイト参照の重複を整理した。UTF-8、文字変換、部分文字列などの文書テスト 48 件が通過した。[移行範囲](overload_migration.md)のうちコレクションの実装 308 箇所と使用例 35 箇所で型引数を省略した。[8 型の解析と復元](../../nodesrc/test_core_parse.cts)は期待型から `parse` と `deserialize` を選択し、ホスト関数を使わず 79 例を実行した。[部分追記](../../nodesrc/test_byte_builder_slice.cts)は `str` と `&ByteBuf` を引数型で区別する。借用した入力について境界値と確保失敗を含む 231 例を検査した。入出力、JSON、領域管理と呼び出し側の移行を継続している。[メモリ操作の検査](../../tests/stdlib/memory_safety.n.md)では、型指定を整理した後も意図した所有権の診断を確認する。[コレクションの用例](../../stdlib/alloc/collections/binary_heap.nepl)では、失敗した場合に処理を継続できる箇所で `match` や `and_then` を使う。 |
| C07 | 検証済み | JSON と HTML で日本語、結合文字、補助平面の文字を保持する。 | [JSON と HTML の出力](../../nodesrc/test_text_escape.cts)で日本語、結合文字、補助平面の文字を照合した。両形式が使う [append_escaped](../../stdlib/alloc/string/escape.nepl) は、置換する ASCII 文字の前後で入力を分割する。 |
| C08 | 検証済み | JSON の全出力経路で U+0000〜U+001F をエスケープする。 | [JSON の引用処理](../../stdlib/alloc/encoding/json/escape.nepl)を通常の出力、nm、セルフホスト版の診断、テスト報告で共有する。[復号検査](../../nodesrc/test_text_escape.cts)で 32 種類の制御文字、引用符、逆斜線を照合した。 |
| C09 | 検証済み | JsonValue::Bool の値を bool に限定する。 | [`JsonValue::Bool`](../../stdlib/alloc/encoding/json/types.nepl) は `bool` を直接保持する。[型と直列化の検査](../../tests/stdlib/json_typed_values.n.md)で `Bool 2` を拒否した。真偽両方のコピーと読み出し、`Vec` の隣接要素に数値と真偽値を格納して取り出した結果が Wasm と LLVM で一致した。 |
| C10 | 検証済み | JSON 配列とオブジェクトの連続追加で既存の本文を毎回コピーする処理を除く。 | [構築と確定](stdlib_string_operations.md#json-の配列とオブジェクトを組み立てる)を分け、バッファが足りないときに容量を倍増する。[連続追加の比較](performance_comparison.md#json-の連続追加で要求した容量)では、512 要素の配列の出力は 1,025 バイトで一致し、終了時の線形メモリは 896 KiB から 576 KiB になった。128 要素では 64 KiB 増えた。 |
| C11 | 検証済み | JSON の確保失敗を呼び出し側へ返し、構築中の領域を回収する。 | [確保位置ごとの検査](../../nodesrc/test_json_builder.cts)で配列、オブジェクト、整数、文字列の失敗時に `OutOfMemory` が返り、確保済みの各領域を一度だけ解放することを確認した。コンパイラが集成型用に要求する領域は対象外とした。 |
| C12 | 検証済み | 検査した文字列と読み出す文字列を一致させる。 | [stdlib/alloc/string/byte_index.nepl](../../stdlib/alloc/string/byte_index.nepl) で文字列と添字を一緒に保持する。[tests/stdlib/string_byte_index.n.md](../../tests/stdlib/string_byte_index.n.md) で再代入後の読み出しと、別の文字列を渡す呼び出しの拒否を確認した。 |
| C13 | 検証済み | `StreamWriter` の未処理の出力を検出し、書き込みの失敗時には再試行か明示的な破棄を選択できる。 | [出力先の所有権](../../stdlib/std/streamio/writer/state.nepl)を未処理の出力とともに移す。[書き込みの再試行](../../nodesrc/test_stream_writer_retry.cts)では、UTF-8 の文字の途中でも未出力分から再開した。[文書テスト](../../tests/stdlib/streamio_writer.n.md)は書き込み失敗後の再試行と破棄、未処理の値を失う場合の診断を区別する。 |
| C14 | 一部対応 | 同順位の要素を含む Vec を整列し、各要素の個数と安定ソートにおける相対順序を保持する。 | 2026-12-29 21:54:14 JST　[0ffca4a9e の CI](https://github.com/neknaj/NEPLg2/actions/runs/52517944662)で整列の文書テストがコンパイルに失敗した。初期化範囲の検査を修正後に再検証する。以前の測定では、[11 種類の整列](../../nodesrc/test_vec_sort.cts)で 3 種類のキーからなる長さ 0〜6 の全 1,093 列を検査した。単調列と全要素が等しい列でもクイックソートの再帰が入力長に比例しないことを確認した。[順序の条件](../../tests/stdlib/traits_order.n.md)では NaN を含む比較と型ごとの実装を検査した。 |
| C15 | 検証済み | BTreeMap と BTreeSet で比較不能なキーを拒否し、既存の要素と所有権を保持する。 | [順序と容量の検査](../../tests/stdlib/btree_order.n.md)で NaN と独自の順序を持つキー、満杯時の同順位の挿入、容量の倍増と探索区間の境界を照合した。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| C16 | 検証済み | 入出力の種類と型に応じて read、write、writeln、flush、close を選択する。 | [独自の入出力型](../../tests/stdlib/io_trait_overloads.n.md)に対し、読み取り結果の型と書き込む値の型による選択、曖昧な場合の診断、出力先と本文が同じ型の場合の順序を Wasm と LLVM で確認した。[所有権の検査](../../nodesrc/test_io_ownership.cts)では出力の失敗と未読入力の終了時にバッファの解放を確認した。 |
| C17 | 検証済み | 範囲と符号を指定して整数・浮動小数点数を読み、不正な桁の位置と丸めの境界を保持する。 | [数値の範囲](../../stdlib/core/str/number.nepl)と `parse` の戻り型から `u8`、`i32`、`i64`、`u128`、`i128`、`f32`、`f64` を選択する。[整数解析](../../stdlib/core/str/integer/parse.nepl)の 515 例で値、失敗の原因と元の文字列のバイト位置を検査した。[浮動小数点数](../../nodesrc/test_stdlib_string_number.cts)はゼロ、非正規化数、正規化数、無限大の境界で丸めを照合した。 |
| C18 | 検証済み | 符号付き、符号なしの LEB128 を共通 API で出力し、符号と桁数の境界を検査する。 | [LEB128 の長さと追記](../../stdlib/alloc/io/leb128.nepl)は `i32` と `u32` でオーバーロードする。[符号と桁数の検査](../../nodesrc/test_leb128.cts)で、符号ビットが変わる境界と両端の値を含む 11 件が通過した。 |
| C19 | 検証済み | 固定長整数のリトルエンディアン表現をバイト列に追記し、指定位置から復元する。 | [リトルエンディアンの読み書き](../../stdlib/alloc/io/endian/little.nepl)を [IR のキャッシュ](../../stdlib/compiler/ir/binary.nepl)で使用する。[境界の検査](../../tests/stdlib/endian_little.n.md)では、読み出し位置の負数、末尾の不足、オフセット計算時のオーバーフローを扱う。 |
| C20 | 一部対応 | ファイルとディレクトリを保存先に共通の VFS 操作で扱う。 | 2026-12-28 14:48:24 JST　[保存先に共通のパスの規則](virtual_file_system.md)で、ディレクトリを表す末尾を含むファイルへの書き込みを拒否する。Chrome の実行検査 12 件でメモリ、IndexedDB、localStorage の既存の内容を保持することを確認した。OS とメモリ版の照合を進める。 |
| C21 | 検証済み | ホスト機能を使わずメモリ上でファイルを読み書きし、明示した上限内に保持する。 | 2026-12-28 14:11:59 JST　[メモリ FS](../../tests/stdlib/memory_fs.n.md)の実行例と拒否例 15 件、[確保失敗と再試行](../../nodesrc/test_memory_fs_allocations.cts)が通過した。件数、パス長、本文総量の上限を検査し、同長の置換では追加確保を省く。処理中の一時領域と動的なパス文字列は本文総量の対象外である。 |
| C22 | 一部対応 | OS のファイル操作を VFS 経由で提供する。 | 2026-12-28 14:48:24 JST　Linux 版の[入出力の検査](../../nodesrc/test_linux_io.cts)が WSL 上の Ubuntu で `-O0` と `-O2` の両方で通過した。[ホストのエラー番号](../../nodesrc/test_fs_error_origin.cts)とライブラリ内部の診断を区別した。[CLI の実ディレクトリ](../../nepl-cli/tests/wasi_directory.rs)で、読み取り専用時の上書き拒否と、書き込み可能時の作成、列挙、削除を確認した。CLI の 63 件と、ディレクトリ操作の文書テストと回帰検査 28 件が通過した。Windows の Node.js では列挙の未対応を検出し、[試験ホスト](../../nodesrc/test_wasi_directory_cookie.cts)で 64 ビットの再開位置を検査した。パスの末尾とエラー番号の由来を照合中である。 |
| C23 | 検証済み | IndexedDB と localStorage の保存先を VFS で切り替える。 | 2026-12-28 14:11:59 JST　Chrome で[保存先の切り替え](browser_vfs.md)と[コンパイルした NEPL の読み書き](../../web/test_browser_vfs_worker.cts)を照合した。親テストを含む 12 件が通過した。権限がない場合と更新の失敗を区別し、保存済みの本文を保持する。Web Worker への接続には JSPI を使用する。 |
| C24 | 一部対応 | メモリ上のファイルを終了時に保存し、次回の開始時に復元する。 | 2026-12-28 14:11:59 JST　[監視プロセス](../../nodesrc/test_live_checkpoint.mts)で保存先を指定した場合は正常終了時に限って検査記録を保存する。復元、破損時の再計算、2 世代の保持、公開失敗時の復旧を含む 4 件が通過した。[メモリ FS の保存形式](../../tests/stdlib/fs_snapshot.n.md)でパスに使う文字列の寿命と、生成物の保存は引き続き検討する。 |
| C25 | 未着手 | メモリ上のファイルを Windows のエクスプローラーで参照できるようにする。 | 2026-12-28 12:46:10 JST　[Windows との接続](virtual_file_system.md#vfs)を独立した機能とし、通常の利用ではドライバーを要求しない。 |
| C26 | 一部対応 | 対象と値の型から標準入出力と UART の読み書きを選択する。 | 2026-12-28 15:21:33 JST　[行単位の入力と部分入力](../../nodesrc/test_stdio_read_line.cts)の 3 件で UTF-8、改行の分割、確保上限と入出力失敗を検査した。標準出力と疑似 UART の同一の[出力例](../../tests/stdlib/io_target_output.n.md)は 5 件が通過した。UART の実機検査が残る。 |
| C27 | 一部対応 | 部分転送の進捗と所有者を保持し、重複や欠落なく再開する。 | 2026-12-28 13:24:10 JST　[部分転送の検査](../../tests/stdlib/io_partial.n.md)は 7 件が通過した。同じ関数で標準入出力と疑似 UART を扱い、UTF-8 の 1 バイトずつの中断、再開、空のメッセージと終端、過大な報告、所有者の二重回収を検査した。非同期機器での再開が残る。 |
| C28 | 検証済み | HTTP の本文と WebSocket のメッセージを共通の読み書きで扱う。 | 2026-12-28 15:01:00 JST　[HTTP の本文と WebSocket のメッセージ](message_io.md)を `read` と `write` で扱う。[共通の検査](../../tests/stdlib/io_message.n.md) 7 件と [WebSocket の文書テスト](../../stdlib/alloc/io/websocket.nepl) 24 件が通過した。空のテキスト、空のバイナリ、接続終了を区別し、部分受信中の切断、本文長の不一致、受信側への誤った書き込みを検出した。検査範囲はメモリ上の本文とメッセージである。 |
| C29 | 一部対応 | 静的に保持したタスクを通知と期限に応じて再開し、取消後の領域を安全に回収する。 | 2026-12-28 13:24:10 JST　[通知の統合と世代の検査](../../tests/stdlib/core_task_notify.n.md)を加え、状態遷移と合わせて 14 件が通過した。[入力と期限を待つ例](../../examples/embedded/task_wait.nepl)では完了と取消を区別する。実機の割り込みと休止処理の接続が残る。 |
| C30 | 一部対応 | 利用側が指定した保存先に対し、必要な操作だけを要求する。 | 2026-12-28 16:05:35 JST　[固定長レコード](../../tests/stdlib/storage_capability.n.md)で `ByteBuf` と `Vec u8` を同じ処理から更新した。範囲外で 1 バイトも変更しないこと、失敗後の所有者の回収と再試行、借用した保存先への書き込みと二重使用の拒否を確認した。[格納値と書き込み位置の区別](../../tests/compiler/owner_offset_value.n.md)と診断を含む Wasm 版の 46 件が通過した。保存先の同期と不可分な公開が残る。 |
| C31 | 検証済み | 単一コアで所有権を移して通信し、未着、満杯、終端を区別する。 | 2026-12-28 21:27:15 JST　[固定容量の通信路](../../stdlib/core/task/channel.nepl)はメッセージを複製しない。満杯時は送信側が値を回収できる。終了後の未読、再送、線型値の放置と二重使用を含む[文書テスト](../../tests/stdlib/core_task_channel.n.md)計 12 件が通過した。 |
| C32 | 検証済み | 独立した計算を空でない連続区間に分け、同じ区間を単一コアでも処理できるようにする。 | 2026-12-28 21:27:15 JST　[区間の分割](../../stdlib/core/task/partition.nepl)と[順次実行](../../tests/stdlib/core_task_partition.n.md)で、入力件数と並列度の 204 通りの組、空入力、上限付近の境界、失敗時の初期値の回収を含む 9 件が通過した。[平方和](../../examples/embedded/task_partition.nepl)は処理を 3 区間に分ける。 |
| C33 | 一部対応 | 別プロセスで動く NEPL プログラム間のメッセージ転送と終了待ちを提供する。 | 2026-12-28 21:56:32 JST　[端点の型検査](../../tests/stdlib/task_port.n.md) 7 件が通過した。[標準ライブラリの端点](../../stdlib/std/task/port.nepl)を通じ、独立した 2 プロセスで [NEPL の例](../../examples/task/message.nepl)を実行した。別々の PID と受信値を確認した。起動と終了待ちは [Node.js の実装](../../nodesrc/task/group.mts)が担当する。 |
| C34 | 一部対応 | 独立した仕事を複数スレッドに配置し、利用できない場合は明示した条件で逐次実行する。 | 2026-12-28 21:35:36 JST　[スレッドとプロセスの実行検査](../../nodesrc/test_task_group.mts) 7 件が通過した。異なる 2 スレッド、準備完了前の失敗、逐次実行を許可した場合と必須条件を満たさない場合を区別した。 |
| C35 | 未着手 | CPU コアを指定する実行要求と、実行先を任せる要求を区別する。 | 2026-12-28 21:27:15 JST　[配置の要件](task_execution.md)を定めた。コアを指定できる対象で実行位置と通知の到達先を確認し、指定できない対象では開始前に拒否する。 |
| C36 | 一部対応 | `i32` と `i64` の検査付き加減乗算と飽和加減乗算をオーバーロードで提供する。 | 2026-12-28 23:55:35 JST　[飽和演算の型](../../stdlib/core/math/saturating/value.nepl)と通常の整数を同じ演算名で扱う。型の混在を拒否する 2 件を含む [8 件の検査](../../tests/stdlib/core_math_saturating_value.n.md)が通過した。直接生成 Wasm の単独の演算は [任意精度整数との照合](../../nodesrc/test_core_integer_overflow.cts)と 13 件の文書テストに通過した。LLVM 経由の照合と既存実装の移行が残る。 |
| C37 | 一部対応 | 計算と入出力を連結し、最初の失敗で後続の処理を停止する。 | 2026-12-29 00:07:51 JST　[Result](../../stdlib/core/result.nepl) と [Option](../../stdlib/core/option.nepl) の同じ `and_then` に純粋関数と入出力関数を渡せる。[失敗の伝播と出力](../../nodesrc/test_core_and_then.cts)の 5 件と [無名関数の effect 推論](../../nepl-core/tests/overload/lambda_results.rs)の 7 件が通過した。両モジュールの文書テストで報告用文字列の初期化に関する診断が残った。 |

#### 修正

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| C38 | 検証済み | 順序付き辞書と集合の名称、公開仕様、探索・挿入・削除の計算量を一致させる。 | 2026-12-30 01:29:56 JST　[BTreeMap](../../stdlib/alloc/collections/btreemap.nepl) と [BTreeSet](../../stdlib/alloc/collections/btreeset.nepl) の索引を最小次数 4 の B 木に移行した。探索と削除は O(log n)、挿入は償却 O(log n) である。整列済み配列を [SortedArrayMap](../../stdlib/alloc/collections/sorted_array_map.nepl) と [SortedArraySet](../../stdlib/alloc/collections/sorted_array_set.nepl) に分離した。単独の Wasm 検査 129 件と統合後の Wasm 検査 25 件、Node.js 検査 8 件が通過した。[節点の分割、再配分、併合、根の縮退と空き節点の再利用](../../tests/stdlib/btree_structure.n.md)を含む 4 例は Wasm と LLVM で出力と終了値が一致した。 |
| C39 | 一部対応 | GUI と TUI の共通 API から端末固有の操作を分離し、必要な capability に応じて実行環境を選択できるようにする。 | [GUI](../../stdlib/features/gui.nepl) は端末の実装を、[TUI](../../stdlib/features/tui.nepl) は WASIX の実装を直接公開している。[共通設計](gui_cross_platform_design.md)に従い、既存の利用例と端末制御列の出力を照合する。 |
| C40 | 一部対応 | 拡張 Markdown の文書構造を一度走査し、JSON と HTML の生成で見出し、本文、コードの境界を共有する。 | [文書解析](../../stdlib/nm/parser/document.nepl)と [HTML 生成](../../stdlib/nm/html_gen.nepl)で、空の節、連続する見出し、コード中の見出し記号を照合する。出力形式に固有のエスケープは各生成処理で行う。 |
| C41 | 一部対応 | 部分文字列の取得と文字の復号に失敗した場合に、原因とバイト位置を型で返す。 | [バイト範囲](../../stdlib/alloc/string/slice/byte.nepl)と[文字の取得](../../stdlib/alloc/string/slice/char.nepl)が返す文字列を、範囲外、文字境界の不一致、不正な UTF-8、末尾の欠落を区別できるエラー型に移行する。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| C42 | 未着手 | 可変分割と数値編集を共通の状態遷移で扱い、入力手段や画面寸法を変更しても指定比と確定値を保持する。 | [操作と配置の検証](gui_cross_platform_design.md)に従い、キーボード、ポインター、タッチから同じ変更を行う。最小寸法を経た復元、取消、履歴を照合する。 |
| C43 | 一部対応 | 同一の操作列から得た状態と描画結果を Web、ネイティブ、端末、組み込みで比較する。 | 2026-12-30 05:37:03 JST　[共通の描画経路](gui_cross_platform_design.md#共通の描画経路)をカウンター、マンデルブロ集合、星空観察会、ブロック崩しに適用した。[カウンターの比較](../../nodesrc/test_gui_counter_frames.cts)では同じ Wasm、書体、入力 26 件から得た 11 画面の RGBA 計 1,374,560 バイトが Rust 版 CLI と Web の画面外バッファで一致した。OS の実ウィンドウ、端末、組み込み機器での比較が残る。 |
| C44 | 検証済み | Web プレビューの横書きと縦書きに標準ライブラリのベクターフォント描画器を用いる。 | 2026-12-30 05:37:03 JST　[星空観察会](../../examples/gui_vertical_text.nepl)は背景との合成まで NEPL で行う。縦長と横長の切替、1 × 1 画素への縮小、原寸への復帰を[画面の比較試験](../../nodesrc/test_gui_window_lifetime.cts)で確認した。 [縦書きと横書きの例](../../examples/gui_vertical_text.nepl)が初回の表示領域と寸法変更に応じて字形の大きさと配置を計算する。 [Web プレビュー](../../web/gui/font-preview.nepl)は標準ライブラリで同梱書体の輪郭を描画する。[Chrome](../../web/test_playground.cts) で横書きの合成色、縦書きの列順、複数行の配置を確認した。未登録の字形を含むフレームは表示を中止し、直前の全画素を保持する。[縦組みの置換表](../../nodesrc/test_gui_font_vertical_gsub.js) 45 件と[画素検査](../../nodesrc/test_gui_font_pixels.js) 134 件が通過した。小書き仮名や長音符の専用字形、正立を保つ漢字を含む 37 入力で、外部関数のない Wasm と Web・ネイティブの模擬環境の出力は計 1,393,152 バイトが一致した。[縦書きの例](../../examples/gui_vertical_text.nepl)と[対応範囲](gui_font_rendering_implementation_plan.md)を掲載した。 |

#### 修正

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| C45 | 一部対応 | 数値をストリームから読むときに、整数の表現範囲と浮動小数点数の丸めを検査し、失敗時の読取位置を保持する。 | 2026-12-30 01:05:35 JST　[整数入力](../../stdlib/std/streamio/scanner/number/int.nepl)で十進数の累積値が桁あふれする。修正候補で 32 ビットと 64 ビットの符号付き・符号なし整数の両端、範囲超過、広い型による再読取を確認した。指数部と丸めの検査が残る。 |
| C46 | 一部対応 | 標準ライブラリの公開名、計算量、失敗時の挙動と実装を照合し、相違のある操作を正常例と反例で検証する。 | 2026-12-30 01:05:35 JST　標準ライブラリ 1,346 ファイルを 9 分野に分けて調査した。再確保の失敗時に元の領域を保持する操作で、要求が 0 バイトの場合に元の領域を解放する事例を確認した。辞書と集合は C38、ストリームの数値は C45 で追跡する。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| C47 | 一部対応 | 左右の子を区別する汎用の二分木を標準ライブラリに用意し、挿入、走査、確保失敗時の所有権、解放を検証する。 | 2026-12-30 02:37:11 JST　汎用の BinaryTree は節点を [Vec](../../stdlib/alloc/collections/vec.nepl) に格納し、左右の子を添字で区別する。試作で 7 節点までの全 626 形状の前順・中順・後順走査と、確保失敗を含む 30 例を検査した。文書テストは 10 件中 8 件が通過した。処理系の修正候補で Drop 型の挿入失敗からの回収と再試行を実行できた。走査から得た添字による借用と合わせて統合後に再検査する。節点ごとに領域を確保するベンチマークの Binary Trees は D04 で扱う。 |

### D　Resource IR と所有権

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| D01 | 一部対応 | Vec の拡張に成功した経路だけで要素を移し、失敗時に元の所有者を回収する。 | 2026-12-29 21:54:14 JST　[0ffca4a9e の CI](https://github.com/neknaj/NEPLg2/actions/runs/52517944662)で、要素を追加できなかった場合を含む replace.nepl の文書テストが 2 件失敗した。 [再確保と所有者の回収](../../nepl-core/tests/resource_ir.rs)を成功・失敗の経路別に検査した。[初期化済みの範囲](resource_return_aliases.md)を追跡し、[選別時と解放時の破棄順序](../../tests/stdlib/vec_filter_drop.n.md)を空の入力、全件除外、一部選択、全件選択で照合した。 [追加できなかった要素の回収](../../stdlib/alloc/collections/vec/mutation/replace.nepl)では `into_owner` を `Copy` 要素に限定し、`Drop` を持つ要素は所有者と併せて回収する。 |
| D02 | 検証済み | タプルの一要素を移動してもほかの要素を利用できる。 | `d522df091`。[nepl-core/tests/resource_ir.rs](../../nepl-core/tests/resource_ir.rs) で別要素の利用を確認し、resource_ir_rejects_a_second_move_from_the_same_tuple_field で同一要素の再利用を拒否した。 |
| D03 | 検証済み | 分岐の合流点で、全経路に共通するアドレスだけを初期化の根拠に使う。 | [分岐と呼び出しの検査](resource_return_aliases.md)で、二つの引数からの選択、引数と新規領域からの選択、列挙型のペイロードを区別した。[解放の検査](../../nepl-core/src/resource/initialized_path_state_tests.rs)では、別名を介して到達する範囲を無効化する。 [MemPtr の比較](../../nepl-core/tests/resource_ir/alias_paths.rs)では、型 ID が異なっても全経路で同じ位置を指す場合に限り、移動済みの状態を引き継ぐ。 [整数の選択](../../nepl-core/tests/resource_ir/owner_discard.rs)では、実引数から選択を確定できる場合だけ戻り値と同じアドレスを記録し、選ばれなかった領域の解放漏れを検出する。 |
| D04 | 一部対応 | 呼び出し先が初期化する範囲を戻り値の分岐に対応させる。 | 2026-12-30 05:37:03 JST　[排他借用の試験](../../nepl-core/tests/resource_ir/owner_borrowed_prefix.rs)で、初期化済みの範囲を所有者と長さの組で追跡した。末尾の未初期化、長さの変更、領域の差し替えを拒否する。既存例を含む関連試験 34 件が通過した。 [Binary Trees](https://github.com/neknaj/NEPLg2/wiki/measurements_clbg_20261229) の親から子へ初期化範囲を伝える試作で、深さ 16 までの 7 入力の出力が Node.js と Wasmtime で期待値と一致した。深さ 16 の 357 バイトは C、Rust、JavaScript、Python の出力とも一致した。格納先の領域、位置、値の生成元を照合する版で配列拡張の 10 例が通過した。別の関数から子を上書きした場合も、以前の初期化情報を破棄するようにした。生成済みの子を呼び出し元で組み合わせると、両方の子が初期化済みでも親の取り出しを拒否するため、統合を保留した。 [既知の関数値を渡す呼び出し](../../nepl-core/src/compiler/specialize_known.rs)では、引数の評価順を保ったまま呼び出し先を決定する。[バイト列出力](../../tutorials/getting_started/24_project_byte_output.n.md)は Wasm と Linux 上の LLVM で一致した。[分岐、再代入、引数の転送](../../nepl-core/tests/resource_ir/callback_prefix.rs)を含む Resource IR の 713 件が通過した。呼び出し先で確保した領域を動的な関数に渡す例では未初期化の読み取りを見逃す。整数計算のループを伴うバイト列の構築では初期化済みの範囲を失う。Vec の内部を参照する例は初期化の診断位置を照合した。生メモリの操作を許可する境界には別の検査が必要である。 |
| D05 | 検証済み | 再帰する戻り値の別名を有限回で要約し、上限超過を診断する。 | 2026-12-28 20:26:11 JST　[相互再帰の呼び出し](../../nepl-core/tests/resource_ir/mem_ptr_initialization.rs)で添字が増加すると、所有権検査が異なる読み出し位置を列挙し続けた。[再帰する位置の判定](../../nepl-core/src/resource/summary_recursion.rs)を初期化検査と共有した。2 関数の所有権の要約を計 4 回で算出し、添字が変わる例を拒否した。引数の順序だけが変わる例は通過した。[再帰する戻り値](../../tests/compiler/effect_recursive_returns.n.md)で、整数の加算によって別名の経路が増え続ける問題を修正した。[六つの解析の停止条件](resource_return_aliases.md#再計算回数の上限)を統一し、未確定の要約が残る場合は `resource.summary_limit` で解析の種類と関数の位置を示す。[上限を 0 とした試験](../../nepl-core/src/resource/summary_limit_tests.rs)では、同じキャッシュを使用して再度コンパイルした Wasm が初回の生成物と一致した。 [仮引数から派生する別名](../../nepl-core/src/resource/effect_summary_seed_alias.rs)は、適用先の型に存在する経路へ絞る。[回帰検査](../../nepl-core/src/resource/effect_summary_seed_alias_tests.rs)では型が未確定の場合と生メモリの参照を保持する。 |
| D06 | 一部対応 | 非 Copy 要素の移動後の再利用、二重解放、借用中の解放を検出する。 | 2026-12-29 21:54:14 JST　一方の分岐で所有者を移動すると、移動先と分岐の合流後で同じ値の破棄処理が計 2 回実行された。[破棄処理の挿入](../../nepl-core/src/passes/drop_insertion.rs)で、経路ごとに生存する値と破棄の順序を照合する。 [resource_ir.rs](../../nepl-core/tests/resource_ir.rs) で実際の非 Copy 要素の移動、再初期化、解放を照合した。[move_check.n.md](../../tests/compiler/move_check.n.md) で分岐後の診断を区別し、[region_release.n.md](../../tests/compiler/region_release.n.md) で最後の読み出し後の解放だけを受理した。 [戻り値](../../tests/compiler/borrow_return_paths.n.md)、[再借用](../../tests/compiler/borrow_reborrow.n.md)、[親の参照](../../tests/compiler/borrow_parent.n.md)、[ループ](../../tests/compiler/borrow_loop.n.md)の 44 例で参照を利用できる範囲を照合した。 [フィールドに保存した参照](../../tests/compiler/field_escape.n.md)の 22 例は、再借用、関数の引数への書き込み、交換後の参照先を含む。 [組み込み関数の検査](../../nepl-core/tests/effects.rs)で解放時の要素型の不一致を拒否し、[初期化範囲の検査](../../nepl-core/tests/collection_slot_full_range.rs)でループによる解放の範囲を照合した。[再帰型](../../nepl-core/tests/repro_recursive.rs)では `Vec` 全体を構造体と列挙型に移動して取り出せる。[所有者を含む型](../../tests/compiler/owned_struct.n.md)の `Copy` 実装、二重格納、借用からの解放を拒否した。 [入出力での所有権移動](resource_return_aliases.md#文字列とバイト列を含む列挙型)では、列挙型に含まれる文字列の共有と `ByteBuf` の移動を区別した。未読の入力と出力失敗の計 4 経路で未解放のバッファは 0 件だった。 [移動位置の検査](../../nepl-core/tests/move_check/diagnostic_sites.rs)は、移動後に使用した式と、そこに到達する各分岐の移動元を示す。再初期化前の移動と到達しない分岐は除外する。 [暗黙の破棄](../../nepl-core/src/monomorphize/implicit_drops.rs)でも型に対応する `Drop` 実装を選択する。[破棄の検査](../../nepl-core/tests/drop.rs)では同名の通常関数、明示的な破棄、関数引数の移動を区別する。 |
| D07 | 検証済み | Rust 版が線型値の未処理、上書き、二重使用を検出し、関数や複合型を介した引き渡しを受理する。 | [線型型](linear_types.md)の[共通入力](../../tests/compiler/linear.n.md)のうち正常終了 21 例と拒否 32 例を両バックエンドに適用した。正常終了時の戻り値の比較を含む 127 件が通過した。[所有権の移動](../../nepl-core/tests/resource_ir/owner_discard.rs)では分岐やループで更新した列挙型の解放と解放漏れを区別し、パイプと関数値を介した転送を検査する。[呼び出し結果を返す分岐](resource_return_aliases.md#呼び出しの結果を別の関数から返す)では、関数内で確保した値の引き渡しと、追記に失敗して解放した経路を区別する。 |
| D08 | 検証済み | コレクションの要素を借用している間は、同じ領域に対する移動や更新を拒否する。 | [借用範囲の検査](../../nepl-core/src/resource/borrow_slot.rs)では、関数を経由する操作も借用元とバイト範囲で照合する。[回帰テスト](../../nepl-core/tests/resource_ir/collection_queries.rs)では、直接呼び出し、別の関数を経由した呼び出し、関数値のいずれでも借用中の移動を拒否し、隣接する要素の操作と最終参照後の移動を受理した。反復回数が 0 と確定する場合と上限が不明な場合も区別した。 |
| D09 | 検証済み | 整数の返却と領域の消費を区別し、入れ子の列挙型では各経路の解放義務を保存する。 | 2026-12-28 14:48:24 JST　[ワイルドカードの所有権](../../nepl-core/tests/resource_ir/owner_discard.rs)の検査で、受け取った領域の解放漏れを検出し、借用と処理済みの分岐を区別した。読み込んだ型情報から[所有者に Copy を付与する例](../../nepl-core/src/typecheck/public_surface.rs)も拒否した。[メモリ操作の定義](../../nepl-core/tests/resource_ir/memory_definitions.rs)を型と本体から判定し、同名の整数関数で処理系が停止する不具合を修正した。4 件が通過した。[整数の条件分岐](../../nepl-core/src/resource/owner_summary_tests.rs)で、添字を返す関数の引数に誤って解放義務を課す問題を修正した。[戻り値が入れ子の Result となる場合](resource_return_aliases.md#入れ子の列挙型に所有者を移動する)は、外側のどちらの分岐で解放を省いても検出する。セルフホスト版の[結果と診断列](../../stdlib/neplg2/core/infra/outcome.nepl)でも、`Vec` を含む `Ok` と `Err` の各経路で追加、置換、確保失敗時の[解放](../../nodesrc/test_selfhost_outcome.cts)を検査した。[二つの整数から選択する例と再帰呼び出し](../../tests/compiler/owner_integer_returns.n.md)は両方とも 2 を返す。[別々の確保領域](../../nepl-core/tests/resource_ir/variant_paths.rs)からの選択では、選択結果だけを解放しても元の領域の解放義務を失わない。[互いに独立した要素の移動](../../nepl-core/src/resource/owner_leaf_transfer/tests.rs)で、逐次処理との間で所有権の状態、別名集合、領域の由来を照合した。借用、間接参照、親子の重複、解放済みの要素を含む場合は逐次処理を用いる。[文字位置を表す整数の組](../../tests/compiler/owner_integer_returns.n.md)は、`Copy` 構造体を列挙型に格納しても呼び出し元の領域を消費しない。変数を介した場合と式を直接渡した場合を[要約の検査](../../nepl-core/src/resource/owner_summary_tests.rs)で照合した。[失敗した段階に応じて所有者を回収する例](../../tests/compiler/pending_owner_returns.n.md)では、関数の結果を直接返す経路でも外側の `match` で確定した移動を保持する。途中の失敗と最終段階の失敗を区別し、解放漏れと二重使用を拒否する。[エラー候補と添字の返却](resource_return_aliases.md#整数を複数のエラー候補に格納する場合)で整数の移動が解放義務として伝搬する問題を修正した。[セルフホスト版の代入の検査](../../stdlib/neplg2/core/codegen/memo_call_backend_scope_inventory_part.nepl)の誤診断は 2 件から 0 件になり、生成した Wasm の返り値は 0 だった。 |
| D10 | 検証済み | Vec の容量拡張と末尾の更新をまたいで、初期化済みの要素と移動した要素を区別する。 | [領域の移動と合流の検査](../../nepl-core/tests/resource_ir/collection_growth.rs)で、拡張に成功した経路で選択された領域だけに初期化済みの範囲を引き継ぐことを確認した。空の領域、移動後の要素、範囲外の読み取りを拒否する。長さに依存する添字は、経路ごとに等値性を確認してから合流する。 |
| D11 | 検証済み | 借用した構造体の文字列を再帰呼び出しに渡すとき、初期化判定を収束させる。 | [直接再帰と相互再帰](../../tests/compiler/raw_init_recursive_ranges.n.md)は Wasm と LLVM で `AあB` の長さ 5 を返した。[初期化範囲の更新](../../nepl-core/src/resource/cell_state_raw_range.rs)では、同じ呼び出しが保証する複数の読み取り条件を保持し、呼び出し前の重複する範囲だけを除去する。セルフホスト版の列挙型を検索する 3 例も通過した。 |
| D12 | 検証済み | ヒープの拡張に必要な長さとページ数を検査し、解放時に隣接領域と分割できなかった端数を再利用する。 | [上限を超える要求](../../tests/stdlib/allocator_bounds.n.md)を拒否し、[隣接する空き領域](../../tests/stdlib/allocator_coalesce.n.md)の両側を結合する。解放時の構造体生成を除去すると、[1,024 組の反復](performance_comparison.md#アロケータの再利用とヒープの増分)でヒープ終端の増分が 73,728 バイトから 40 バイトに減少した。 |
| D13 | 検証済み | 外部メモリに依存しない Wasm の数値計算で、集成型を反復更新しても一時領域を累積させない。 | 2026-12-28 21:56:33 JST　[binary-trees](../../benchmarks/binary-trees/main.nepl) の深さ 10 で、Wasm 線形メモリが 205,389,824 バイトから 327,680 バイトになった。[関数の一時領域](../../nepl-core/tests/wasm_runtime_frame.rs)を回収し、同じインスタンスで 3 回実行しても増加しないことを確認した。[一時領域の管理](../../nepl-core/src/codegen_wasm/aggregate_frame.rs)と[再配置の証明](../../verification/README.md#wasm-の反復間で保持する集成型)を追加した。[8,192 回の反復](performance_comparison.md#構造体を更新する-wasm-の一時領域)でヒープ終端の増分が 65,544 バイトから 0 バイトになった。[実行検査 7 件](../../nodesrc/test_wasm_aggregate_frames.cts)で値の交換と入れ子のループ、適用対象外の挙動を確認した。 |
| D14 | 一部対応 | 非 Copy 要素を変換、分配、整列する際、移動元、移動先、未処理の要素の所有者を追跡する。 | [リスト](../../stdlib/alloc/collections/list/basic.nepl)と[集合](../../stdlib/alloc/collections/hashset/api.nepl)の更新、Vec の[変換](../../stdlib/alloc/collections/vec/transform/map.nepl)と[整列](../../stdlib/alloc/collections/vec/sort/quick.nepl)、[辞書](../../stdlib/alloc/collections/hashmap/api.nepl)で、借用による判定、要素の交換、途中終了と確保失敗を検査する。返却する要素を除き、各要素を一度だけ破棄する。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| D15 | 一部対応 | キャッシュの領域が生成時に新たに確保され、参照と更新が外部から観測できない場合に限り、内部の書き込みを公開 effect から除く。 | [Resource IR の検査](../../nepl-core/src/resource/private_cache_mask.rs)に生成、参照、挿入、破棄の根拠を渡す。参照の流出や外部のカウンター更新を拒否し、本体や規則の変更時に根拠を再検査する。 |
| D16 | 一部対応 | 暗黙の破棄で実行する操作を関数の effect 検査に反映する。 | 2026-12-29 21:54:14 JST　[検査とコード生成](../../nepl-core/src/compiler.rs)の間で挿入される Drop から、pure 関数の実行中に標準出力に書き込めた。移動済みの値、外部への出力を伴う破棄、何も実行しない破棄を区別して検査する。 |

### E　コンパイルと実行

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| E01 | 一部対応 | 通常のプログラムの初回コンパイルを 500 ms 未満にする。 | 2026-12-30 02:10:02 JST　[Web 版の比較](https://github.com/neknaj/NEPLg2/wiki/measurements_20261230)では、旧版と新版の初回コンパイルの中央値は Hello World が 1,794 ms と 1,081 ms、Fibonacci が 1,878 ms と 810 ms、GUI Counter が 3,302 ms と 1,753 ms だった。[配布物 4 種類の検査](../../benchmarks/compiler/variants.mts)で同じ入力から生成した Wasm はすべて一致した。新版の GUI Counter は初回に静的検査 934 ms、型検査 500 ms、Wasm 生成 29 ms を要した。標準ライブラリの検査結果の再利用を拡大する。 |
| E02 | 一部対応 | 同一セッションの最小編集を 10 ms 未満にする。 | 2026-12-29 23:13:03 JST　[Web エディタの測定](../../benchmarks/compiler/editor.mts)では、gui_counter にコメントを追加した後の解析、実行準備、結果の複製の合計が汎用 API の 2,840 ms からエディタ用 API の 959 ms になった。各 3 回の中央値である。 [1 文字編集後の比較](performance_comparison.md)では、依存ファイルの照合が 0.731 → 0.068 ms と全 10 組で短縮した。編集全体は 83.729 → 78.722 ms で、短縮したのは 8 組であった。新版の測定範囲は 29.193〜160.671 ms である。[再利用の検査](../../nodesrc/test_resource_generation.mts)では、55 ファイルを個別に照合せずに、検査済みの 264 関数と Wasm の 51 関数を再利用した。再検査した関数本体は 1 件で、新規セッションの生成物と全バイトが一致した。 |
| E03 | 検証済み | 公開オーバーロードの追加時に .neplmeta の候補を再計算する。 | [公開宣言の復元](../../nepl-core/src/artifact.rs)では同じ公開名を持つ全候補を型付き宣言から復元する。[一括・選択インポートの検査](../../nepl-core/tests/neplmeta_overloads.rs)で候補の追加、戻り値の型変更、削除を行い、24 通りの呼び出しについて HIR の型と診断コードをキャッシュなしの場合と照合した。非公開関数の本体だけを変更した場合は公開宣言のハッシュを維持した。 |
| E04 | 検証済み | 本体、依存する要約、検査規則の変更で .neplproof を無効化する。 | 2026-12-29 21:54:14 JST　[検査規則](../../nepl-core/src/compiler.rs)の第 15 版では、[第 14 版の識別子を設定した証明](../../nepl-core/tests/neplproof.rs)からの復元を拒否する。受理件数、再検査の件数、生成した Wasm の一致を照合する。 [要約の再検証](../../nepl-core/tests/neplproof.rs)で、本体、呼び出し先の要約、検査規則、依存先の公開宣言、権限の変更を検出した。import 順だけを変えた場合に再検査した関数は 5 件から 0 件になった。[CLI](../../nepl-cli/tests/cli_output.rs)で旧形式の拒否、再生成、再利用を検査した。 |
| E05 | 検証済み | 型引数、ターゲット、機能が異なる .neplobj の誤用を防ぐ。 | [非総称関数の直接呼び出し](../../nepl-core/tests/neplmeta_overloads/neplobj.rs)について、型、定義位置、ターゲット、機能、プロファイル、標準ライブラリを照合する。依存先を変更した際は再配置先の断片がそろうまで再生成する。[Web 版](../../tests/compiler/tree/20_compiler_session_outputs_cache.js)で標準ライブラリの定義元を一時的に差し替え、復元とキャッシュ消去を含めて実行結果を確認した。総称関数の特殊化はソースから再生成する。 |
| E06 | 検証済み | Wasm の算術呼び出しを減らし、実行時間と生成サイズを比較する。 | [算術命令への置換](../../nepl-core/src/codegen_wasm/arithmetic.rs)を pure で二つの引数を順に読む関数の直接呼び出しに限定した。[加算 10 万回](performance_comparison.md#算術命令への置換による-wasm-の変化)は直接呼び出しが 3 箇所から 0 箇所、wasmi の fuel が 3,000,027 から 1,500,022、生成物が 209 B から 206 B になった。[初回実行](performance_comparison.md#算術命令への置換前後の実行時間)の中央値は 2.072 ms から 0.251 ms に短縮した。反復時は範囲が重なる。 |
| E07 | 検証済み | LLVM の演算が A04、A05 と同じ値またはトラップを返す。 | [数値演算の規則](./numeric_semantics.md)に従い、47 例を Wasm と Linux x86-64 向け LLVM で照合した。Clang 21.1.0 の `-O0` と `-O2` で各 12 例の戻り値と 35 例のトラップが一致した。[オーバーロード、丸め、参照渡しの 5 例](../../tests/compiler/llvm_overload.n.md)は Windows 上でも一致した。 [値を返さない分岐](../../nepl-core/tests/intrinsic.rs)では、`unreachable` で終わる関数、`if` と `match` で全経路が停止する場合、片方が値を返す場合を区別した。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| E08 | 検証済み | 複数の言語から同じ計算を共通 IR に変換し、実行結果とトラップを照合する。 | [2 言語の実行検査](../../nodesrc/test_selfhost_wasm_pipeline.cts)で、NEPL の前置式、パイプと逆ポーランド記法による `3x + 1` から同一の Wasm を得た。入力 0〜255 の結果と符号付き除算、剰余の境界を照合した。[参照実行器との比較](../../nodesrc/test_multilang_wasm.cts)も通過した。 [複数引数の 6 組](../../nodesrc/test_multilang_targets.cts)について 2 言語から生成した各形式のバイト列も照合した。 |
| E09 | 一部対応 | RP2350 の Arm Cortex-M33 で NEPL の関数を実行し、USB シリアルから与えた入力に対する戻り値を実機で照合する。 | [Pico 2 / Pico 2 W 向けの実行例](../../examples/embedded/rp2350/README.md)で ELF と UF2 の転送内容が一致した。UF2 内の `transform` を Cortex-M33 エミュレータで実行し、256 通りの戻り値を照合した。実機での起動と USB の応答は未確認である。 |
| E10 | 検証済み | CLI の `--check` で検査済みの入力だけを再利用する。 | [依存ファイルの照合](../../nepl-cli/src/check_cache.rs)を入力ごとに 1 回実行する。[結合テスト](../../nepl-cli/tests/check_cache.rs)では、同じバイト数の変更、ファイルの欠損、リンク先の変更、異なるオプション、壊れた一覧を区別した。[性能比較](performance_comparison.md)で RPN の再利用は 12 回中 0 回から 12 回になり、4 並列の照合では CLI 全体が 95.90 ms から 73.85 ms になった。 |
| E11 | 一部対応 | 標準ライブラリに解析済みのバイナリを同梱し、ソースからの初回解析と結果を照合する。 | 2026-12-30 02:37:11 JST　Web 版で GUI Counter の末尾を 1 文字変更したとき、[型検査の再利用](compiler_performance_cache_design.md#依存先の型検査と編集後の再利用)により、再検査する関数が [958 件](https://github.com/neknaj/NEPLg2/wiki/measurements_20261230)から 29 件に減った。依存先の 929 件と、生成済みの Wasm の 217 件中 216 件を再利用した。Hello World と Fibonacci の再検査は各 1 件である。[3 入力の生成物](../../benchmarks/compiler/variants.mts)は編集前後とも新規セッションの結果と全バイトが一致した。初回は GUI Counter の 217 関数中 35 件の初期化検査を再利用した。debug と release の[初期化検査の記録](../../scripts/stdlib_checks.rs)を別々に同梱した。Web 版の既定の debug で Hello World をコンパイルした際に、対象 51 関数のうち再利用できたのは変更前 0 件、変更後 27 件である。本文の編集後にも新規セッションで生成した Wasm と一致した。 [標準ライブラリ全体の検査](../../nepl-core/src/loader/bundled/build/measure.rs)で 1,346 モジュールの解析結果と復元結果が一致した。テスト用ビルドで初回解析 6.684 秒、復元 3.952 秒である。[Web 版の 6 組の比較](../../benchmarks/results/2026-12-29-edit.json)では、55 ファイルを解析した場合が 1,750.566 ms、54 モジュールを復元し入口だけを解析した場合が 1,481.979 ms であった。初期化検査は 27 関数分を再利用した。初回の型検査と、後続の宣言位置が変化する編集では依存先も再検査する。 |
| E12 | 一部対応 | メモリ上のビルドキャッシュを再利用し、編集ごとの永続ストレージへの書き込みを省く。 | 2026-12-28 22:32:42 JST　[1 文字編集後の Web 版](../../benchmarks/results/2026-12-28-cores.json)は 261 関数の型検査結果と 51 関数分の Wasm を再利用した。再利用した本体は計 3,471 バイトで、型検査を実施した関数は 1 件だった。[検査済み関数の保持](../../nepl-core/src/compiler/resource_generation/tests/body_replay/retained.rs)では、型引数と呼び出し先を変えて 5 回コンパイルし、依存する 3 関数の HIR が同じメモリ領域にあることを確認した。新規セッションと HIR、診断、Wasm が一致した。依存先の変更と検査失敗後の無効化も通過した。Web 版は[入口ファイルだけを編集した場合](../../nodesrc/test_loader_entry_edit.cts)に、依存先の構文木を一括で再利用した。連続 2 回の編集で再利用回数は修正前の 0 回から 2 回に増え、新規セッションと生成した Wasm の全バイト、診断内容、UTF-8 の位置が一致した。[入力の変更と無効化](../../nodesrc/test_bundled_stdlib.mts)では標準ライブラリの上書き、元の版への復帰、誤った型の検出を確認した。実行中のディスク書き込みとセッションを越える復元の検査が残る。セッションの復元時に HIR と Wasm・LLVM の生成コードをどこまで再利用できるか、参照先の再解決と併せて検査する。 |
| E13 | 一部対応 | 静的検査で証明した値域、初期化範囲、所有権を使い、冗長な境界検査と整数演算の分岐を除く。 | 2026-12-30 00:39:22 JST　Wasm の集成型の戻り値に呼び出し元の領域を使う試作で、分岐、引数間の独立性、トラップの順序を含む 6 件が通過した。CLBG 4 種目の小規模入力 28 件で、変更前後とも Node.js と Wasmtime の標準出力が参照値と一致した。 [5 種目の生成コードと実行結果](https://github.com/neknaj/NEPLg2/wiki/measurements_clbg_20261229)を照合した。C と Rust の計算ループまたは再帰呼び出しを確認した。N-body の天体対を処理するループで、直接呼び出しは両者が 0 か所、NEPL が 18 か所だった。 Fannkuch Redux の配列を使う実装で、要素の読み出し 1 回に一時領域の確保と解放が 3 組、書き換え 1 回に 7 組あることを生成した Wasm で確認した。2 要素の交換に伴う確保量は累計 928 バイトである。 [整数の値域](index_range.md)を同じ反復内の呼び出し先へ伝播した。[走査の例](../../nepl-core/tests/fixtures/index_range.nepl)で比較が 3 回から 1 回に減り、変更前後の Wasm は各 193 入力で期待値と一致した。[上限の変更と外部入力](../../nepl-core/tests/index_range.rs)には検査を維持した。[Vec の合計](static_optimization.md)には再検査が残る。 |
| E14 | 一部対応 | 末尾呼び出しを検出し、引数の評価順と関数復帰時の処理を保存して再帰のスタック消費を抑える。 | 2026-12-28 23:27:45 JST　[直接生成 Wasm の末尾自己呼び出し](../../nepl-core/src/codegen_wasm/tail_call.rs)をループへ変換した。[100 万回の合計、引数の交換、末尾以外の再帰](../../nepl-core/tests/wasm_tail_call.rs)が通過した。集成型、相互再帰、間接呼び出しは適用範囲外である。 |
| E15 | 一部対応 | LLVM 版で反復ごとに増加する局所変数と一時領域を、寿命に応じて再利用する。 | 2026-12-28 23:55:35 JST　[固定長のスロット](../../nepl-core/src/codegen_llvm/stack_tests.rs)を関数の入口に配置し、[集成型の一時領域](../../nepl-core/tests/llvm_runtime_frame.rs)を呼び出し単位で回収した。スタック上限に達した [配列を使う順列計算](static_optimization.md#llvm-の一時領域)は、長さ 7 の通常版と操作回数を取得する版の両方で 29,200 を返した。大きな入力と参照を含む値の検証を継続する。 |
| E16 | 一部対応 | Wasm の整数定数、条件分岐、局所変数を簡約し、トラップと評価順を維持する。 | 2026-12-28 23:59:20 JST　[整数演算](../../nepl-core/src/codegen_wasm/optimize/constant.rs)、[局所変数](../../nepl-core/src/codegen_wasm/optimize/locals.rs)、[定数条件の検査](../../nepl-core/src/codegen_wasm/optimize/tests.rs)が通過した。既存プログラムの生成物と再利用の検査を継続する。 |
| E17 | 一部対応 | メモ化した関数を通常の関数値として受け渡し、Wasm と LLVM で結果と外部から観測できる動作を一致させる。 | 2026-12-30 01:19:41 JST　[memo_call](../../stdlib/core/memo.nepl) は型と純粋性を検査する。Wasm と LLVM は元の関数の識別子を出力する。結果の保存と再利用は未実装である。 [メモ化の設計](private_effect_memoization_purity_design.md)と[関数値の処理](../../nepl-core/src/compiler/function_values.rs)に基づき、異なる関数値のキャッシュの独立性、高階関数を経た呼び出し、失敗時の結果、破棄を照合する。関数の内部識別子とキャッシュの利用状況を外部に公開しない。 |

#### 修正

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| E18 | 一部対応 | 部分編集後に初期化検査の結果と戻り値の所有権の要約を再利用し、再検査と同一の診断と破棄処理を得る。 | [要約の保存形式](../../nepl-core/src/resource/resource_summary_value_cache/stable_mirror.rs)から現在の宣言と位置を復元する。[所有権検査](../../nepl-core/src/resource/owner_entry.rs)では依存先や規則が変わった範囲を再検査する。 |
| E19 | 一部対応 | CLI の検査で依存先の本体を読み込む前に、公開宣言を `.neplmeta` から復元する。 | [公開宣言の復元](../../nepl-core/src/typecheck/materializer.rs)と [CLI](../../nepl-cli/src/main.rs)で、型の別名、再公開、非公開型、実装対象の型を照合する。復元できない場合は必要な依存先を読み直し、ソースからの検査と同じ候補を選ぶ。 |
| E20 | 一部対応 | 分岐を経た関数値の呼び出し先を追跡し、候補を限定できない場合は理由を記録して全候補を検査する。 | [関数値の到達可能性](../../nepl-core/src/compiler/function_values.rs)で `if` と `match` の候補を合流させ、未知の呼び出し先と候補数の上限を区別する。全件検査と受理・拒否の結果を比較する。 |
| E21 | 検証済み | Wasm で関数の一時領域を再利用し、再帰・間接呼び出し・再入時に生存する値と戻り値を保持する。 | 2026-12-30 02:37:11 JST　[一時領域](static_optimization.md#wasm-の一時領域)を区画にまとめ、復帰時に呼び出し元の状態を復元する。[再帰、関数値、ホストからの再入](../../nepl-core/tests/wasm_runtime_frame.rs)を含む 5 件で、256 段の再帰後も親の値と戻り値を保持し、使用後の区画を解放した。[確保失敗と線形メモリの境界](../../nepl-core/src/codegen_wasm/runtime_frame/stack/tests.rs)では要求量だけの再試行と失敗時の状態保持を確認した。D04 の試作と組み合わせた Binary Trees の深さ 10 でヒープの確保回数は 4,892,144 回から 289,438 回、確保と解放の空き領域探索ループは計 712,614,986 回から 1,803,733 回に減った。出力と終了時の線形メモリ 327,680 バイトは一致した。 |

### F　セルフホスト版

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| F01 | 検証済み | 複行文字列と不正な入力の本文、診断、範囲を Rust 版と共通の期待値に合わせる。 | [共通入力](../../nodesrc/test_selfhost_lexer_rust_parity.cts)で 9 例の 203 トークンと、不正なエスケープを含む 35 件の診断コードと範囲を両処理系で照合した。[復号](../../stdlib/neplg2/core/syntax/escape.nepl)では UTF-8 の文字境界を保つ。[長い入力の検査](../../nodesrc/test_selfhost_lexer_scans.cts)は 32,768 バイトの空白と識別子、4,096 個のトークンを扱う。 [整数の診断](../../tests/stdlib/neplg2_negative_literal.n.md)では負号と数値を別々のトークンとして処理し、不正な桁に `type.literal.int_invalid` を表示する。Rust 版と 12 例の診断範囲が一致した。 |
| F02 | 一部対応 | 前置式、パイプ、型ワイルドカードで共通の定義と型を選択する。 | 2026-12-28 17:12:02 JST　[未確定の型引数の検査](../../nepl-core/src/types.rs)で訪問済みの型を記録し、再帰型の走査を有限にした。生成した Wasm は親と子の値の和 42 を返した。[再帰型を受け取る総称関数](../../nepl-core/tests/repro_recursive.rs)で、親の借用中に親を移動する例の拒否を確認した。[関数値と総称型](../../nodesrc/test_selfhost_function_pipeline.cts)の 603 例で診断と検査結果が一致した。[型注釈とパイプ](../../nodesrc/test_selfhost_ascription.cts)は 550 例中 540 例が一致した。引数の個数が異なる候補と、結果型で選ぶ呼び出しを重ねた 10 例に差がある。[式の終端と外側の引数](../../nepl-core/tests/overload/prefix_arity.rs)を併せて検査する修正は、Rust 版の 5 件が通過した。[パターンの検査](../../stdlib/neplg2/core/check/expr/match_actual_member.nepl)では、分岐内の借用と移動、複数の式を含む分岐の結果型、網羅性を Rust 版と照合する。 |
| F03 | 一部対応 | 局所関数の型パラメータと取り込みを検査する。 | 2026-12-28 13:50:58 JST　[複合型のラベル](../../nodesrc/test_selfhost_compound_labels.cts)で、局所束縛と確保失敗時の解放を検査する 2 件が通過した。[局所関数](../../stdlib/neplg2/core/check/module/function_body.nepl)の型パラメータを宣言位置と相対的な深さで区別する。[捕捉の検査](../../stdlib/neplg2/core/check/module/captures.nepl)は選択した関数の呼び出しをたどり、間接的に必要な変数も検出する。[入れ子の総称関数](../../tests/compiler/nested_generics.n.md)の 14 例で受理と拒否、最初の診断の理由、UTF-8 バイト範囲が Rust 版と一致した。分岐と字下げしたブロック内で宣言した局所関数の照合を続ける。 |
| F04 | 一部対応 | 初期化順序と移動を検査し、不正な前方参照を拒否する。 | [初期化の順序](../../stdlib/neplg2/core/check/module/initializers.nepl)を依存関係から決め、循環と未初期化の可変変数を診断する。[前方参照の型](../../nepl-core/tests/let_bindings.rs)では初回の使用位置と初期化式を照合する。[局所関数を介する依存関係](../../stdlib/neplg2/core/check/module/captures.nepl)では、直接・間接に呼び出した関数が参照する外側の変数を検査する。局所関数の宣言より後に定義した不変変数も参照できる。[局所束縛の実行検査](../../nodesrc/test_selfhost_function_pipeline.cts)に加え、線形値の移動に関する照合が残る。 |
| F05 | 一部対応 | 所有権の判定、診断位置、生成コードの値を同じ入力で比較する。 | 2026-12-30 01:19:41 JST　線型値の共通入力 53 件に対して、修正候補は正常例 21 件をすべて受理し、異常例 32 件のうち 14 件を検出した。残り 18 件に条件分岐と反復が含まれる。 セルフホスト版の検査器で、列挙型の宣言から取得した線型性の情報を署名に記録した後、値の消費の検査に使っていないことを確認した。 セルフホスト版の `compiler_check` は[借用](../../tests/compiler/borrow_loop.n.md)の 44 例中 28 例、[フィールドの操作](field_access.md)の 70 例中 39 例を誤って受理した。[線型値](../../tests/compiler/linear.n.md)の 53 例では 32 例を誤って受理した。診断位置と生成コードの比較が残る。 |

#### 修正

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| F06 | 検証済み | 入れ子の型適用と関数型で、引数の階層と順序を型の識別と複製に反映する。 | [型のキー](../../stdlib/neplg2/core/ty/ty/key.nepl)は直接の引数を連続した領域に保存する。[射影と複製の検査](../../tests/stdlib/neplg2_type_key.n.md)で `Box i32` と `Box Box i32` を区別し、後続の引数が型適用の場合も照合した。未解決の推論変数と不正な引数区間を拒否する。 [列挙型の束縛](../../nodesrc/test_selfhost_enum_definition.cts)は 8,192 件の入力を反復処理し、[式の種別の比較](../../nodesrc/test_selfhost_expr_kind_eq.cts)は 6,291 組を検査した。 |
| F07 | 検証済み | セルフホスト版で呼び出しの引数列を式木に格納し、借用元を保持したまま式木を複製する。 | [検査済みの式木](../../stdlib/neplg2/core/check/expr/checked_tree.nepl)は所有する引数列を移動し、借用した列の複製には必要な容量を一度に確保する。[実行検査](../../nodesrc/test_selfhost_checked_tree.cts)で 1 件と 32,768 件の確保回数が一致した。空の式木、自己参照、空ブロック、各確保位置での失敗も検査した。 |

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| F08 | 一部対応 | Rust 版が生成した Wasm と LLVM の両方でセルフホスト版を起動し、受理・拒否・位置を検査する。 | [セルフホスト版の検査](../../nodesrc/test_selfhost_function_pipeline.cts)に用いるプログラムを Rust 版で Wasm と LLVM に出力した。正常な関数の解析結果と、引数の型が合わない場合の `type.overload.no_match`、バイト範囲 105〜109 が一致した。次世代のコンパイラの再構築と生成物の照合が残る。 |

#### 修正

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| F09 | 一部対応 | セルフホスト版の公開 API の説明と実行例が、所有権、失敗時の処理、計算量、制約を正しく示すことを確認する。 | 2026-12-30 01:19:41 JST　[VFS のコンパイル要求](../../stdlib/neplg2/cli/driver.nepl)が入力の読込だけで成功を返す。検査と Wasm 生成の失敗を区別する修正案を検証する。 [文書検査の記録](reviews/selfhost_documentation.md)では 378 ファイル、8,220 宣言に説明がある。正常例、境界値、失敗例の実行と内容の照合が残る。 |
| F10 | 一部対応 | セルフホスト版の構文解析器で、変更しない入力と解析位置、字下げ、解析中の構造を分けて管理する。 | [モジュールの解析](../../stdlib/neplg2/core/syntax/parser/module_parser/loop.nepl)で重複する引数を整理する。字下げの変化、埋め込みコード、入力末尾で構文木と診断位置を照合する。 |

### G　エディタと検査基盤

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| G01 | 検証済み | LSP が未保存の依存先を参照し、閉じた文書の内容を破棄する。 | [未保存の依存先と再解析](../lsp_api.md#編集中の文書と依存先)を検査した。変更文書と推移的な依存元 2 件を各 1 回検査し、無関係な文書は対象から除いた。[文書の終了通知](../../nepl-lsp/src/document_tests.rs)で未保存の本文と診断を破棄し、以後はディスク上の内容を参照する。 |
| G02 | 検証済み | エディタの文書の版と型検査・所有権検査の診断を対応させる。 | [型検査と所有権検査](../lsp_api.md#型検査と所有権検査)は同じ読み込み結果を使用する。依存先の版 3 の変更を依存元の版 8 に通知し、遅れて届いた版 2 の変更は破棄した。[移動後の使用](../../nepl-lsp/src/document_tests.rs)では使用位置と移動元、修正後は空の診断を確認した。 |
| G03 | 検証済み | GUI 再開テストが照合前の終了を検出する。 | [Web フォントの描画再開](../../nodesrc/test_gui_font_web_registered_budgeted_run_polling_loop_runtime.js)を 3 個の Wasm インスタンスで検査した。タイマー登録失敗で `13`、イベント取得失敗で `14`、再開成功で `12` を返し、各ホスト関数の呼び出し回数が一致した。[親プロセス](../../nodesrc/test_gui_runtime_child.js)は終了コード 0 でも結果の欠落、不完全な JSON、回数の相違を拒否する。 [イベント駆動の再開](../../nodesrc/test_gui_font_web_registered_budgeted_run_loop_runtime.js)では、待機、即時実行、タイマーによる再開、異常時の終了を含む 12 例の戻り値とタイマーの設定を照合した。 |
| G04 | 検証済み | Resource IR のモジュール検査で存在しない宣言を拒否し、同じファイルの再読を省く。 | `526880ea5`。[nodesrc/test_resource_checker_responsibility.js](../../nodesrc/test_resource_checker_responsibility.js) の宣言 5 例で検査した。497 ファイルの読み出しは 243,153 回から 497 回になった。 |
| G05 | 検証済み | チュートリアルの本文を総ルビに統一し、表示を確認する。 | [入門編](../../tutorials/getting_started/00_index.n.md)の全 30 ファイルに 1,022 件のルビを付けた。[表示検査](../../nodesrc/test_tutorial_getting_started_render.js)では通常版とプレイグラウンド版の全 60 ページを Chrome で幅 1,280 px と 390 px で確認した。リンクのラベルに含むルビ、目次の順序、本文の折り返しを検査した。実行例 24 件が通過した。 標準ライブラリの [NM パーサ](../../stdlib/nm/parser/scanner.nepl)でも入門編 125 行を検査し、HTML と JSON の両方でルビとその前後の文字列が一致した。 |
| G06 | 一部対応 | 文書テストが実際の返り値、エラー、出力を検査する。 | 2026-12-29 21:54:14 JST　[0ffca4a9e の CI](https://github.com/neknaj/NEPLg2/actions/runs/52517944662)で途中まで記録された文書テスト 3 組には、重複と時間切れを除いて 143 件の失敗があった。標準ライブラリの記録 4,640 件の内訳は通過 663 件、失敗 94 件、対象外 3,883 件である。 [CI の比較ジョブ](https://github.com/neknaj/NEPLg2/actions/runs/52497984165)のうち、時間切れで中断した 9 件について結果を再集計した。通常の失敗 380 件と時間切れ 290 件を区別し、[監督プロセス](../../nodesrc/ci_timeout.js)は 9 件すべてを失敗と判定した。[進捗の復元](../../nodesrc/test_doctest_progress.js)では確定行の欠落と判定の不一致を検出する。監督下で整数と Result の文書テスト 12 件が通過した。[LLVM 版の文書テスト](../../nodesrc/test_llvm_doctest_paths.js)は文書と同じディレクトリから相対 import を解決する。一時領域の検査 2 件と実際の CLI を使う 3 件が通過した。ラスタライズ 13 件と影の描画 14 件の実行を確認した。字形の輪郭を検査する 13 件中 11 件が通過した。残る 2 件は 1 イベントを処理する 2 回の操作のうち後半を計上していなかったため、上限を修正して再検査する。実行を省略していた字形パスの定数判定 18 件を API による検査に置換し、全件が通過した。[描画命令の分割処理](../../tests/stdlib/gui_font_sfnt_glyf_outline_point_stream_item_collection_path_command_stream_prepare.n.md)で前回の発行件数を引き継ぎ、一括処理と照合した。関連する 4 件が通過した。[字形の反復フラグと座標](../../tests/stdlib/gui_font_sfnt_glyf_point_flag_runs.n.md)、描画命令数の上限、輪郭と被覆数の文書テスト 6 件が通過した。[条件付きの宣言の文書](../../nepl-core/tests/doc_comments.rs)を属性の前後いずれに置いても対象に対応付ける。Rust の文書検査 11 件と JavaScript の[抽出検査](../../nodesrc/test_nepl_documentation.js)は通過した。宣言の説明と実行例の不足が残る。[標準ライブラリの検査](../../nodesrc/tests.js)で、メモリ上のファイルの保存と復元、バイト列、ファイル操作、ストリーム出力など 36 ファイルの文書テスト 283 件が通過した。[tests/compiler/shadowing.n.md](../../tests/compiler/shadowing.n.md) の停止中の例を復帰した。[StreamWriter](../../stdlib/std/streamio/writer/state.nepl) と追記処理の文書テスト 15 件で標準出力を照合した。[JSON の組み立て](../../stdlib/tests/json.n.md)は 13 件の値、標準出力と終了コードを検査する。 [core/field](../../stdlib/core/field.nepl) の 4 例を Wasm と LLVM で検査した。 [WASI コマンド](wasi_command.md)の非ゼロ終了とトラップを区別し、Wasmer の有無を変えて TUI を含む 10 件の終了と出力を照合した。 [LLVM の戻り値](wasi_command.md#llvm-の戻り値とプロセスの終了状態)は 32 ビットで記録し、Windows と WSL で `256`、`-1`、`i32` の両端を Wasm と照合した。 [並行検査](wasi_command.md#並行検査の完了条件)では、完了通知の重複と検査結果の欠落を検出する。Wasm と LLVM の各 175 件で予定したテスト ID と結果が一致した。 [コンパイラがトラップした場合](wasi_command.md#コンパイラのトラップ)は `compile_fail` を失敗とし、[停止した Worker](../../nodesrc/test_tests_worker_results.cts) を後続の検査から除く。 [標準ライブラリの指定](wasi_command.md#テストで使用する標準ライブラリ)を両バックエンドで共有し、指定先を読み込めない場合は `compile_fail` の検査を成功とみなさない。 [セルフホスト版の文書検査](../../nodesrc/test_selfhost_documentation_contract.js)で、モジュールおよび宣言の説明の欠落は 0 件になった。文書テストの有無と記載内容の検査は区別している。 [文字を追加する例](../../tests/stdlib/string_char.n.md)では実行時の出力 3 件と、型を省いた文字が複数の候補に適合する場合の診断を区別して検査する。 [GUI の通常ビルド](../../nodesrc/test_gui_font_registered_join_geometry_normal_compile.js)は 37 モジュール 122 関数について、診断の種類、ファイル名と参照位置を照合し、テスト専用の関数が見える場合や依存先で別のエラーが発生した場合に失敗する。2026 年 12 月 29 日の[標準ライブラリの文書検査](../../nodesrc/test_stdlib_documentation_contract.js)では、実行例のない非公開宣言が 187 件で、上限の 153 件を 34 件超えた。境界値と失敗時の処理を含む実行例を補う。 |
| G07 | 一部対応 | 長い文書でカーソルを移動、点滅させても、文書全体の行分割と再配置を繰り返さない。 | [エディタの描画](../../web/src/editor/editor-renderer.ts)で、編集範囲と表示範囲に応じて再計算した行数を記録する。折り返しと選択範囲を含めて全面描画と比較する。 |
| G08 | 一部対応 | Web Playground で、使用するコンパイラが対応する検査、ビルド、実行だけを選択可能にする。 | [Worker](../../web/src/runtime/worker.ts) に処理を依頼する前に成果物と対応機能を確認する。利用できない操作は理由を表示し、別のコンパイラへの意図しない切り替えを防ぐ。 |
| G09 | 未着手 | 端末でサブコマンド、入力ファイル、プログラムの引数を区別し、実行時の引数を WASI に渡す。 | [コマンドの解析](../../web/src/terminal/shell.ts)で、空白を含むパス、`run` と `build` を含むファイル名、`--` 以降の空の引数と同名の引数を検査する。 |
| G10 | 一部対応 | 分割したエディタで本文と保存状態を共有し、表示ごとの選択範囲、フォーカス、終了処理を管理する。 | 2026-12-30 05:37:03 JST　タブの高さを横スクロールバーを除いた領域に合わせた。幅 320〜1,260 px で[選択中のタブと閉じるボタン](../../web/test_editor_interactions.cts)が収まることを確認した。 [Chrome の入力試験](../../web/test_editor_interactions.cts)で再描画、表示領域の変更、タブの切替後にスクロール位置と入力先を照合した。エディタとファイル一覧の位置を個別に保持する。 [エディタの終了処理](../../nodesrc/test_playground_editor_lifecycle.js)では監視とイベントリスナーを解除する。[分割表示の検査](../../nodesrc/test_editor_preparation.mts)では、同じ準備結果を共有し、閉じた表示だけを解放することを確認した。最後の表示を閉じる際の未保存の変更を引き続き検査する。 |
| G11 | 一部対応 | GUI の入力キューの容量を制限し、終了した実行のイベントを次の実行に渡さない。 | 2026-12-29 23:13:03 JST　[入力キューの検査](../../nodesrc/test_web_gui_shared_event_queue.js)で容量を超える移動、サイズ変更、タイマーのイベントを統合し、最新値を保持することを確認した。[端末の検査](../../nodesrc/test_playground_terminal_io.cts)では、停止後の通知と別の実行のウィンドウを識別した。 |
| G12 | 一部対応 | Web Playground の編集から実行、GUI の終了までを実ブラウザで継続的に検査する。 | 2026-12-30 05:37:03 JST　[ブロック崩し](../../web/test_gui_breakout.cts)をソースから実行し、キー入力、ポインター、接触したブロックの消去、リセット、寸法変更、終了を Chrome で確認した。実行中に `Run` を押すと[新しい端末](../../web/src/workspace/panel-manager.ts)を開く。2 本の GUI を同時に起動し、一方の終了後も他方を操作できた。 [Playground](../../web/index.html) で明暗の配色、幅 320〜1,260 px の操作部、キーによる領域配分を確認した。補完候補を Tab、Enter、クリックで確定しても `#imp` の先頭は重複しない。空入力で候補を閉じ、改行後も文書コメントの記号と字下げを保つ。 [Chrome の比較](https://github.com/neknaj/NEPLg2/wiki/measurements_20261230)では、実行準備が完了した後の Run から単色の背景を除く初回描画までの中央値は Counter が 208 ms、Life が 110 ms であった。各 3 回とも解析時に準備した Wasm モジュールを再利用した。 Chrome で [gui_counter](../../examples/gui_counter.nepl) など GUI サンプル 9 件の初回描画と停止を確認した。gui_life は最初の描画後にタイマーを登録する。[終了の検査](../../nodesrc/test_gui_window_lifetime.cts)では、他のウィンドウへの閉鎖要求と自分への閉鎖要求を区別し、終了前に表示領域を解放することを 9 件で確認した。[公開版](https://neknaj.github.io/NEPLg2/)でも Counter の描画と停止に続いて Life を実行し、それぞれ 220 × 142 画素と 1,280 × 722 画素の描画を確認した。 |
| G13 | 一部対応 | WASI のテストで、プログラムの終了後に期待値を照合した記録が欠けている場合は失敗とする。 | G03 で検証した[親プロセスでの照合](../../nodesrc/test_gui_runtime_child.js)を[描画回数の上限の検査](../../nodesrc/test_gui_font_web_registered_budgeted_run_driver_exhaustion_runtime.js)にも適用する。Node.js 22 と 24 で JSON の欠落と意図的な期待値の不一致を検出する。 |
| G14 | 一部対応 | 所有権検査器と標準ライブラリで、複数の責務を持つモジュールを独立して検証できる単位に分割する。 | [初期化状態の合流](../../nepl-core/src/resource/initialized_control.rs)、[コレクション操作の要約](../../nepl-core/src/resource/collection_slot_summary_build_ops.rs)、[描画命令](../../stdlib/core/gui/render_command.nepl)、[セルフホスト版の証明の照合](../../stdlib/neplg2/core/codegen/memo_call_backend_private_cache_proof_gate.nepl)を対象とする。公開経路、診断、実行結果を維持する。 |
| G15 | 一部対応 | エディタで入力直後に字句を色分けし、同じ版に対する意味解析結果を反映する。 | 2026-12-30 03:47:27 JST　[文書コメント](../../web/src/editor-core/documentation-highlight.ts)の見出し、ルビ、テスト指定、コードなどを区別し、入力直後と解析後の色分けを照合した。[nm](../../examples/nm.nepl) を含む 19 例で文書テスト 27 件の抽出結果を保存した。 Web の字句分類と解析の共有を更新し、[定義の選択と色分け](../../nodesrc/test_web_token_classification.cts)で依存先の宣言順とエラーの有無を変えて旧版の出力と照合した。ビルド後のエディタ検査 13 件が通過した。 Chrome で gui_counter の初期表示と意味解析後の 1,387 字句を照合し、範囲の相違と重複がないことを確認した。オーバーロード 55 件は型検査で選択した定義を参照した。[位置の計算](../../nepl-core/src/source_map/positions.rs)では UTF-8 のバイト位置と UTF-16 の単位数を区別する。impl 内のメソッド宣言 4 件が変数として着色される問題が残る。 |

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
| I01 | 一部対応 | 言語に依存しない IR を検査し、命令列をメモリ内で後段へ渡す。 | 2026-12-29 21:54:14 JST　[0ffca4a9e の CI](https://github.com/neknaj/NEPLg2/actions/runs/52517944662)で Wasm と Thumb 向けの文書テストがコンパイルに失敗した。以前の検査では、[出力サイズの計算、確保、書き込みと長さの照合](../../stdlib/compiler/backend/common/output.nepl)を Wasm とネイティブの生成器で共有した。Wasm の 10 件、エミュレータを有効にした x86、RISC-V、Thumb、AArch64 の計 37 件が通過した。セルフホスト版で異なる入力言語を比較する検査は初期化の診断で中断した。[検証器](../../stdlib/compiler/ir/verify.nepl)は `Vec IrInstruction` を順に検査し、成功時に同じ命令列を `IrFunction` に移す。失敗時には領域を解放する。[異常系の検査](../../tests/compiler/backend_ir.n.md)では不正な参照、範囲、型、返却命令と、未検証の関数の直接構築を拒否した。 [引数の検査](../../tests/compiler/backend_arguments.n.md)では宣言した個数、参照位置と実行時の入力数を区別する。 |
| I02 | 検証済み | 参照実行器で整数演算、比較、選択、トラップを再現する。 | [参照実行器](../../stdlib/compiler/ir/interpreter.nepl)で `i32` 演算、比較と評価済みの値の選択を実装した。[実行検査](../../tests/compiler/backend_rpn.n.md)ではゼロ除算、最小値を −1 で割った場合の商と剰余、選択前の停止位置を照合した。 |
| I03 | 一部対応 | セルフホスト版の検査結果から共通 IR を構築する。 | 2026-12-29 21:54:14 JST　[0ffca4a9e の CI](https://github.com/neknaj/NEPLg2/actions/runs/52517944662)で backend_nepl の 8 件が時間切れになった。現行版で再確認する。 [定義 ID の照合](../../nodesrc/test_selfhost_declaration_ids.cts)で宣言とその参照の対応を 6 件検査した。 [NEPL からの変換](../../stdlib/neplg2/core/lower/ir.nepl)では 0〜4 個の `i32` を受け取り `i32` を返す純粋関数を扱う。[仮引数](../../stdlib/neplg2/core/lower/ir/parameters.nepl)を定義 ID で識別し、未使用の `_` を含めて宣言上の位置を保つ。[前置式とパイプの検査](../../tests/compiler/backend_nepl.n.md)では名前の重複と型の誤りも照合した。 |
| I04 | 検証済み | 第二の入力言語として逆ポーランド記法を共通 IR に変換する。 | [逆ポーランド記法の実装例](../../examples/compiler/rpn/frontend.nepl)を `examples/compiler/rpn/` に置いた。[基盤の依存関係](../../nodesrc/test_compiler_layers.cts)を検査し、各言語の文法を共通 IR と出力処理から分離した。[構文と型の検査](../../tests/compiler/backend_rpn.n.md)で整数の範囲、オペランドの過不足、型、UTF-8 のバイト位置を確認した。 |
| I05 | 検証済み | 共通 IR から直接 Wasm を生成し、参照実行器と照合する。 | [Wasm 生成器](../../stdlib/compiler/backend/wasm.nepl)は検証済み関数を借用し、ホスト関数に依存しないモジュールを生成する。[参照実行器との比較](../../nodesrc/test_multilang_wasm.cts)で演算とトラップを照合し、局所変数とセクション長の境界を検査した。 |
| I06 | 検証済み | 共通 IR を版付きバイナリで保存し、読み込み時に整合性を検査する。 | [NIR 形式](../../stdlib/compiler/ir/binary.nepl)の第 1 版は命令数、長さと検査値を保持し、復元時に参照順と型を再検査する。[保存と復元の検査](../../nodesrc/test_multilang_cache.cts)は途中で切れた入力、不正な型や参照、確保失敗と書き込み失敗を含む 8 件が通過した。 0 引数と 2〜4 引数を保存する第 2 版はヘッダに引数の個数を加えた。1 引数には第 1 版を使用する。 |
| I07 | 検証済み | Arm Cortex-M33 用の Thumb 命令を生成し、参照実行器と照合する。 | [Thumb 生成器](../../stdlib/compiler/backend/arm/thumb.nepl)が生成した単一関数を [Cortex-M33 のエミュレータ](../../nodesrc/test_multilang_thumb.cts)で実行した。2 か所のコード配置、結果と停止理由、保存レジスタとスタックを照合した。`3x + 1` の一時領域は [値の参照範囲](../../stdlib/compiler/backend/common/frame.nepl)から 8 バイトと求めた。実機は I08 で扱う。 |
| I08 | 未着手 | RP2350 単体でソースを読み、AOT コンパイルしたプログラムを Flash から XIP で実行する。 | SD カードまたは UART を入力とする。SRAM と Flash の使用範囲、既存のプログラムの保護、実行結果を実機で検査する。PC でコンパイルする E09 と分けて判定する。 |
| I09 | 検証済み | 括弧なしの前置式で、引数ごとに言語や文脈を切り替える。 | 手元の[前置式の構築](../../stdlib/compiler/syntax/prefix.nepl)は各引数の文脈と親のソース位置を保持する。[境界の検査](../../tests/compiler/prefix_context.n.md)で 64 引数、深さ 4,096、内側から外側への復帰、未完の式と余分な入力を確認した。 |
| I10 | 検証済み | 異なる言語で検証した純粋な整数関数をメモリ上で合成する。 | 手元の[関数合成](../../stdlib/compiler/ir/compose.nepl)は型番号と引数の個数を検査し、元の評価順とソース位置を保持する。[NEPL と逆ポーランド記法の両方向](../../nodesrc/test_ir_composition.cts)で参照実行器と Wasm の値、停止理由、停止位置を照合した。対象は 0〜4 引数の直線的な命令列である。 |
| I11 | 検証済み | 一つの前置式で同じ語に異なる引数の個数と演算規則を与え、複数の出力先で結果を照合する。 | 手元の[二つの言語を混ぜる例](language_composition.md)では、`minus` が位置に応じて単項の符号反転と二項の減算になる。[26 式と 14 入力](../../nodesrc/test_mixed_language.cts)で期待値、参照実行器、Wasm が一致した。混在式 6 例を含む 17 入力を[機械語 7 種、各 2 配置](../../nodesrc/test_multilang_targets.cts)で照合した。 |
| I12 | 一部対応 | 共通 IR の式全体をテキストとバイナリの両方で括弧なしの前置順に保存する。 | 2026-12-29 21:54:14 JST　[モジュールの読込](../../stdlib/compiler/ir/prefix/module/text/read.nepl)は次の body または入力末尾によって本体の範囲を決めている。[バイナリ版](../../stdlib/compiler/ir/prefix/module/binary/decode.nepl)も検査後に入力を再走査する。宣言が先行し、式が完結した時点で境界が決まる形式に移行する。 [NIR 第 7 版の拡張案](ir_prefix.md)で、関数型、関数値、間接呼び出しを前置順に保存する。第 6 版で表現できる入力の符号化を維持する。[関数の照合](../../tests/compiler/ir_prefix_module_functions.n.md)と[高階関数の検査](../../tests/compiler/ir_prefix_module_higher_order.n.md)の 8 件は Rust 版の型検査を通過した。保存後の実行と診断位置を検証中である。[NIR 第 6 版](../../stdlib/compiler/ir/prefix/module.nepl)で複数の定義と直接呼び出しを前置順に保存した。文書テスト 13 件が通過し、[呼び出しの復元](../../tests/compiler/ir_prefix_module_assemble.n.md)、[前方参照と不正な値](../../tests/compiler/ir_prefix_module_binary.n.md)を検査した。[直線的な関数](ir_prefix.md)について、[321 関数の照合](../../nodesrc/test_ir_prefix_order.cts)で全 13,399 命令の演算、値、参照先、ソース位置が一致した。[NIR 第 4 版](ir_prefix.md#バイナリ形式-nir-第-4-版)は[固定例 9 件と書き込み障害 208 通り](../../nodesrc/test_ir_prefix_binary.cts)を検査した。[NIR 第 5 版](ir_prefix.md#バイナリ形式-nir-第-5-版)で条件分岐を保存し、[分岐と位置の往復](../../nodesrc/test_ir_prefix_control.cts)で入れ子、評価回数、未選択の枝の検査とソース位置を照合した。第 7 版の間接呼び出しについて、先に停止した式の位置と引数の評価順の照合が残る。 |
| I13 | 一部対応 | NEPL3 へコンパイラ基盤を移す際に、既存の IR、実行結果、診断位置を再現できるようにする。 | 2026-12-28 21:27:15 JST　[NDF のバイト列](../../nodesrc/test_ndf_bytes.cts)に 12 種類のタグの符号列を格納した。既存例と合わせて 24 件で再符号化後の全バイトが一致し、不正な入力 101 件を両版で拒否した。手元で[NEPL3 の構文規則](https://github.com/neknaj/NEPL3/blob/5e615c8b924d7808921e92be4f2ea898835766a2/doc/spec/00-contract.md#L46-L53)に従い、[共通 IR の文法](ir_prefix.md#nepl3-への移行)を登録した。20 例の 101 語で演算とソース位置が一致し、正常な 11 例で命令数と実行結果が一致した。[NDF/1 の Bytes](ir_prefix.md#ndf1-によるバイト列の交換) について、76 バイトの NIR を含む 12 例の符号化が NEPL3 と一致し、不正な入力 101 例を双方が拒否した。[NEPL3 の型参照の修正](https://github.com/neknaj/NEPL3/pull/668)の[CI 12 件](https://github.com/neknaj/NEPL3/actions/runs/52228099978)が通過した。PR は下書きである。呼び出しを含む IR と診断の互換性を引き続き検査する。 |
| I14 | 検証済み | 共通 IR の i32 定数演算と分岐内で確定する比較を、命令番号とソース位置を維持して簡約する。 | 2026-12-28 23:55:35 JST　[簡約処理](../../stdlib/compiler/ir/simplify.nepl)の前後で、[参照実行器と Wasm の検査](../../nodesrc/test_ir_simplify.cts) 16 件が通過した。ゼロ除算、商のオーバーフロー、分岐の合流、定義ごとの引数の違いを含む。 |
| I15 | 一部対応 | 共通 IR 上で通常の関数を部分評価し、既知の引数から確定する値と実行時に残る式を分離する。 | 2026-12-29 17:56:30 JST　[共通 IR の部分評価](../../stdlib/compiler/ir/evaluate.nepl)で、既知の引数だけに依存する部分を計算し、未知の引数を参照する式を残す。[実行検査](../../tests/compiler/ir_partial_evaluation.n.md)で、呼び出しの展開に使う命令数の上限、引数の評価回数、分岐、再帰、間接呼び出しを含む 29 条件を確認した。[セルフホスト版の Wasm 生成](../../stdlib/neplg2/core/codegen/wasm/binary.nepl)に接続した。複数言語からの呼び出し、Wasm 生成、IR の簡約に関する検査 40 件が通過した。集約値を含む部分評価が残る。 |
| I16 | 未着手 | コンパイル時評価に必要な capability、実行ステップ数、メモリと特殊化の上限を管理し、依存する入力を記録する。 | 2026-12-29 16:22:30 JST　[評価の制約と再利用](https://github.com/neknaj/NEPLg2/wiki/compile_time_evaluation_neplg2_1)に従う。上限到達時には必須の評価で診断を返し、最適化では元の処理を保つ。型引数、対象環境、参照先と外部入力の変更による再評価を検証する。 |
| I17 | 一部対応 | Resource IR のダンプ、標準ライブラリの解析キャッシュ、検査の証明を先頭から一度で読み取れる形式にする。 | 2026-12-29 21:54:14 JST　[ダンプ](../../nepl-core/src/resource/dump.rs)の演算と引数列に括弧が残り、エントリポイントの参照が宣言に先行する。[解析キャッシュ](../../nepl-core/src/loader/bundled.rs)は索引と本体を往復し、検査したデータを再読する。巻き戻しを許さない入力で検証する。 |

### J　差分検査・JIT・ホットリロード

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| J01 | 検証済み | コンパイラ基盤を使う全言語に共通の差分検査と実行準備を提供する。 | [編集ごとの検査](../../web/src/runtime/live-program.ts)では、関数 ID、ソース、依存先、処理系が同じ関数を再利用する。[2 言語の統合検査](../../nodesrc/test_live_cli.mts)で片方を編集したときの再検査は 1 件、同じ入力の実行時は 0 件だった。[コンパイラの交代と依存先の変化](../../nodesrc/test_live_program.mts)も再検査の対象である。 [同梱コンパイラの再構築](../../nodesrc/test_live_sources.mts)では間接的な依存先の変更も検出する。 |
| J02 | 検証済み | `nepl check --watch` がファイルの変更を監視し、依存先を含む最新版の検査と実行準備を行う。 | [監視処理](../../nodesrc/live/watch.mts)はソース、依存ファイル、外部コンパイラの変更を検出する。[統合検査](../../nodesrc/test_live_cli.mts)でファイルの置換、削除、復元、UTF-8 の誤りとコンパイラの交代を確認した。起動前に関数の型を照合し、監視側では利用者のプログラムを実行しない。 |
| J03 | 検証済み | `nepl jit` が別プロセスで検査済みの最新版を実行する。 | [実行プロセス](../../nodesrc/live/run.mts)は初回に全関数を取得し、その後は[変更された関数](../../nodesrc/live/protocol.mts)だけを受信する。[CLI の検査](../../nodesrc/test_live_cli.mts)で初回接続、検査失敗後の新規起動の拒否、監視なしでの起動、終了コード 7 と 23 を確認した。 |
| J04 | 一部対応 | エディタの Run までに差分解析と JIT の準備を終え、実行要求後の再検査とコード生成を 0 件にする。 | 2026-12-28 18:34:55 JST　[Chrome の検査](../../web/test_playground.cts)で準備済みの未保存ファイルは、Run と端末の双方で再解析、再コンパイル、Wasm 生成が各 0 件だった。[Run から最初の標準出力まで](performance_comparison.md)の中央値は Chrome で 212.380 ms から 35.570 ms に短縮した。12 月 28 日に各版を 5 回測定し、実行要求後の解析、コンパイル、Wasm の生成は各 0 件だった。[未使用の Worker](../../web/src/runtime/execution-worker.ts)を事前に準備し、初回に 1,317 件のテキストの再送を省いた。[変更、削除、バイナリへの置換](../../nodesrc/test_execution_worker.mts)も照合した。[準備前の変更](../../web/test_playground.cts)は依存先だけの場合、入口だけの場合のいずれも 1 回のコンパイルを要する。 |
| J05 | 検証済み | ループの反復と GUI のフレームの境界でホットリロードし、プログラムの状態を保持する。 | [端末での反復](../../nodesrc/test_live_cli.mts)と [GUI の連続描画](../../web/test_live_view.mts)で、NEPL の更新関数と逆ポーランド記法の描画関数を呼び出した。型エラーの間は両方の旧関数を維持し、修正後の次のフレームで同時に切り替えた。状態は `i32` 1 個である。[実行例](live_execution.md#gui-のホットリロード)では `nepl jit --gui` でフレームごとの値と版を確認できる。 |
| J06 | 一部対応 | 検査に失敗した版、古い版と互換性のない版の差し替えを拒否する。 | [版と関数の照合](../../nodesrc/test_live_program.mts)で型の不一致、関数 ID の変更、差分の欠落、読み込み失敗、検査完了順の逆転を検出した。失敗時は実行中の関数と状態を維持する。現在共有できる状態は `i32` 1 個である。構造体の配置が変わる場合の検査が残る。 |

### K　出力先別の AOT・JIT

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| K01 | 一部対応 | WebAssembly（Wasm）の AOT 出力と JIT 実行を提供する。 | [Wasm 生成器](../../stdlib/compiler/backend/wasm.nepl)は wasm32 の関数を直接出力する。生成したモジュールを保存して実行する経路と、[メモリ上で実行する経路](../../web/src/runtime/live-program.ts)を確認した。WASI と WASIX の入出力を個別に検査する。 [0〜4 引数の出力](../../nodesrc/test_multilang_arguments.cts)では、未使用の引数を含めて宣言の順序を保持する。 |
| K02 | 一部対応 | x86（IA-32）の AOT と JIT に対応する。 | [x86 生成器](../../stdlib/compiler/backend/x86.nepl)の i386 System V ABI を[エミュレータ](../../nodesrc/test_multilang_x86.cts)で検査した。681 入力を 2 か所で実行し、1,362 回で参照実行器と一致した。[ELF32](../../tests/compiler/backend_elf.n.md) を WSL の GNU ld で C とリンクし、65,538 入力を実行した。ネイティブの JIT と差し替えが残る。 |
| K03 | 一部対応 | AMD64（x86-64）の AOT と JIT に対応する。 | [AMD64 の機械語](../../tests/compiler/backend_x86.n.md)は System V ABI の 1,362 回と Windows x64 の 1,354 回で結果、停止理由と保存レジスタを照合した。[ELF64 と COFF](../../tests/compiler/backend_object.n.md) を C とリンクし、Linux の GNU ld、Windows の LLD と link.exe の各構成で 65,538 入力の結果が一致した。実機での JIT と差し替えが残る。 [引数と ABI の検査](../../nodesrc/test_multilang_arguments.cts)で 0〜4 引数の関数を実行した。全 9 対象の ELF と COFF は計 179 個で、各 2 か所に配置した。 手元の[Windows x64 の配置](../../stdlib/compiler/backend/x86/home.nepl)は直線的な命令列で同時に使う値を数え、8 個までを受理する。9 個目が必要な位置も検査した。分岐を含む手元の再検査は System V 1,382 回、Windows x64 1,374 回が通過した。 |
| K04 | 一部対応 | Arm Cortex-M33 の Thumb 命令で AOT と JIT を実行する。 | [エミュレータ](../../tests/compiler/backend_thumb.n.md)で 659 入力を 2 か所に配置し、1,318 回実行した。正常終了 1,284 回、ゼロ除算 30 回、商の範囲外 4 回である。[ELF32 のリンク検査](../../tests/compiler/backend_elf.n.md)で Thumb の属性と C からの呼び出しを確認した。実機の SRAM 上の JIT と外部 Flash からの XIP は未検証である。 |
| K05 | 一部対応 | Arm AArch64 の AOT と JIT に対応する。 | [AArch64 の生成器](../../stdlib/compiler/backend/arm/aarch64.nepl)を [AAPCS64 の検査](../../nodesrc/test_multilang_aarch64.cts)で照合した。エミュレータで 679 入力を 2 か所に配置し、正常復帰 1,324 回、ゼロ除算 30 回、商の範囲外 4 回が一致した。[ELF64](../../tests/compiler/backend_elf.n.md) を LLD で C とリンクし、2 か所に配置して実行した。実機の命令キャッシュの同期と差し替えが残る。 |
| K06 | 一部対応 | RISC-V の RV32 と RV64 で AOT と JIT を実行する。 | [RISC-V 生成器](../../stdlib/compiler/backend/riscv.nepl)は RV32I、RV32IM、RV64I、RV64IM を区別する。[実行検査](../../tests/compiler/backend_riscv.n.md)では各幅 688 入力を 2 か所で実行し、各 1,376 回の結果と停止理由が一致した。[ELF32 と ELF64](../../tests/compiler/backend_elf.n.md) の属性、C からの呼び出しと RV64 の符号拡張を確認した。実機での実行と差し替えは未検証である。 |

### L　NEPL の言語機能と共通 IR

#### 新規実装

| ID | 状態 | 完了条件 | 根拠・残る確認事項 |
|---|---|---|---|
| L01 | 一部対応 | 関数型を含む引数列と結果型を表し、各出力先の ABI に従って渡す。 | [型と関数の配置](compiler_language_coverage.md#実装の配置)に従い、手元のモジュール型表に `i32`、`bool`、関数型を登録した。引数、戻り値、effect を照合し、Wasm では関数表の添字を渡す。各 CPU の ABI における関数値の検査が残る。 |
| L02 | 一部対応 | 複数の関数、直接呼び出し、再帰、前方参照を扱う。 | [手元の変換処理と参照実行器](compiler_language_coverage.md#実装の配置)では、宣言を本体に先立って登録する。前方参照、再帰後の値の保持、相互再帰の上限を確認した。各 CPU の呼び出し規約との照合が残る。 |
| L03 | 一部対応 | 高階関数の引数、返却、保持と間接呼び出しを実行する。 | 2026-12-28 20:12:05 JST　[セルフホスト版 CLI](../../examples/compiler/neplc.nepl) で[部分文字列の比較](../../stdlib/core/str.nepl)の上限を確認でき、未初期化の診断は 6 件から 2 件になった。[標準入力](../../stdlib/std/stdio/read/text.nepl)と[文字列ビルダー](../../stdlib/alloc/string/builder/build.nepl)で UTF-8 の検証対象が初期化済みであることを確認する必要がある。[型引数の変換](../../stdlib/neplg2/core/resolve/type_resolver/project.nepl)で相互再帰する 2 関数は、[共有参照の扱い](../../nepl-core/src/resource/initialized_summary_param_cells.rs)を修正すると、初期化情報の計算が各 3,793 回で中断した状態から各 1 回で完了した。[関数値と名前解決](../../nepl-core/tests/overload/function_boundaries/aliases.rs)では、外側の値と内側の同名関数の優先順位、関数値と引数なしの呼び出しの区別を含む 46 件が通過した。セルフホスト版の[呼び出し候補の選択](../../stdlib/neplg2/core/check/module/expression.nepl)と[共通 IR への変換](../../stdlib/neplg2/core/lower/ir/check.nepl)は同じ規則を使う。 |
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

作業項目の追加前に、現行の実装方針、コード、テストを照合する。旧資料からは未完了の条件のみを引き継ぎ、原因と検証方法が共通するものはまとめる。

同一の反例は一つの ID で追跡する。関連するテストを増やしても分母は増やさない。独立した条件を追加した場合は新しい ID を割り当てる。再発した項目は同じ ID を一部対応に戻す。新旧の比較には ID と基準日を使う。

この文書の基準日、状態、根拠を更新し、リポジトリ直下で次のコマンドを実行する。集計には Node.js 24 を使う。判定の根拠は人が確認する。集計処理はテストを実行しない。

```sh
node nodesrc/implementation_progress.cts --write
node nodesrc/implementation_progress.cts --check
node nodesrc/implementation_progress.cts --html tmp/implementation_progress.html
node nodesrc/implementation_progress.cts --json
node nodesrc/implementation_progress.cts --serve
```

ローカルサーバーでは `/comparison` から性能比較を直接開ける。ポートの既定値は 4173 である。別のポートを使う場合は環境変数 `NEPL_PROGRESS_PORT` で指定する。

Chrome で `node --test web/test_implementation_progress.cts` を実行すると、全項目の一覧と詳細にあるリンク、文書内の参照先、履歴、項目の区分と画面幅による表示を検査する。検査用の HTTP サーバーは実行時に空きポートを選択し、終了時に停止する。

左欄の「作業別」では「修正進捗」と「新規実装進捗」を区別する。既存機能の不具合や性能の改善を修正に、新しい API、検査機能、処理系、形式証明の追加を新規実装に分類する。判定表では分野ごとに `#### 修正` または `#### 新規実装` の見出しを指定する。分野の先頭は既定で修正とする。「計画別」では[進捗表の初版](https://github.com/neknaj/NEPLg2/commit/8c32a8ea6997e0ca444801fcfd226c0cef18a67b)に掲載した 56 件を「当初の計画」、以後に登録した項目を「追加項目」として別々に集計する。初版の ID は固定し、根拠の追記や判定の変更後も区分を維持する。各表の行は分野、列は項目番号を示す。右欄には全項目をまとめて表示し、作業の種類と「追加」の印を併記する。作業、計画、分野、状態を組み合わせて絞り込める。マスを選択すると該当する行と判定の根拠を表示する。状態や分野で絞り込んでも全体の分母は一定に保つ。根拠のファイルへのリンクには、HTML の出力先からの相対パスを用いる。

[この PC の作業進捗](http://127.0.0.1:4173/)は `node nodesrc/implementation_progress.cts --serve` で配信する。表示中のタブは 5 秒ごとに更新を確認する。新しい配信サーバーは HTTP の HEAD で版を照合し、既に起動していた旧版では HTML 内のデータを照合する。判定表、性能比較、HTML テンプレートの更新日時、Git の HEAD に変更があり、再生成に成功した場合にだけ再読み込みする。検索条件、並び順、選択項目、スクロール位置は維持する。非表示のタブは表示を再開した時点で確認する。

通信や生成に失敗したときは直前の表示を保ち、次の周期に再試行する。配信対象は進捗ページと、生成時に根拠として指定したリポジトリ内のファイルに限る。`--html` で保存したファイルを直接開くと、その時点の内容をオフラインで参照できる。

左欄に HTML の生成日時、生成時の HEAD のコミット日時とハッシュ、未コミットの変更の有無を表示する。日時はすべて日本時間（JST）である。各項目の「実装」は根拠に明記したコミット、「判定」は判定表の状態や根拠を変更したコミット、「登録」は初回の判定表を作成したコミット、「追加」はその後に項目を追加したコミットを示す。いずれも Git のコミット日時を用いる。テストを実行した時刻は推定しない。

一覧の初期設定は「新しい順」である。判定表に未コミットの変更がある項目を先頭に置き、実装、判定、追加のうち直近のコミット日時で並べる。初回登録の記録しかない項目は末尾に置き、日時欄に「—」を表示する。同じ日時の項目は判定表の順序を保つ。「ID 順」または「番号順」で元の順序に戻せる。

「最近の更新」には、絞り込み条件に合う更新を一覧の並びにかかわらず最大 3 件表示する。項目を選択すると一覧の該当行に移動し、下欄に詳細を表示する。短縮ハッシュを選択すると、コミットの件名と完全なハッシュを確認できる。
