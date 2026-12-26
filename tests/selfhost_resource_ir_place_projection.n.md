# Self-host Resource IR Place projection

Rust 版の `PlaceProjection` と `ResourceOffset` の全バリアントについて、有効な値の受理と不正な値の拒否を確認する。

neplg2:test
```neplg2
#entry main
#indent 4
#target std
#import "neplg2/core/codegen/resource_ir_place_projection" as *
#import "std/test" as *
fn main %fn void i32 \void:
    test_assertion_exit_code assert_ne_bool "projection model validates all variants" false selfhost_resource_ir_place_projection_stage0
```

## 列挙型のシンボル表

同じ綴りの再登録では既存の識別子を返す。未確定の識別子、未知の形式、`i32` の最小値を含む範囲外の識別子、所属の不一致、綴りの重複をそれぞれ判別する。

neplg2:test
```neplg2
#entry main
#indent 4
#target std
#import "neplg2/core/codegen/resource_ir_place_projection" as *
#import "std/test" as *
fn main %impure fn void i32 \void:
    test_assertion_exit_code assert_ne_bool "canonical symbol membership and distinct diagnostics" false selfhost_resource_ir_canonical_symbol_table_stage0
```

## 長いバリアント名の比較

UTF-8 で 32,768 バイトの共通部分を生成する。同じ綴りを再登録した場合は同じシンボルを得る。末尾の 1 バイトだけが異なる場合と、一方が他方の接頭辞である場合は異なるシンボルを得る。

neplg2:test
```neplg2
#entry main
#indent 4
#target core
#import "alloc/string/concat" as *
#import "core/math" as *
#import "core/result" as *
#import "neplg2/core/codegen/resource_ir_place_projection" as *

fn main %impure fn void i32 \void:
    let mut prefix "α"
    let mut i 0
    while lt i 14:
        do:
            set prefix unwrap_ok concat_result prefix prefix
            set i add i 1
    let first unwrap_ok concat_result prefix "x"
    let second unwrap_ok concat_result prefix "y"
    let table unwrap_ok selfhost_resource_ir_canonical_symbol_table_new
    let a unwrap_ok selfhost_resource_ir_canonical_symbol_table_intern table first
    let a_id selfhost_resource_ir_interned_symbol &a
    let b unwrap_ok selfhost_resource_ir_canonical_symbol_table_intern (selfhost_resource_ir_interned_into_table a) first
    let b_id selfhost_resource_ir_interned_symbol &b
    let c unwrap_ok selfhost_resource_ir_canonical_symbol_table_intern (selfhost_resource_ir_interned_into_table b) second
    let c_id selfhost_resource_ir_interned_symbol &c
    let d unwrap_ok selfhost_resource_ir_canonical_symbol_table_intern (selfhost_resource_ir_interned_into_table c) prefix
    let d_id selfhost_resource_ir_interned_symbol &d
    let final_table selfhost_resource_ir_interned_into_table d
    let valid is_ok selfhost_resource_ir_canonical_symbol_table_validate_result &final_table
    selfhost_resource_ir_canonical_symbol_table_free final_table
    let distinct and not same_symbol a_id c_id not same_symbol a_id d_id
    if and valid and distinct same_symbol a_id b_id 0 1
```
