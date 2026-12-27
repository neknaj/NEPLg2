# NEPLg2 self-host canonical type key

## projects_equivalent_applied_types_to_equal_canonical_keys

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn add_single_arg_applied %impure fn SelfhostTypeArena impure fn SelfhostNamedTypeId impure fn SelfhostTypeId Result SelfhostTypeArenaAlloc StdErrorKind \arena\nominal_id\arg:
    let params_result %Result Vec SelfhostTypeId StdErrorKind new
    match params_result:
        Result::Ok params0:
            match push params0 arg:
                Result::Ok params1:
                    selfhost_type_arena_add_applied_named arena nominal_id params1
                Result::Err e:
                    let error %StdErrorKind error_kind &e
                    let returned %Vec SelfhostTypeId into_owner e
                    free returned
                    selfhost_type_arena_free arena
                    Result::Err error
        Result::Err e:
            selfhost_type_arena_free arena
            Result::Err e

fn main %impure fn void i32 \void:
    let checks0 checks_new
    match selfhost_type_arena_new:
        Result::Ok arena0:
            match selfhost_type_arena_add_primitive arena0 SelfhostPrimitiveTypeKind::I32:
                Result::Ok alloc1:
                    let i32_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc1
                    match selfhost_type_arena_add_primitive selfhost_type_arena_alloc_into_arena alloc1 SelfhostPrimitiveTypeKind::Bool:
                        Result::Ok alloc2:
                            let bool_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc2
                            let box_id %SelfhostNamedTypeId selfhost_named_type_id_new 42
                            match add_single_arg_applied selfhost_type_arena_alloc_into_arena alloc2 box_id i32_id:
                                Result::Ok alloc3:
                                    let box_i32_a %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc3
                                    match add_single_arg_applied selfhost_type_arena_alloc_into_arena alloc3 box_id i32_id:
                                        Result::Ok alloc4:
                                            let box_i32_b %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc4
                                            match add_single_arg_applied selfhost_type_arena_alloc_into_arena alloc4 box_id bool_id:
                                                Result::Ok alloc5:
                                                    let box_bool %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc5
                                                    let type_arena %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc5
                                                    match selfhost_canonical_type_key_arena_new:
                                                        Result::Ok key_arena0:
                                                            match selfhost_canonical_type_key_project_into_arena &type_arena key_arena0 box_i32_a:
                                                                Result::Ok key_alloc1:
                                                                    let key_a %SelfhostCanonicalTypeKeyId selfhost_canonical_type_key_arena_alloc_key_id &key_alloc1
                                                                    let key_arena1 %SelfhostCanonicalTypeKeyArena selfhost_canonical_type_key_arena_alloc_into_arena key_alloc1
                                                                    match selfhost_canonical_type_key_project_into_arena &type_arena key_arena1 box_i32_b:
                                                                        Result::Ok key_alloc2:
                                                                            let key_b %SelfhostCanonicalTypeKeyId selfhost_canonical_type_key_arena_alloc_key_id &key_alloc2
                                                                            let key_arena2 %SelfhostCanonicalTypeKeyArena selfhost_canonical_type_key_arena_alloc_into_arena key_alloc2
                                                                            match selfhost_canonical_type_key_project_into_arena &type_arena key_arena2 box_bool:
                                                                                Result::Ok key_alloc3:
                                                                                    let key_bool %SelfhostCanonicalTypeKeyId selfhost_canonical_type_key_arena_alloc_key_id &key_alloc3
                                                                                    let key_arena3 %SelfhostCanonicalTypeKeyArena selfhost_canonical_type_key_arena_alloc_into_arena key_alloc3
                                                                                    let checks1 checks_push checks0 check selfhost_canonical_type_key_equal &key_arena3 key_a key_b
                                                                                    let checks2 checks_push checks1 check not selfhost_canonical_type_key_equal &key_arena3 key_a key_bool
                                                                                    let checks3 checks_push checks2 check_eq 6 selfhost_canonical_type_key_arena_node_len &key_arena3
                                                                                    let checks4 checks_push checks3 check_eq 3 selfhost_canonical_type_key_arena_arg_len &key_arena3
                                                                                    selfhost_canonical_type_key_arena_free key_arena3
                                                                                    selfhost_type_arena_free type_arena
                                                                                    let shown checks_print_report checks4
                                                                                    checks_exit_code shown
                                                                                Result::Err _e:
                                                                                    selfhost_type_arena_free type_arena
                                                                                    let checks1 checks_push checks0 Result::Err "Box bool canonical key projection failed"
                                                                                    let shown checks_print_report checks1
                                                                                    checks_exit_code shown
                                                                        Result::Err _e:
                                                                            selfhost_type_arena_free type_arena
                                                                            let checks1 checks_push checks0 Result::Err "second Box i32 canonical key projection failed"
                                                                            let shown checks_print_report checks1
                                                                            checks_exit_code shown
                                                                Result::Err _e:
                                                                    selfhost_type_arena_free type_arena
                                                                    let checks1 checks_push checks0 Result::Err "first Box i32 canonical key projection failed"
                                                                    let shown checks_print_report checks1
                                                                    checks_exit_code shown
                                                        Result::Err _e:
                                                            selfhost_type_arena_free type_arena
                                                            let checks1 checks_push checks0 Result::Err "canonical key arena allocation failed"
                                                            let shown checks_print_report checks1
                                                            checks_exit_code shown
                                                Result::Err _e:
                                                    let checks1 checks_push checks0 Result::Err "Box bool allocation failed"
                                                    let shown checks_print_report checks1
                                                    checks_exit_code shown
                                        Result::Err _e:
                                            let checks1 checks_push checks0 Result::Err "second Box i32 allocation failed"
                                            let shown checks_print_report checks1
                                            checks_exit_code shown
                                Result::Err _e:
                                    let checks1 checks_push checks0 Result::Err "first Box i32 allocation failed"
                                    let shown checks_print_report checks1
                                    checks_exit_code shown
                        Result::Err _e:
                            let checks1 checks_push checks0 Result::Err "bool type allocation failed"
                            let shown checks_print_report checks1
                            checks_exit_code shown
                Result::Err _e:
                    let checks1 checks_push checks0 Result::Err "i32 type allocation failed"
                    let shown checks_print_report checks1
                    checks_exit_code shown
        Result::Err _e:
            let checks1 checks_push checks0 Result::Err "type arena allocation failed"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## preserves_zero_argument_function_boundary

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn add_one_arg_function %impure fn SelfhostTypeArena impure fn SelfhostTypeId impure fn SelfhostTypeId Result SelfhostTypeArenaAlloc StdErrorKind \arena\arg_id\result_id:
    let params_result %Result Vec SelfhostTypeId StdErrorKind new
    match params_result:
        Result::Ok params0:
            match push params0 arg_id:
                Result::Ok params1:
                    selfhost_type_arena_add_function arena params1 result_id
                Result::Err e:
                    let error %StdErrorKind error_kind &e
                    let returned %Vec SelfhostTypeId into_owner e
                    free returned
                    selfhost_type_arena_free arena
                    Result::Err error
        Result::Err e:
            selfhost_type_arena_free arena
            Result::Err e

fn add_zero_arg_function %impure fn SelfhostTypeArena impure fn SelfhostTypeId Result SelfhostTypeArenaAlloc StdErrorKind \arena\result_id:
    let params_result %Result Vec SelfhostTypeId StdErrorKind new
    match params_result:
        Result::Ok params:
            selfhost_type_arena_add_function arena params result_id
        Result::Err e:
            selfhost_type_arena_free arena
            Result::Err e

fn main %impure fn void i32 \void:
    let checks0 checks_new
    match selfhost_type_arena_new:
        Result::Ok arena0:
            match selfhost_type_arena_add_primitive arena0 SelfhostPrimitiveTypeKind::Unit:
                Result::Ok alloc1:
                    let unit_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc1
                    match selfhost_type_arena_add_primitive selfhost_type_arena_alloc_into_arena alloc1 SelfhostPrimitiveTypeKind::Bool:
                        Result::Ok alloc2:
                            let bool_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc2
                            match add_one_arg_function selfhost_type_arena_alloc_into_arena alloc2 unit_id bool_id:
                                Result::Ok alloc3:
                                    let inner_fn %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc3
                                    match add_zero_arg_function selfhost_type_arena_alloc_into_arena alloc3 inner_fn:
                                        Result::Ok alloc4:
                                            let outer_fn %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc4
                                            let type_arena %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc4
                                            match selfhost_canonical_type_key_arena_new:
                                                Result::Ok key_arena0:
                                                    match selfhost_canonical_type_key_project_into_arena &type_arena key_arena0 outer_fn:
                                                        Result::Ok key_alloc1:
                                                            let outer_key1 %SelfhostCanonicalTypeKeyId selfhost_canonical_type_key_arena_alloc_key_id &key_alloc1
                                                            let key_arena1 %SelfhostCanonicalTypeKeyArena selfhost_canonical_type_key_arena_alloc_into_arena key_alloc1
                                                            match selfhost_canonical_type_key_project_into_arena &type_arena key_arena1 inner_fn:
                                                                Result::Ok key_alloc2:
                                                                    let inner_key %SelfhostCanonicalTypeKeyId selfhost_canonical_type_key_arena_alloc_key_id &key_alloc2
                                                                    let key_arena2 %SelfhostCanonicalTypeKeyArena selfhost_canonical_type_key_arena_alloc_into_arena key_alloc2
                                                                    match selfhost_canonical_type_key_project_into_arena &type_arena key_arena2 outer_fn:
                                                                        Result::Ok key_alloc3:
                                                                            let outer_key2 %SelfhostCanonicalTypeKeyId selfhost_canonical_type_key_arena_alloc_key_id &key_alloc3
                                                                            let key_arena3 %SelfhostCanonicalTypeKeyArena selfhost_canonical_type_key_arena_alloc_into_arena key_alloc3
                                                                            let checks1 checks_push checks0 check selfhost_canonical_type_key_equal &key_arena3 outer_key1 outer_key2
                                                                            let checks2 checks_push checks1 check not selfhost_canonical_type_key_equal &key_arena3 outer_key1 inner_key
                                                                            let checks3 checks_push checks2 check_eq 11 selfhost_canonical_type_key_arena_node_len &key_arena3
                                                                            let checks4 checks_push checks3 check_eq 3 selfhost_canonical_type_key_arena_arg_len &key_arena3
                                                                            selfhost_canonical_type_key_arena_free key_arena3
                                                                            selfhost_type_arena_free type_arena
                                                                            let shown checks_print_report checks4
                                                                            checks_exit_code shown
                                                                        Result::Err _e:
                                                                            selfhost_type_arena_free type_arena
                                                                            let checks1 checks_push checks0 Result::Err "second outer function canonical key projection failed"
                                                                            let shown checks_print_report checks1
                                                                            checks_exit_code shown
                                                                Result::Err _e:
                                                                    selfhost_type_arena_free type_arena
                                                                    let checks1 checks_push checks0 Result::Err "inner function canonical key projection failed"
                                                                    let shown checks_print_report checks1
                                                                    checks_exit_code shown
                                                        Result::Err _e:
                                                            selfhost_type_arena_free type_arena
                                                            let checks1 checks_push checks0 Result::Err "first outer function canonical key projection failed"
                                                            let shown checks_print_report checks1
                                                            checks_exit_code shown
                                                Result::Err _e:
                                                    selfhost_type_arena_free type_arena
                                                    let checks1 checks_push checks0 Result::Err "canonical key arena allocation failed"
                                                    let shown checks_print_report checks1
                                                    checks_exit_code shown
                                        Result::Err _e:
                                            let checks1 checks_push checks0 Result::Err "outer function allocation failed"
                                            let shown checks_print_report checks1
                                            checks_exit_code shown
                                Result::Err _e:
                                    let checks1 checks_push checks0 Result::Err "inner function allocation failed"
                                    let shown checks_print_report checks1
                                    checks_exit_code shown
                        Result::Err _e:
                            let checks1 checks_push checks0 Result::Err "bool type allocation failed"
                            let shown checks_print_report checks1
                            checks_exit_code shown
                Result::Err _e:
                    let checks1 checks_push checks0 Result::Err "unit type allocation failed"
                    let shown checks_print_report checks1
                    checks_exit_code shown
        Result::Err _e:
            let checks1 checks_push checks0 Result::Err "type arena allocation failed"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## projects_type_parameters_by_binder_identity

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#target std
#indent 4

#import "core/math" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let checks0 checks_new
    match selfhost_type_arena_new:
        Result::Ok arena0:
            let t_binding %SelfhostTypeParameterBinding selfhost_type_parameter_binding_new_unchecked 0 0
            let e_binding %SelfhostTypeParameterBinding selfhost_type_parameter_binding_new_unchecked 0 1
            match selfhost_type_arena_add_type_parameter arena0 t_binding:
                Result::Ok alloc1:
                    let t_first %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc1
                    match selfhost_type_arena_add_type_parameter selfhost_type_arena_alloc_into_arena alloc1 t_binding:
                        Result::Ok alloc2:
                            let t_second %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc2
                            match selfhost_type_arena_add_type_parameter selfhost_type_arena_alloc_into_arena alloc2 e_binding:
                                Result::Ok alloc3:
                                    let e_type %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc3
                                    let type_arena %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc3
                                    match selfhost_canonical_type_key_arena_new:
                                        Result::Ok key_arena0:
                                            match selfhost_canonical_type_key_project_into_arena &type_arena key_arena0 t_first:
                                                Result::Ok key_alloc1:
                                                    let key_t_first %SelfhostCanonicalTypeKeyId selfhost_canonical_type_key_arena_alloc_key_id &key_alloc1
                                                    let key_arena1 %SelfhostCanonicalTypeKeyArena selfhost_canonical_type_key_arena_alloc_into_arena key_alloc1
                                                    match selfhost_canonical_type_key_project_into_arena &type_arena key_arena1 t_second:
                                                        Result::Ok key_alloc2:
                                                            let key_t_second %SelfhostCanonicalTypeKeyId selfhost_canonical_type_key_arena_alloc_key_id &key_alloc2
                                                            let key_arena2 %SelfhostCanonicalTypeKeyArena selfhost_canonical_type_key_arena_alloc_into_arena key_alloc2
                                                            match selfhost_canonical_type_key_project_into_arena &type_arena key_arena2 e_type:
                                                                Result::Ok key_alloc3:
                                                                    let key_e %SelfhostCanonicalTypeKeyId selfhost_canonical_type_key_arena_alloc_key_id &key_alloc3
                                                                    let key_arena3 %SelfhostCanonicalTypeKeyArena selfhost_canonical_type_key_arena_alloc_into_arena key_alloc3
                                                                    let checks1 checks_push checks0 check selfhost_canonical_type_key_equal &key_arena3 key_t_first key_t_second
                                                                    let checks2 checks_push checks1 check not selfhost_canonical_type_key_equal &key_arena3 key_t_first key_e
                                                                    let checks3 checks_push checks2 check_eq 3 selfhost_canonical_type_key_arena_node_len &key_arena3
                                                                    let checks4 checks_push checks3 check_eq 0 selfhost_canonical_type_key_arena_arg_len &key_arena3
                                                                    selfhost_canonical_type_key_arena_free key_arena3
                                                                    selfhost_type_arena_free type_arena
                                                                    let shown checks_print_report checks4
                                                                    checks_exit_code shown
                                                                Result::Err _e:
                                                                    selfhost_type_arena_free type_arena
                                                                    let checks1 checks_push checks0 Result::Err "E parameter canonical key projection failed"
                                                                    let shown checks_print_report checks1
                                                                    checks_exit_code shown
                                                        Result::Err _e:
                                                            selfhost_type_arena_free type_arena
                                                            let checks1 checks_push checks0 Result::Err "second T parameter canonical key projection failed"
                                                            let shown checks_print_report checks1
                                                            checks_exit_code shown
                                                Result::Err _e:
                                                    selfhost_type_arena_free type_arena
                                                    let checks1 checks_push checks0 Result::Err "first T parameter canonical key projection failed"
                                                    let shown checks_print_report checks1
                                                    checks_exit_code shown
                                        Result::Err _e:
                                            selfhost_type_arena_free type_arena
                                            let checks1 checks_push checks0 Result::Err "canonical key arena allocation failed"
                                            let shown checks_print_report checks1
                                            checks_exit_code shown
                                Result::Err _e:
                                    let checks1 checks_push checks0 Result::Err "E parameter allocation failed"
                                    let shown checks_print_report checks1
                                    checks_exit_code shown
                        Result::Err _e:
                            let checks1 checks_push checks0 Result::Err "second T parameter allocation failed"
                            let shown checks_print_report checks1
                            checks_exit_code shown
                Result::Err _e:
                    let checks1 checks_push checks0 Result::Err "first T parameter allocation failed"
                    let shown checks_print_report checks1
                    checks_exit_code shown
        Result::Err _e:
            let checks1 checks_push checks0 Result::Err "type arena allocation failed"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## 入れ子の型適用と関数型の引数列を射影と複製で維持する

`Box i32` と `Box (Box i32)` を区別する。さらに、`Pair` と関数型で第 2 引数だけが
`i32` と `Box i32` に分かれる組を比較する。別の表に複製したキーは、その表に直接射影したキーと一致する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn singleton %impure fn SelfhostTypeId Vec SelfhostTypeId \a:
    let empty %Vec SelfhostTypeId unwrap_ok v::new
    unwrap_ok v::push empty a

fn args %impure fn SelfhostTypeId impure fn SelfhostTypeId Vec SelfhostTypeId \a\b:
    unwrap_ok v::push singleton a b

fn main %impure fn void i32 \void:
    let integers unwrap_ok selfhost_type_arena_add_primitive unwrap_ok selfhost_type_arena_new SelfhostPrimitiveTypeKind::I32
    let number selfhost_type_arena_alloc_type_id &integers
    let booleans unwrap_ok selfhost_type_arena_add_primitive selfhost_type_arena_alloc_into_arena integers SelfhostPrimitiveTypeKind::Bool
    let flag selfhost_type_arena_alloc_type_id &booleans
    let box_type selfhost_named_type_id_new 21
    let pair_type selfhost_named_type_id_new 22
    let boxes unwrap_ok selfhost_type_arena_add_applied_named selfhost_type_arena_alloc_into_arena booleans box_type singleton number
    let boxed selfhost_type_arena_alloc_type_id &boxes
    let nested unwrap_ok selfhost_type_arena_add_applied_named selfhost_type_arena_alloc_into_arena boxes box_type singleton boxed
    let double_boxed selfhost_type_arena_alloc_type_id &nested
    let pairs unwrap_ok selfhost_type_arena_add_applied_named selfhost_type_arena_alloc_into_arena nested pair_type args flag boxed
    let pair selfhost_type_arena_alloc_type_id &pairs
    let flat_pairs unwrap_ok selfhost_type_arena_add_applied_named selfhost_type_arena_alloc_into_arena pairs pair_type args flag number
    let flat_pair selfhost_type_arena_alloc_type_id &flat_pairs
    let functions unwrap_ok selfhost_type_arena_add_function selfhost_type_arena_alloc_into_arena flat_pairs args flag boxed double_boxed
    let func selfhost_type_arena_alloc_type_id &functions
    let flat_functions unwrap_ok selfhost_type_arena_add_function selfhost_type_arena_alloc_into_arena functions args flag number double_boxed
    let flat_func selfhost_type_arena_alloc_type_id &flat_functions
    let types selfhost_type_arena_alloc_into_arena flat_functions

    let project_box unwrap_ok selfhost_canonical_type_key_project_from_arena &types boxed
    let box_key selfhost_canonical_type_key_arena_alloc_key_id &project_box
    let project_nested_box unwrap_ok selfhost_canonical_type_key_project_into_arena &types selfhost_canonical_type_key_arena_alloc_into_arena project_box double_boxed
    let nested_box_key selfhost_canonical_type_key_arena_alloc_key_id &project_nested_box
    let project_pair unwrap_ok selfhost_canonical_type_key_project_into_arena &types selfhost_canonical_type_key_arena_alloc_into_arena project_nested_box pair
    let pair_key selfhost_canonical_type_key_arena_alloc_key_id &project_pair
    let project_flat_pair unwrap_ok selfhost_canonical_type_key_project_into_arena &types selfhost_canonical_type_key_arena_alloc_into_arena project_pair flat_pair
    let flat_pair_key selfhost_canonical_type_key_arena_alloc_key_id &project_flat_pair
    let project_func unwrap_ok selfhost_canonical_type_key_project_into_arena &types selfhost_canonical_type_key_arena_alloc_into_arena project_flat_pair func
    let func_key selfhost_canonical_type_key_arena_alloc_key_id &project_func
    let project_flat_func unwrap_ok selfhost_canonical_type_key_project_into_arena &types selfhost_canonical_type_key_arena_alloc_into_arena project_func flat_func
    let flat_func_key selfhost_canonical_type_key_arena_alloc_key_id &project_flat_func
    let keys selfhost_canonical_type_key_arena_alloc_into_arena project_flat_func
    let direct_pair unwrap_ok selfhost_canonical_type_key_project_from_arena &types pair
    let direct_pair_key selfhost_canonical_type_key_arena_alloc_key_id &direct_pair
    let direct_func unwrap_ok selfhost_canonical_type_key_project_into_arena &types selfhost_canonical_type_key_arena_alloc_into_arena direct_pair func
    let direct_func_key selfhost_canonical_type_key_arena_alloc_key_id &direct_func
    selfhost_type_arena_free types
    let copy_pair unwrap_ok selfhost_canonical_type_key_copy_from_arena &keys selfhost_canonical_type_key_arena_alloc_into_arena direct_func pair_key
    let pair_copy selfhost_canonical_type_key_arena_alloc_key_id &copy_pair
    let copy_func unwrap_ok selfhost_canonical_type_key_copy_from_arena &keys selfhost_canonical_type_key_arena_alloc_into_arena copy_pair func_key
    let func_copy selfhost_canonical_type_key_arena_alloc_key_id &copy_func
    let copies selfhost_canonical_type_key_arena_alloc_into_arena copy_func
    let checks0 checks_new
    let checks1 checks_push checks0 check not selfhost_canonical_type_key_equal &keys box_key nested_box_key
    let checks2 checks_push checks1 check not selfhost_canonical_type_key_equal &keys pair_key flat_pair_key
    let checks3 checks_push checks2 check not selfhost_canonical_type_key_equal &keys func_key flat_func_key
    let checks4 checks_push checks3 check selfhost_canonical_type_key_equal &copies direct_pair_key pair_copy
    let checks5 checks_push checks4 check selfhost_canonical_type_key_equal &copies direct_func_key func_copy
    selfhost_canonical_type_key_arena_free keys
    selfhost_canonical_type_key_arena_free copies
    checks_exit_code checks_print_report checks5
```

## 未解決の推論変数、引数区間の不整合、複製元の欠落を検出する

型適用は 1 個以上の型引数を必要とする。区間の終端が桁あふれする場合と、表の範囲を超える場合を区別する。
必要な引数の一部だけが存在する場合も、その区間全体を拒否する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
```neplg2
#entry main
#target std
#indent 4

#import "core/traits/eq" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let fresh unwrap_ok selfhost_type_arena_add_fresh_inference_variable unwrap_ok selfhost_type_arena_new
    let variable selfhost_type_arena_alloc_type_id &fresh
    let variables selfhost_type_arena_alloc_into_arena fresh
    let unresolved:
        match selfhost_canonical_type_key_project_from_arena &variables variable:
            Result::Ok alloc:
                selfhost_canonical_type_key_arena_free selfhost_canonical_type_key_arena_alloc_into_arena alloc
                false
            Result::Err error:
                match error.kind:
                    SelfhostCanonicalTypeKeyProjectErrorKind::InferenceVariableUnresolved:
                        eq variable error.type_id
                    _: false
    let integers unwrap_ok selfhost_type_arena_add_primitive variables SelfhostPrimitiveTypeKind::I32
    let number selfhost_type_arena_alloc_type_id &integers
    let empty %Vec SelfhostTypeId unwrap_ok v::new
    let args unwrap_ok v::push empty number
    let applied unwrap_ok selfhost_type_arena_add_applied_named selfhost_type_arena_alloc_into_arena integers (selfhost_named_type_id_new 21) args
    let boxed selfhost_type_arena_alloc_type_id &applied
    let types selfhost_type_arena_alloc_into_arena applied
    let projected unwrap_ok selfhost_canonical_type_key_project_from_arena &types boxed
    let keys selfhost_canonical_type_key_arena_alloc_into_arena projected
    selfhost_type_arena_free types
    let absent selfhost_canonical_type_key_id_new selfhost_canonical_type_key_arena_node_len &keys
    let target unwrap_ok selfhost_canonical_type_key_arena_new
    let missing:
        match selfhost_canonical_type_key_copy_from_arena &keys target absent:
            Result::Ok alloc:
                selfhost_canonical_type_key_arena_free selfhost_canonical_type_key_arena_alloc_into_arena alloc
                false
            Result::Err kind:
                selfhost_canonical_type_key_copy_error_kind_eq kind SelfhostCanonicalTypeKeyCopyErrorKind::MissingSourceNode
    let zero selfhost_canonical_type_key_arg_range_new_unchecked 0 0
    let overflow selfhost_canonical_type_key_arg_range_new_unchecked 1 2147483647
    let truncated selfhost_canonical_type_key_arg_range_new_unchecked 0 2
    let checks0 checks_new
    let checks1 checks_push checks0 check unresolved
    let checks2 checks_push checks1 check not selfhost_canonical_type_key_arg_range_is_nonempty_valid zero
    let checks3 checks_push checks2 check not selfhost_canonical_type_key_arg_range_is_valid overflow
    let checks4 checks_push checks3 check is_none selfhost_canonical_type_key_arena_arg &keys truncated 0
    let checks5 checks_push checks4 check missing
    selfhost_canonical_type_key_arena_free keys
    checks_exit_code checks_print_report checks5
```

## 型キーへの変換に失敗した理由と対象の型を比較する

型レコードの欠落と未解決の推論変数を区別する。同じエラーでも、原因となった型 ID が異なる場合は不一致とする。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4

#import "core/math" as *
#import "core/traits/eq" as *
#import "neplg2/core/ty/ty/id" as *
#import "neplg2/core/ty/ty/key" as *

fn main %fn void i32 \void:
    let missing SelfhostCanonicalTypeKeyProjectErrorKind::MissingTypeRecord
    let unresolved SelfhostCanonicalTypeKeyProjectErrorKind::InferenceVariableUnresolved
    let a SelfhostCanonicalTypeKeyProjectError missing selfhost_type_id_new 5
    let b SelfhostCanonicalTypeKeyProjectError missing selfhost_type_id_new 5
    let c SelfhostCanonicalTypeKeyProjectError unresolved selfhost_type_id_new 5
    let d SelfhostCanonicalTypeKeyProjectError missing selfhost_type_id_new 6
    if and eq a b not or eq a c eq a d 0 1
```

## 参照型の等価判定と型パラメータの置換

参照先を置換した型は同じ可変性と参照先を持つ型に一致する。型の表と正規化したキーの双方で可変性を区別し、キーを別の表に複製しても区別を保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude

#import "core/math" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *

fn main %impure fn void i32 \void:
    let binding SelfhostTypeParameterBinding 0 0
    let arena unwrap_ok selfhost_type_arena_new
    let parameter unwrap_ok selfhost_type_arena_add_type_parameter arena binding
    let parameter_id selfhost_type_arena_alloc_type_id &parameter
    let pattern unwrap_ok selfhost_type_arena_add_reference (selfhost_type_arena_alloc_into_arena parameter) parameter_id true
    let pattern_id selfhost_type_arena_alloc_type_id &pattern
    let value unwrap_ok selfhost_type_arena_add_primitive (selfhost_type_arena_alloc_into_arena pattern) SelfhostPrimitiveTypeKind::I32
    let value_id selfhost_type_arena_alloc_type_id &value
    let shared unwrap_ok selfhost_type_arena_add_reference (selfhost_type_arena_alloc_into_arena value) value_id false
    let shared_id selfhost_type_arena_alloc_type_id &shared
    let exclusive unwrap_ok selfhost_type_arena_add_reference (selfhost_type_arena_alloc_into_arena shared) value_id true
    let exclusive_id selfhost_type_arena_alloc_type_id &exclusive
    let empty unwrap_ok selfhost_type_substitution_binding_table_new
    let bindings unwrap_ok selfhost_type_substitution_binding_table_push empty (SelfhostTypeSubstitutionBindingRecord binding value_id)
    let result unwrap_ok selfhost_type_substitution_result (selfhost_type_arena_alloc_into_arena exclusive) &bindings pattern_id
    selfhost_type_substitution_binding_table_free bindings
    let output selfhost_type_substitution_result_into_output result
    let applied output.output_type_id
    let types into_arena output
    let same selfhost_type_arena_types_equal &types applied exclusive_id
    let different not selfhost_type_arena_types_equal &types applied shared_id
    let a unwrap_ok selfhost_canonical_type_key_project_from_arena &types applied
    let a_key selfhost_canonical_type_key_arena_alloc_key_id &a
    let a_keys selfhost_canonical_type_key_arena_alloc_into_arena a
    let b unwrap_ok selfhost_canonical_type_key_project_from_arena &types exclusive_id
    let b_key selfhost_canonical_type_key_arena_alloc_key_id &b
    let b_keys selfhost_canonical_type_key_arena_alloc_into_arena b
    let c unwrap_ok selfhost_canonical_type_key_project_into_arena &types b_keys shared_id
    let c_key selfhost_canonical_type_key_arena_alloc_key_id &c
    let c_keys selfhost_canonical_type_key_arena_alloc_into_arena c
    let copy unwrap_ok selfhost_canonical_type_key_copy_from_arena &a_keys c_keys a_key
    let copy_key selfhost_canonical_type_key_arena_alloc_key_id &copy
    let copy_keys selfhost_canonical_type_key_arena_alloc_into_arena copy
    let equal selfhost_canonical_type_key_equal &copy_keys copy_key b_key
    let distinct not selfhost_canonical_type_key_equal &copy_keys copy_key c_key
    selfhost_canonical_type_key_arena_free copy_keys
    selfhost_canonical_type_key_arena_free a_keys
    selfhost_type_arena_free types
    if (and (and same different) (and equal distinct)) 0 1
```
