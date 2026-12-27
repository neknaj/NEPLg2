# NEPLg2 self-host Match inference

## 先頭の分岐から得た期待型による再検査と名前の解決

期待型を指定しない呼び出しで候補が複数残る場合に、型引数を持つ列挙型を含めて再検査する。束縛名と本文の識別子が末尾 1 バイトだけ異なる例、複数の式および数値リテラルを含む本文では、名前を解決できない理由を区別する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4

#import "neplg2/core/check/expr/stage1_match_actual_direct_fixture" as *

fn main %impure fn void i32 \void:
    if selfhost_check_expr_stage1_fixture_match_actual_arm_retry 0 1
```

## 関数型の引数と結果を通じた推論変数の束縛

期待型 `fn T T` に対して `fn i32 i32` は `T` を一度だけ束縛する。`fn i32 bool` は束縛の衝突として扱い、候補の型に推論変数が残る場合は未解決の変数として報告する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4

#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/traits/eq" as *
#import "neplg2/core/ty/ty/arena" as *
#import "neplg2/core/ty/ty/id" as *
#import "neplg2/core/ty/ty/inference_match" as *
#import "neplg2/core/ty/ty/kind/model" as *

fn unary %impure fn SelfhostTypeArena impure fn SelfhostTypeId impure fn SelfhostTypeId SelfhostTypeArenaAlloc \arena\arg\result:
    let params %Vec SelfhostTypeId unwrap_ok v::filled 1 arg
    unwrap_ok selfhost_type_arena_add_function arena params result

fn binds %impure fn &SelfhostTypeArena impure fn SelfhostTypeId impure fn SelfhostTypeId impure fn SelfhostTypeId bool \arena\expected\actual\ty:
    match selfhost_inference_match_expected_result arena expected actual:
        Result::Err _error: false
        Result::Ok table:
            let found match selfhost_inference_binding_table_get &table 0:
                Option::Some binding: eq binding.concrete_type ty
                Option::None: false
            let unique eq (selfhost_inference_binding_table_len &table) 1
            selfhost_inference_binding_table_free table
            and found unique

fn main %impure fn void i32 \void:
    let arena0 unwrap_ok selfhost_type_arena_new
    let var_alloc unwrap_ok selfhost_type_arena_add_fresh_inference_variable arena0
    let var selfhost_type_arena_alloc_type_id &var_alloc
    let i32_alloc unwrap_ok selfhost_type_arena_add_primitive (selfhost_type_arena_alloc_into_arena var_alloc) SelfhostPrimitiveTypeKind::I32
    let int_ty selfhost_type_arena_alloc_type_id &i32_alloc
    let bool_alloc unwrap_ok selfhost_type_arena_add_primitive (selfhost_type_arena_alloc_into_arena i32_alloc) SelfhostPrimitiveTypeKind::Bool
    let bool_ty selfhost_type_arena_alloc_type_id &bool_alloc
    let expected_alloc unary (selfhost_type_arena_alloc_into_arena bool_alloc) var var
    let expected selfhost_type_arena_alloc_type_id &expected_alloc
    let good_alloc unary (selfhost_type_arena_alloc_into_arena expected_alloc) int_ty int_ty
    let good selfhost_type_arena_alloc_type_id &good_alloc
    let bad_alloc unary (selfhost_type_arena_alloc_into_arena good_alloc) int_ty bool_ty
    let bad selfhost_type_arena_alloc_type_id &bad_alloc
    let deferred_alloc unary (selfhost_type_arena_alloc_into_arena bad_alloc) int_ty var
    let deferred selfhost_type_arena_alloc_type_id &deferred_alloc
    let arena selfhost_type_arena_alloc_into_arena deferred_alloc
    let conflict match selfhost_inference_match_expected_result &arena expected bad:
        Result::Ok table:
            selfhost_inference_binding_table_free table
            false
        Result::Err error: match error:
            SelfhostInferenceMatchErrorKind::BindingConflict: true
            _: false
    let unresolved match selfhost_inference_match_expected_result &arena expected deferred:
        Result::Ok table:
            selfhost_inference_binding_table_free table
            false
        Result::Err error: match error:
            SelfhostInferenceMatchErrorKind::UnresolvedActualInferenceVariable: true
            _: false
    let identical match selfhost_inference_match_expected_result &arena expected expected:
        Result::Ok table:
            selfhost_inference_binding_table_free table
            false
        Result::Err error: match error:
            SelfhostInferenceMatchErrorKind::UnresolvedActualInferenceVariable: true
            _: false
    let consistent binds &arena expected good int_ty
    selfhost_type_arena_free arena
    add (if conflict 0 1) (add (if unresolved 0 2) (add (if identical 0 4) (if consistent 0 8)))
```

## 関数型の入れ子、引数の個数、循環する結果型

引数を取らない関数の結果型から推論した型を、外側の関数の結果型にも適用する。引数の個数が異なる場合は束縛の衝突、型が自分自身を参照する場合は無効な型 ID として扱う。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4

#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/traits/eq" as *
#import "neplg2/core/ty/ty/arena" as *
#import "neplg2/core/ty/ty/id" as *
#import "neplg2/core/ty/ty/inference_match" as *
#import "neplg2/core/ty/ty/kind/model" as *

fn main %impure fn void i32 \void:
    let arena0 unwrap_ok selfhost_type_arena_new
    let var_alloc unwrap_ok selfhost_type_arena_add_fresh_inference_variable arena0
    let var selfhost_type_arena_alloc_type_id &var_alloc
    let int_alloc unwrap_ok selfhost_type_arena_add_primitive (selfhost_type_arena_alloc_into_arena var_alloc) SelfhostPrimitiveTypeKind::I32
    let int_ty selfhost_type_arena_alloc_type_id &int_alloc
    let expected_alloc unwrap_ok selfhost_type_arena_add_function (selfhost_type_arena_alloc_into_arena int_alloc) v::vec_empty var
    let expected selfhost_type_arena_alloc_type_id &expected_alloc
    let actual_alloc unwrap_ok selfhost_type_arena_add_function (selfhost_type_arena_alloc_into_arena expected_alloc) v::vec_empty int_ty
    let actual selfhost_type_arena_alloc_type_id &actual_alloc
    let left_args %Vec SelfhostTypeId unwrap_ok v::filled 1 expected
    let left_alloc unwrap_ok selfhost_type_arena_add_function (selfhost_type_arena_alloc_into_arena actual_alloc) left_args var
    let left selfhost_type_arena_alloc_type_id &left_alloc
    let right_args %Vec SelfhostTypeId unwrap_ok v::filled 1 actual
    let right_alloc unwrap_ok selfhost_type_arena_add_function (selfhost_type_arena_alloc_into_arena left_alloc) right_args int_ty
    let right selfhost_type_arena_alloc_type_id &right_alloc
    let arena1 selfhost_type_arena_alloc_into_arena right_alloc
    let cycle selfhost_type_id_new selfhost_type_arena_len &arena1
    let cyclic_alloc unwrap_ok selfhost_type_arena_add_function arena1 v::vec_empty cycle
    let arena selfhost_type_arena_alloc_into_arena cyclic_alloc
    let nested match selfhost_inference_match_expected_result &arena left right:
        Result::Err _error: false
        Result::Ok table:
            let found match selfhost_inference_binding_table_get &table 0:
                Option::Some binding: eq binding.concrete_type int_ty
                Option::None: false
            let unique eq (selfhost_inference_binding_table_len &table) 1
            selfhost_inference_binding_table_free table
            and found unique
    let arity match selfhost_inference_match_expected_result &arena expected right:
        Result::Ok table:
            selfhost_inference_binding_table_free table
            false
        Result::Err error: match error:
            SelfhostInferenceMatchErrorKind::BindingConflict: true
            _: false
    let invalid_actual match selfhost_inference_match_expected_result &arena expected cycle:
        Result::Ok table:
            selfhost_inference_binding_table_free table
            false
        Result::Err error: match error:
            SelfhostInferenceMatchErrorKind::InvalidTypeId: true
            _: false
    let invalid_expected match selfhost_inference_match_expected_result &arena cycle actual:
        Result::Ok table:
            selfhost_inference_binding_table_free table
            false
        Result::Err error: match error:
            SelfhostInferenceMatchErrorKind::InvalidTypeId: true
            _: false
    selfhost_type_arena_free arena
    add (if nested 0 1) (add (if arity 0 2) (add (if invalid_actual 0 4) (if invalid_expected 0 8)))
```
