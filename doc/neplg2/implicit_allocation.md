# コード生成時のメモリ確保

`Cell 37` は、構造体を生成する式である。現在の Wasm と LLVM の実装は、フィールドを線形メモリに格納し、先頭アドレスを構造体の値として渡す。したがって、ソースに確保関数の呼び出しが一つも現れないプログラムでも、生成コードから確保関数を呼ぶことがある。

## 配置の計算と領域の確保を分離する

`core/mem/layout` は型の大きさとアラインメントを計算する。`core/field` はフィールドの操作を組み込み命令に対応付ける。両モジュールのいずれも、特定の確保関数を選択する必要がない。例えば `#no_prelude` で `core/field` だけを読み込むと、[フィールドの読み出し](../../tests/compiler/implicit_allocation.n.md)に標準のアロケータを組み込まずに済む。ただし、現在のコード生成では構造体の格納領域を引き続き確保する。

[core/mem/types](../../stdlib/core/mem/types.nepl) は `MemPtr .T` の定義と同じ場所に `Clone` と `Copy` の実装を置く。ポインタを複製しても、解放の責任を持つ `RegionToken .T` は複製されない。`Option` と `Result` は [基本型のトレイト](../../stdlib/core/traits/copy/primitive.nepl)だけに依存する。

[単独 import のテスト](../../nepl-core/tests/neplg2.rs) `core_values_and_layout_do_not_load_the_allocator_without_prelude` は、各モジュールの利用例を実行し、読み込んだファイルの一覧に `core/mem/allocator` と `core/mem/raw` が含まれないことを確認する。

## HIR の型を使って確保関数を選ぶ

[allocator_symbol](../../nepl-core/src/runtime_helpers.rs) は引数と戻り値がともに NEPL の `i32` である候補に限り、`__nepl_rt_alloc`、`alloc_raw`、`alloc` の順に選択する。末尾の二つは従来の確保関数との互換用である。標準の `alloc` の戻り値は `Result i32 str` なので候補から外れる。コード生成後は `Result` のアドレスも `i32` で表されるため、この判定には変換前の型が必要になる。

[到達可能性の解析](../../nepl-core/src/compiler.rs)と [Wasm の事前検査](../../nepl-core/src/wasm_shared.rs)は `ImplicitAllocation::take_for` を共有する。最初に到達した確保式で確保関数を処理対象に加え、その本体が呼び出す関数もたどる。

| 式 | 領域を確保する条件 |
|---|---|
| 構造体、列挙型、タプルの構築 | 値の格納領域を生成する |
| フィールドやメモリの読み出し、参照外し | 集成型の値を複製する |
| `match` の束縛 | 集成型のペイロードを値として取り出す |
| アドレスの取得 | 格納領域が必要なスカラー値を参照する。または `Copy` の集成型の局所変数を可変借用し、複製元と格納領域を分離する |
| 文字列リテラル | LLVM が文字列を実行時に生成する。Wasm はデータセグメントに配置する |
| `callsite_span` | Wasm が呼び出し位置の情報を構築する |

## 可変借用の開始時に複製した値の格納領域を分離する

`Copy` の構造体を `let b a` で複製すると、Wasm と LLVM は当初、同じアドレスを両方の変数に格納する。このまま `put a "value" 37` を実行すると、`b` からも更新後の値が見えてしまう。[mutable_copy_local](../../nepl-core/src/runtime_helpers.rs) は局所変数が保持する集成型の可変借用を識別する。コード生成器はその時点の値を新しい領域に複製し、更新する変数と可変参照に同じアドレスを設定する。

`let r &mut a` に続く `put r "value" 37` と `put r "value" 41` は同じ領域に書き込む。`&mut *r` もその領域を指す。可変借用のたびに複製するため、`put a` を繰り返す場合は確保費用が残る。[複製と更新のテスト](../../tests/compiler/field_update.n.md) は、二度の更新の間に複製した値も検査する。

## 失敗時はフィールドの書き込みを開始しない

[Wasm](../../nepl-core/src/codegen_wasm.rs) と [LLVM](../../nepl-core/src/codegen_llvm.rs) の `emit_alloc_call` は、暗黙の確保で 0 が返った場合や、領域の終端が線形メモリを超える場合にトラップを発生させる。大きさ 0 の集成型にも 1 バイトを要求する。戻り値 0 をそのまま使うと、Wasm ではアドレス 0 にあるヒープの管理情報を最初のフィールドが上書きしてしまう。

標準の確保関数を含まない Wasm は、静的データの直後から順に領域を確保する。必要なページ数を計算し、メモリの拡張が成功してからヒープの末尾を更新する。LLVM では線形メモリの上限を 64 MiB とする。いずれの簡易実装も個別の領域の再利用を行わない。

直接呼び出し用の `.neplobj` 断片に簡易実装を埋め込むと、リンク先で選択した確保関数を経由しない。確保関数の再配置情報を持たない断片は出力対象から除き、リンク先の設定で関数本体を生成する。対応するテストは `neplobj_requires_a_relocation_for_implicit_allocation` である。
