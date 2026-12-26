# NEPLg2 self-host type arena

## stores_primitive_types_with_stable_ids

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
    ##: [8] ok
    ##: [9] ok
    ##: [10] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn check_kind %impure fn TestReport impure fn Option SelfhostTypeKind impure fn SelfhostTypeKind TestReport \checks\actual\expected:
    match actual:
        Option::Some kind:
            checks_push checks check selfhost_type_kind_eq kind expected
        Option::None:
            checks_push checks Result::Err "type kind was absent"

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
                            match selfhost_type_arena_add_primitive selfhost_type_arena_alloc_into_arena alloc2 SelfhostPrimitiveTypeKind::F32:
                                Result::Ok alloc3:
                                    let f32_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc3
                                    match selfhost_type_arena_add_primitive selfhost_type_arena_alloc_into_arena alloc3 SelfhostPrimitiveTypeKind::F64:
                                        Result::Ok alloc4:
                                            let f64_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc4
                                            match selfhost_type_arena_add_primitive selfhost_type_arena_alloc_into_arena alloc4 SelfhostPrimitiveTypeKind::Never:
                                                Result::Ok alloc5:
                                                    let never_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc5
                                                    let arena5 %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc5
                                                    let checks1 checks_push checks0 check_eq_i32 0 selfhost_type_id_index unit_id
                                                    let checks2 checks_push checks1 check_eq_i32 1 selfhost_type_id_index bool_id
                                                    let checks3 checks_push checks2 check_eq_i32 2 selfhost_type_id_index f32_id
                                                    let checks4 checks_push checks3 check_eq_i32 3 selfhost_type_id_index f64_id
                                                    let checks5 checks_push checks4 check_eq_i32 4 selfhost_type_id_index never_id
                                                    let checks6 checks_push checks5 check_eq_i32 5 selfhost_type_arena_len &arena5
                                                    let checks7 check_kind checks6 (selfhost_type_arena_get_kind &arena5 unit_id) SelfhostTypeKind::Unit
                                                    let checks8 check_kind checks7 (selfhost_type_arena_get_kind &arena5 bool_id) SelfhostTypeKind::Bool
                                                    let checks9 check_kind checks8 (selfhost_type_arena_get_kind &arena5 f32_id) SelfhostTypeKind::F32
                                                    let checks10 check_kind checks9 (selfhost_type_arena_get_kind &arena5 f64_id) SelfhostTypeKind::F64
                                                    let checks11 check_kind checks10 (selfhost_type_arena_get_kind &arena5 never_id) SelfhostTypeKind::Never
                                                    selfhost_type_arena_free arena5
                                                    let shown checks_print_report checks11
                                                    checks_exit_code shown
                                                Result::Err _e:
                                                    let checks1 checks_push checks0 Result::Err "never type allocation failed"
                                                    let shown checks_print_report checks1
                                                    checks_exit_code shown
                                        Result::Err _e:
                                            let checks1 checks_push checks0 Result::Err "f64 type allocation failed"
                                            let shown checks_print_report checks1
                                            checks_exit_code shown
                                Result::Err _e:
                                    let checks1 checks_push checks0 Result::Err "f32 type allocation failed"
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

## stores_function_type_arguments_and_result

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
```neplg2
#entry main
#target std
#indent 4

#import "core/traits/eq" as *
#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn check_type_id %impure fn TestReport impure fn Option SelfhostTypeId impure fn SelfhostTypeId TestReport \checks\actual\expected:
    match actual:
        Option::Some type_id:
            checks_push checks check eq type_id expected
        Option::None:
            checks_push checks Result::Err "type id was absent"

fn check_i32_option %impure fn TestReport impure fn Option i32 impure fn i32 TestReport \checks\actual\expected:
    match actual:
        Option::Some value:
            checks_push checks check_eq_i32 expected value
        Option::None:
            checks_push checks Result::Err "i32 option was absent"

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
                            let params_result %Result Vec SelfhostTypeId StdErrorKind new
                            match params_result:
                                Result::Ok params0:
                                    match push params0 i32_id:
                                        Result::Ok params1:
                                            match push params1 bool_id:
                                                Result::Ok params2:
                                                    match selfhost_type_arena_add_function selfhost_type_arena_alloc_into_arena alloc2 params2 bool_id:
                                                        Result::Ok alloc3:
                                                            let fn_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc3
                                                            let arena3 %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc3
                                                            let checks1 checks_push checks0 check_eq_i32 3 selfhost_type_arena_len &arena3
                                                            let checks2 checks_push checks1 check_eq_i32 2 selfhost_type_arena_function_arg_len &arena3
                                                            let checks3 check_i32_option checks2 (selfhost_type_arena_function_arg_count &arena3 fn_id) 2
                                                            let checks4 check_type_id checks3 (selfhost_type_arena_function_arg &arena3 fn_id 0) i32_id
                                                            let checks5 check_type_id checks4 (selfhost_type_arena_function_arg &arena3 fn_id 1) bool_id
                                                            let checks6 check_type_id checks5 (selfhost_type_arena_function_result &arena3 fn_id) bool_id
                                                            selfhost_type_arena_free arena3
                                                            let shown checks_print_report checks6
                                                            checks_exit_code shown
                                                        Result::Err _e:
                                                            let checks1 checks_push checks0 Result::Err "function type allocation failed"
                                                            let shown checks_print_report checks1
                                                            checks_exit_code shown
                                                Result::Err _e:
                                                    let returned %Vec SelfhostTypeId vec_push_error_vec _e
                                                    free returned
                                                    selfhost_type_arena_free selfhost_type_arena_alloc_into_arena alloc2
                                                    let checks1 checks_push checks0 Result::Err "second param push failed"
                                                    let shown checks_print_report checks1
                                                    checks_exit_code shown
                                        Result::Err _e:
                                            let returned %Vec SelfhostTypeId vec_push_error_vec _e
                                            free returned
                                            selfhost_type_arena_free selfhost_type_arena_alloc_into_arena alloc2
                                            let checks1 checks_push checks0 Result::Err "first param push failed"
                                            let shown checks_print_report checks1
                                            checks_exit_code shown
                                Result::Err _e:
                                    selfhost_type_arena_free selfhost_type_arena_alloc_into_arena alloc2
                                    let checks1 checks_push checks0 Result::Err "param vector allocation failed"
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

## returns_none_for_invalid_and_non_function_access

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
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let checks0 checks_new
    match selfhost_type_arena_new:
        Result::Ok arena0:
            match selfhost_type_arena_add_primitive arena0 SelfhostPrimitiveTypeKind::Bool:
                Result::Ok alloc1:
                    let bool_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc1
                    let arena1 %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc1
                    let invalid_id %SelfhostTypeId selfhost_type_id_new -1
                    let checks1 checks_push checks0 check is_none selfhost_type_arena_get_record &arena1 invalid_id
                    let checks2 checks_push checks1 check is_none selfhost_type_arena_function_arg_count &arena1 bool_id
                    let checks3 checks_push checks2 check is_none selfhost_type_arena_function_arg &arena1 bool_id 0
                    let checks4 checks_push checks3 check is_none selfhost_type_arena_function_result &arena1 invalid_id
                    selfhost_type_arena_free arena1
                    let shown checks_print_report checks4
                    checks_exit_code shown
                Result::Err _e:
                    let checks1 checks_push checks0 Result::Err "bool type allocation failed"
                    let shown checks_print_report checks1
                    checks_exit_code shown
        Result::Err _e:
            let checks1 checks_push checks0 Result::Err "type arena allocation failed"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## compares_function_type_shapes_structurally

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok]
    ##: [0] ok
    ##: [1] ok
```neplg2
#entry main
#target std
#indent 4

#import "core/traits/eq" as *
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *
#import "core/math" as *

fn add_one_arg_function %impure fn SelfhostTypeArena impure fn SelfhostTypeId impure fn SelfhostTypeId Result SelfhostTypeArenaAlloc StdErrorKind \arena\arg_id\result_id:
    let params_result %Result Vec SelfhostTypeId StdErrorKind new
    match params_result:
        Result::Ok params0:
            match push params0 arg_id:
                Result::Ok params1:
                    selfhost_type_arena_add_function arena params1 result_id
                Result::Err e:
                    let error %StdErrorKind vec_push_error_kind &e
                    let returned %Vec SelfhostTypeId vec_push_error_vec e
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
                            match add_one_arg_function selfhost_type_arena_alloc_into_arena alloc2 i32_id bool_id:
                                Result::Ok alloc3:
                                    let fn1_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc3
                                    match add_one_arg_function selfhost_type_arena_alloc_into_arena alloc3 i32_id bool_id:
                                        Result::Ok alloc4:
                                            let fn2_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc4
                                            let arena4 %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc4
                                            let checks1 checks_push checks0 check not eq fn1_id fn2_id
                                            let checks2 checks_push checks1 check selfhost_type_arena_types_equal &arena4 fn1_id fn2_id
                                            selfhost_type_arena_free arena4
                                            let shown checks_print_report checks2
                                            checks_exit_code shown
                                        Result::Err _e:
                                            let checks1 checks_push checks0 Result::Err "second function allocation failed"
                                            let shown checks_print_report checks1
                                            checks_exit_code shown
                                Result::Err _e:
                                    let checks1 checks_push checks0 Result::Err "first function allocation failed"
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

## stores_named_type_identity_and_compares_by_identity

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
```neplg2
#entry main
#target std
#indent 4

#import "core/traits/eq" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn check_type_kind_option %fn &SelfhostTypeArena fn SelfhostTypeId fn SelfhostTypeKind Result unit str \arena\type_id\expected:
    match selfhost_type_arena_get_kind arena type_id:
        Option::Some actual:
            if selfhost_type_kind_eq actual expected Result::Ok unit Result::Err "type kind mismatch"
        Option::None:
            Result::Err "type kind missing"

fn check_named_id %fn &SelfhostTypeArena fn SelfhostTypeId fn SelfhostNamedTypeId Result unit str \arena\type_id\expected:
    match selfhost_type_arena_named_id arena type_id:
        Option::Some actual:
            if eq actual expected Result::Ok unit Result::Err "named id mismatch"
        Option::None:
            Result::Err "named id missing"

fn main %impure fn void i32 \void:
    let checks0 checks_new
    match selfhost_type_arena_new:
        Result::Ok arena0:
            let foo_id %SelfhostNamedTypeId selfhost_named_type_id_new 0
            let bar_id %SelfhostNamedTypeId selfhost_named_type_id_new 1
            match selfhost_type_arena_add_named arena0 foo_id:
                Result::Ok alloc1:
                    let first_foo %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc1
                    match selfhost_type_arena_add_named selfhost_type_arena_alloc_into_arena alloc1 foo_id:
                        Result::Ok alloc2:
                            let second_foo %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc2
                            match selfhost_type_arena_add_named selfhost_type_arena_alloc_into_arena alloc2 bar_id:
                                Result::Ok alloc3:
                                    let bar %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc3
                                    let arena3 %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc3
                                    let checks1 checks_push checks0 check_type_kind_option &arena3 first_foo SelfhostTypeKind::Named
                                    let checks2 checks_push checks1 check_named_id &arena3 first_foo foo_id
                                    let checks3 checks_push checks2 check selfhost_type_arena_types_equal &arena3 first_foo second_foo
                                    let checks4 checks_push checks3 check not selfhost_type_arena_types_equal &arena3 first_foo bar
                                    let checks5 checks_push checks4 check is_none selfhost_type_arena_function_arg_count &arena3 first_foo
                                    let checks6 checks_push checks5 check_eq_i32 3 selfhost_type_arena_len &arena3
                                    selfhost_type_arena_free arena3
                                    let shown checks_print_report checks6
                                    checks_exit_code shown
                                Result::Err _e:
                                    let checks1 checks_push checks0 Result::Err "bar allocation failed"
                                    let shown checks_print_report checks1
                                    checks_exit_code shown
                        Result::Err _e:
                            let checks1 checks_push checks0 Result::Err "second Foo allocation failed"
                            let shown checks_print_report checks1
                            checks_exit_code shown
                Result::Err _e:
                    let checks1 checks_push checks0 Result::Err "first Foo allocation failed"
                    let shown checks_print_report checks1
                    checks_exit_code shown
        Result::Err _e:
            let checks1 checks_push checks0 Result::Err "type arena allocation failed"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## stores_applied_named_type_arguments_and_compares_structurally

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
    ##: [8] ok
    ##: [9] ok
```neplg2
#entry main
#target std
#indent 4

#import "core/traits/eq" as *
#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn check_type_kind_option %fn &SelfhostTypeArena fn SelfhostTypeId fn SelfhostTypeKind Result unit str \arena\type_id\expected:
    match selfhost_type_arena_get_kind arena type_id:
        Option::Some actual:
            if selfhost_type_kind_eq actual expected Result::Ok unit Result::Err "type kind mismatch"
        Option::None:
            Result::Err "type kind missing"

fn check_type_id_option %fn Option SelfhostTypeId fn SelfhostTypeId Result unit str \actual\expected:
    match actual:
        Option::Some type_id:
            if eq type_id expected Result::Ok unit Result::Err "type id mismatch"
        Option::None:
            Result::Err "type id missing"

fn check_named_id_option %fn Option SelfhostNamedTypeId fn SelfhostNamedTypeId Result unit str \actual\expected:
    match actual:
        Option::Some nominal_id:
            if eq nominal_id expected Result::Ok unit Result::Err "named id mismatch"
        Option::None:
            Result::Err "named id missing"

fn check_i32_option %fn Option i32 fn i32 Result unit str \actual\expected:
    match actual:
        Option::Some value:
            if eq value expected Result::Ok unit Result::Err "i32 option mismatch"
        Option::None:
            Result::Err "i32 option missing"

fn add_single_arg_applied %impure fn SelfhostTypeArena impure fn SelfhostNamedTypeId impure fn SelfhostTypeId Result SelfhostTypeArenaAlloc StdErrorKind \arena\nominal_id\arg:
    let params_result %Result Vec SelfhostTypeId StdErrorKind new
    match params_result:
        Result::Ok params0:
            match push params0 arg:
                Result::Ok params1:
                    selfhost_type_arena_add_applied_named arena nominal_id params1
                Result::Err e:
                    let error %StdErrorKind vec_push_error_kind &e
                    let returned %Vec SelfhostTypeId vec_push_error_vec e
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
                            let box_id %SelfhostNamedTypeId selfhost_named_type_id_new 0
                            match add_single_arg_applied selfhost_type_arena_alloc_into_arena alloc2 box_id i32_id:
                                Result::Ok alloc3:
                                    let box_i32_a %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc3
                                    match add_single_arg_applied selfhost_type_arena_alloc_into_arena alloc3 box_id i32_id:
                                        Result::Ok alloc4:
                                            let box_i32_b %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc4
                                            match add_single_arg_applied selfhost_type_arena_alloc_into_arena alloc4 box_id bool_id:
                                                Result::Ok alloc5:
                                                    let box_bool %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc5
                                                    let arena5 %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc5
                                                    let checks1 checks_push checks0 check_type_kind_option &arena5 box_i32_a SelfhostTypeKind::Named
                                                    let checks2 checks_push checks1 check_named_id_option (selfhost_type_arena_applied_constructor_id &arena5 box_i32_a) box_id
                                                    let checks3 checks_push checks2 check_i32_option (selfhost_type_arena_applied_arg_count &arena5 box_i32_a) 1
                                                    let checks4 checks_push checks3 check_type_id_option (selfhost_type_arena_applied_arg &arena5 box_i32_a 0) i32_id
                                                    let checks5 checks_push checks4 check is_none selfhost_type_arena_named_id &arena5 box_i32_a
                                                    let checks6 checks_push checks5 check is_none selfhost_type_arena_function_arg_count &arena5 box_i32_a
                                                    let checks7 checks_push checks6 check selfhost_type_arena_types_equal &arena5 box_i32_a box_i32_b
                                                    let checks8 checks_push checks7 check not selfhost_type_arena_types_equal &arena5 box_i32_a box_bool
                                                    let checks9 checks_push checks8 check_eq_i32 3 selfhost_type_arena_type_arg_len &arena5
                                                    let checks10 checks_push checks9 check_eq_i32 5 selfhost_type_arena_len &arena5
                                                    selfhost_type_arena_free arena5
                                                    let shown checks_print_report checks10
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

## stores_type_parameter_binding_and_compares_by_binder_slot

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
```neplg2
#entry main
#target std
#indent 4

#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn check_type_kind_option %fn &SelfhostTypeArena fn SelfhostTypeId fn SelfhostTypeKind Result unit str \arena\type_id\expected:
    match selfhost_type_arena_get_kind arena type_id:
        Option::Some actual:
            if selfhost_type_kind_eq actual expected Result::Ok unit Result::Err "type kind mismatch"
        Option::None:
            Result::Err "type kind missing"

fn check_binding_option %fn Option SelfhostTypeParameterBinding fn SelfhostTypeParameterBinding Result unit str \actual\expected:
    match actual:
        Option::Some binding:
            if same_binding binding expected Result::Ok unit Result::Err "parameter binding mismatch"
        Option::None:
            Result::Err "parameter binding missing"

fn check_invalid_parameter_rejected %impure fn TestReport TestReport \checks:
    match selfhost_type_arena_new:
        Result::Ok arena:
            let invalid_binding %SelfhostTypeParameterBinding selfhost_type_parameter_binding_new_unchecked 0 -1
            match selfhost_type_arena_add_type_parameter arena invalid_binding:
                Result::Ok allocated:
                    selfhost_type_arena_free selfhost_type_arena_alloc_into_arena allocated
                    checks_push checks Result::Err "invalid parameter binding was accepted"
                Result::Err _e:
                    checks_push checks Result::Ok unit
        Result::Err _e:
            checks_push checks Result::Err "invalid arena allocation failed"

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
                                    let arena3 %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc3
                                    let checks1 checks_push checks0 check_type_kind_option &arena3 t_first SelfhostTypeKind::Parameter
                                    let checks2 checks_push checks1 check_binding_option (selfhost_type_arena_type_parameter_binding &arena3 t_first) t_binding
                                    let checks3 checks_push checks2 check selfhost_type_arena_types_equal &arena3 t_first t_second
                                    let checks4 checks_push checks3 check not selfhost_type_arena_types_equal &arena3 t_first e_type
                                    let checks5 checks_push checks4 check is_none selfhost_type_arena_named_id &arena3 t_first
                                    let checks6 checks_push checks5 check is_none selfhost_type_arena_function_arg_count &arena3 t_first
                                    let checks7 checks_push checks6 check_eq_i32 3 selfhost_type_arena_len &arena3
                                    selfhost_type_arena_free arena3
                                    let checks8 check_invalid_parameter_rejected checks7
                                    let shown checks_print_report checks8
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

## rejects_mismatched_function_type_shapes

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
#import "core/result" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *
#import "core/math" as *

fn add_one_arg_function %impure fn SelfhostTypeArena impure fn SelfhostTypeId impure fn SelfhostTypeId Result SelfhostTypeArenaAlloc StdErrorKind \arena\arg_id\result_id:
    let params_result %Result Vec SelfhostTypeId StdErrorKind new
    match params_result:
        Result::Ok params0:
            match push params0 arg_id:
                Result::Ok params1:
                    selfhost_type_arena_add_function arena params1 result_id
                Result::Err e:
                    let error %StdErrorKind vec_push_error_kind &e
                    let returned %Vec SelfhostTypeId vec_push_error_vec e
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
            match selfhost_type_arena_add_primitive arena0 SelfhostPrimitiveTypeKind::I32:
                Result::Ok alloc1:
                    let i32_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc1
                    match selfhost_type_arena_add_primitive selfhost_type_arena_alloc_into_arena alloc1 SelfhostPrimitiveTypeKind::Bool:
                        Result::Ok alloc2:
                            let bool_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc2
                            match add_one_arg_function selfhost_type_arena_alloc_into_arena alloc2 i32_id bool_id:
                                Result::Ok alloc3:
                                    let fn1_id %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc3
                                    match add_one_arg_function selfhost_type_arena_alloc_into_arena alloc3 bool_id bool_id:
                                        Result::Ok alloc4:
                                            let fn_arg_mismatch %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc4
                                            match add_one_arg_function selfhost_type_arena_alloc_into_arena alloc4 i32_id i32_id:
                                                Result::Ok alloc5:
                                                    let fn_result_mismatch %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc5
                                                    match add_zero_arg_function selfhost_type_arena_alloc_into_arena alloc5 bool_id:
                                                        Result::Ok alloc6:
                                                            let fn_arity_mismatch %SelfhostTypeId selfhost_type_arena_alloc_type_id &alloc6
                                                            let arena6 %SelfhostTypeArena selfhost_type_arena_alloc_into_arena alloc6
                                                            let invalid_id %SelfhostTypeId selfhost_type_id_new -1
                                                            let checks1 checks_push checks0 check not selfhost_type_arena_types_equal &arena6 fn1_id fn_arg_mismatch
                                                            let checks2 checks_push checks1 check not selfhost_type_arena_types_equal &arena6 fn1_id fn_result_mismatch
                                                            let checks3 checks_push checks2 check not selfhost_type_arena_types_equal &arena6 fn1_id fn_arity_mismatch
                                                            let checks4 checks_push checks3 check not selfhost_type_arena_types_equal &arena6 invalid_id invalid_id
                                                            selfhost_type_arena_free arena6
                                                            let shown checks_print_report checks4
                                                            checks_exit_code shown
                                                        Result::Err _e:
                                                            let checks1 checks_push checks0 Result::Err "arity mismatch function allocation failed"
                                                            let shown checks_print_report checks1
                                                            checks_exit_code shown
                                                Result::Err _e:
                                                    let checks1 checks_push checks0 Result::Err "result mismatch function allocation failed"
                                                    let shown checks_print_report checks1
                                                    checks_exit_code shown
                                        Result::Err _e:
                                            let checks1 checks_push checks0 Result::Err "arg mismatch function allocation failed"
                                            let shown checks_print_report checks1
                                            checks_exit_code shown
                                Result::Err _e:
                                    let checks1 checks_push checks0 Result::Err "base function allocation failed"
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

## 識別子の等値性と有効な束縛の照合

`eq` は識別子の値を比較する。`same_binding` は同じ型の表に属する二つの識別子が有効な束縛を指す場合に真を返す。

neplg2:test
```neplg2
#entry main
#target core
#indent 4
#import "core/math" as *
#import "core/traits/eq" as *
#import "neplg2/core/ty/ty/id" as *

fn main %fn void i32 \void:
    let invalid sub 0 1
    let ty selfhost_type_id_new 1
    let named selfhost_named_type_id_new 1
    let same_indices and (eq ty (selfhost_type_id_new 1)) (eq named (selfhost_named_type_id_new 1))
    let other_indices and (ne ty (selfhost_type_id_new 2)) (ne named (selfhost_named_type_id_new 2))
    let variable selfhost_inference_variable_id_new_unchecked 0
    let bad_var selfhost_inference_variable_id_new_unchecked invalid
    let valid_var and (same_binding variable variable) (not same_binding variable bad_var)
    let invalid_var and (eq bad_var bad_var) (not same_binding bad_var bad_var)
    let slot selfhost_type_parameter_binding_new_unchecked 0 1
    let outer selfhost_type_parameter_binding_new_unchecked 1 1
    let adjacent selfhost_type_parameter_binding_new_unchecked 0 2
    let valid_slot and (same_binding slot slot) (and (not same_binding slot outer) (not same_binding slot adjacent))
    let bad_depth selfhost_type_parameter_binding_new_unchecked invalid 1
    let bad_index selfhost_type_parameter_binding_new_unchecked 0 invalid
    let invalid_depth and (eq bad_depth bad_depth) (not same_binding bad_depth bad_depth)
    let invalid_slot and (eq bad_index bad_index) (not same_binding bad_index bad_index)
    if and and same_indices other_indices and and valid_var invalid_var and valid_slot and invalid_depth invalid_slot 0 1
```
