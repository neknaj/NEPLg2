# 関数の定義とメモリ操作の対応

`store_i32` という名前だけでは、書き込み先の種類も、メモリ操作の有無も決まらない。`core/mem/raw` の関数は整数アドレスに書き込む。`core/mem/pointer/scalar` の関数は `MemPtr i32` を受け取る。利用者が定義した関数は、同名でも独自の型と本体を持つ。

## 呼び出し先の確定後に操作を識別する

型検査器の [check_function](../../nepl-core/src/typecheck/function_check.rs) は、メモリ操作の候補と定義位置に対応する検査結果が一致するときに `HirFunction.raw_memory_op` を設定する。[関数本体の検査](../../nepl-core/src/source_capability/top_level_raw_calls.rs)は本体の命令と同一モジュール内で確認した呼び出しから操作を特定する。単相化は各定義の検査結果を引き継ぐ。

[CalleeEffects](../../nepl-core/src/resource/lower_raw_memory.rs) は定義の検査結果を単相化後の関数名に対応付ける。Resource IR の生成と HIR との照合はこの対応を使う。外部関数では、`#extern` の接続先のシンボルから識別した effect を局所名に対応付ける。組み込み関数と `#intrinsic` の操作はコンパイラが決定する。

## 関数値を取得する位置で確認すること

`@raw::store_i32` から得た関数値の型には、参照先のメモリ操作を許可した位置が含まれない。取得した値を引数や戻り値として渡すと、間接呼び出しの型からはその位置を復元できない。[effect 検査](../../nepl-core/src/resource/effect_check.rs)は、関数値の取得位置でもメモリ操作の許可を確認する。取得だけでは確保や書き込みの回数は増えない。許可のない位置では `resource.raw.memory_outside_boundary` を報告する。

外部入出力や乱数の取得を行う関数は、`#extern` で `impure` と宣言する。たとえば `fd_write` に局所名 `send` を与えても入出力の effect は変わらない。既知の外部操作が要求する effect と宣言の型が矛盾すると、[型検査器](../../nepl-core/src/typecheck/extern_import.rs)は宣言の型を指して `effect.extern.requires_impure` を報告する。コンパイラが認識しない外部シンボルの effect は、宣言した型に従う。

[共通試験](../../tests/compiler/operation_identity.n.md)は同名関数を呼び分けた結果と拒否時の診断コードを検査する。[Rust の試験](../../nepl-core/tests/resource_ir.rs)では関数値の取得位置、診断の説明と修正案を照合する。
