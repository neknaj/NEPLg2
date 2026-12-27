# 公開する関数型の検査

## 結果型に未解決の推論変数を含む関数

推論変数には処理ごとの番号が割り当てられる。公開する関数型に推論変数が残る場合は、番号を記録する前に検査を終了する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/collections/vec" as v
#import "core/result" as *
#import "core/test" as *
#import "core/traits/eq" as *
#import "neplg2/core/ty/ty" as *
#import "neplg2/core/ty/effect" as *
#import "neplg2/core/check/module/memo_trait_public_function_signature" as *

fn main %impure fn void i32 \void:
    let arena0 unwrap_ok selfhost_type_arena_new
    let variable unwrap_ok (selfhost_type_arena_add_fresh_inference_variable arena0)
    let result_type selfhost_type_arena_alloc_type_id &variable
    let arena1 selfhost_type_arena_alloc_into_arena variable
    let args %Result Vec SelfhostTypeId StdErrorKind v::new
    let function unwrap_ok (selfhost_type_arena_add_function arena1 (unwrap_ok args) result_type)
    let signature selfhost_type_arena_alloc_type_id &function
    let arena selfhost_type_arena_alloc_into_arena function
    let table unwrap_ok selfhost_memo_trait_stable_nominal_key_table_new
    let result selfhost_memo_trait_public_function_signature_shape_hash_result &arena &table signature SelfhostEffectKind::Pure
    selfhost_type_arena_free arena
    selfhost_memo_trait_stable_nominal_key_table_free table
    assert eq (unwrap_err result) SelfhostMemoTraitPublicFunctionSignatureTypeHashErrorKind::UnresolvedInferenceVariable
    0
```
