# 関数の定義とメモリ操作の対応

型付きポインタの [load と store](../../stdlib/core/mem/pointer/scalar.nepl) は、引数が `MemPtr u8` なら 1 バイト、`MemPtr i32` なら 4 バイトを読み書きする。`core/mem/raw` の `store_i32` は整数アドレスに 4 バイトを書き込む。関数名だけではメモリ操作の有無や幅を判定できない。利用者が定義した同名の関数についても、選択された定義の型と本体を検査する。

## 呼び出し先の確定後に操作を識別する

型検査器の [check_function](../../nepl-core/src/typecheck/function_check.rs) は、メモリ操作の候補と定義位置に対応する検査結果が一致するときに `HirFunction.raw_memory_op` を設定する。[関数本体の検査](../../nepl-core/src/source_capability/top_level_raw_calls.rs)は本体の命令と同一モジュール内で確認した呼び出しから操作を特定する。単相化は各定義の検査結果を引き継ぐ。

[CalleeEffects](../../nepl-core/src/resource/lower_raw_memory.rs) は定義の検査結果を単相化後の関数名に対応付ける。Resource IR の生成と HIR との照合はこの対応を使う。外部関数では、`#extern` の接続先のシンボルから識別した effect を局所名に対応付ける。組み込み関数と `#intrinsic` の操作はコンパイラが決定する。

## 関数値を取得する位置で確認すること

`@raw::store_i32` から得た関数値の型には、参照先のメモリ操作を許可した位置が含まれない。取得した値を引数や戻り値として渡すと、間接呼び出しの型からはその位置を復元できない。[effect 検査](../../nepl-core/src/resource/effect_check.rs)は、関数値の取得位置でもメモリ操作の許可を確認する。取得だけでは確保や書き込みの回数は増えない。許可のない位置では `resource.raw.memory_outside_boundary` を報告する。

外部入出力や乱数の取得を行う関数は、`#extern` で `impure` と宣言する。たとえば `fd_write` に局所名 `send` を与えても入出力の effect は変わらない。既知の外部操作が要求する effect と宣言の型が矛盾すると、[型検査器](../../nepl-core/src/typecheck/extern_import.rs)は宣言の型を指して `effect.extern.requires_impure` を報告する。コンパイラが認識しない外部シンボルの effect は、宣言した型に従う。

[共通試験](../../tests/compiler/operation_identity.n.md)は同名関数を呼び分けた結果と拒否時の診断コードを検査する。[Rust の試験](../../nepl-core/tests/resource_ir.rs)では関数値の取得位置、診断の説明と修正案を照合する。

## `MemPtr` の由来と転送件数

`alloc_region` が返す `Result` の `Ok` には、確保した領域の `RegionToken` が格納される。[Resource IR の解析](../../nepl-core/src/resource/effect_summary_seed_walk.rs)は、仮引数のどのフィールドや列挙型の値が戻り値のどの位置に到達するかを記録する。`match` で取り出した値と、`unwrap_ok` や利用者定義の関数を介して取得した値には、同じ規則を適用する。

`if` で二つのポインタから一方を選ぶ場合、片方の確保記録だけでは、選択したポインタの由来を証明できない。[アクセス時の検査](../../nepl-core/src/resource/effect_checked_memptr.rs)は、由来を証明できない入力が到達する引数の番号を示す。選択前のポインタの由来は変化しない。

[型付きの `mem_copy` と `mem_move`](../../stdlib/core/mem/pointer/bulk.nepl)は、転送件数が 0 の場合にコピー元もコピー先も参照せず、`Result::Ok unit` を返す。定義の検査結果と両ポインタの型が一致し、第 3 引数が整数リテラル `0` の場合に限り、この呼び出しでのポインタの由来の検査を省略する。引数の評価と effect 検査は行う。[回帰試験](../../nepl-core/tests/resource_ir/checked_returns.rs)は、件数を変数から取得する場合、整数アドレスを渡す場合、利用者が同名関数を定義した場合も検査する。

整数アドレスに対する `raw::mem_copy 0 0 0` は、転送件数にかかわらず `resource.raw.memory_outside_boundary` の対象である。診断には `cannot copy data between raw addresses here` と表示し、`core/mem` の `mem_copy` に二つの `MemPtr` と要素数を渡す方法を示す。
