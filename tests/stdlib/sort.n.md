# sort.nepl のテスト

## sort_quick_i32_basic

neplg2:test
ret: 1234
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/math" as *
#import "core/result" as *
#import "core/option" as *

fn make_vec4 %impure fn void Vec i32 \void:
    let mut v %Vec i32 unwrap_ok new;
    set v unwrap_ok push v 4;
    set v unwrap_ok push v 1;
    set v unwrap_ok push v 3;
    set v unwrap_ok push v 2;
    v

fn main %impure fn void i32 \void:
    let v %Vec i32 make_vec4;
    match sort_quick &v:
        Result::Ok _:
            let n len &v
            let a unwrap get &v 0
            let b unwrap get &v 1
            let c unwrap get &v 2
            let d unwrap get &v 3
            free v
            if eq n 4 (add (mul a 1000) (add (mul b 100) (add (mul c 10) d))) 0
        Result::Err _:
            free v
            0
```

## sort_in_place_requires_impure_context

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/result" as *

fn pure_sort %fn &Vec i32 Result unit StdErrorKind \v:
    sort v

fn main %fn void i32 \void:
    0
```

## sort_merge_i32_basic

neplg2:test
ret: 1234
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/math" as *
#import "core/result" as *
#import "core/option" as *

fn make_vec4 %impure fn void Vec i32 \void:
    let mut v %Vec i32 unwrap_ok new;
    set v unwrap_ok push v 4;
    set v unwrap_ok push v 1;
    set v unwrap_ok push v 3;
    set v unwrap_ok push v 2;
    v

fn main %impure fn void i32 \void:
    let v %Vec i32 make_vec4;
    match sort_merge &v:
        Result::Ok _:
            let n len &v
            let a unwrap get &v 0
            let b unwrap get &v 1
            let c unwrap get &v 2
            let d unwrap get &v 3
            free v
            if eq n 4 (add (mul a 1000) (add (mul b 100) (add (mul c 10) d))) 0
        Result::Err _:
            free v
            0
```

## sort_quick_owned_i32_sorted_values

neplg2:test
ret: 1334
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/mem" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *

fn make_vec4 %impure fn void Vec i32 \void:
    let mut v %Vec i32 unwrap_ok new;
    set v unwrap_ok push v 4;
    set v unwrap_ok push v 1;
    set v unwrap_ok push v 3;
    set v unwrap_ok push v 2;
    v

fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok sort_quick make_vec4;
    let n %i32 len &v;
    let bn %bool eq n 4;
    let b0 %bool match get &v 0:
        Option::Some x:
            eq x 1
        Option::None:
            false
    let b1 %bool match get &v 1:
        Option::Some x:
            eq x 2
        Option::None:
            false
    let b2 %bool match get &v 2:
        Option::Some x:
            eq x 3
        Option::None:
            false
    let b3 %bool match get &v 3:
        Option::Some x:
            eq x 4
        Option::None:
            false
    let ok %bool and bn and b0 and b1 and b2 b3;
    free v;
    if ok 1334 0
```

## sort_quick_owned_len0_noop

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok sort_quick v0;
    let n %i32 len &v1;
    free v1;
    n
```

## sort_quick_owned_len1_noop

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok push v0 42;
    let v2 %Vec i32 unwrap_ok sort_quick v1;
    let n %i32 len &v2;
    free v2;
    n
```

## sort_quick_owned_vec_is_reusable_after_sort

neplg2:test
ret: 3
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok push v0 4;
    let v2 %Vec i32 unwrap_ok push v1 1;
    let v3 %Vec i32 unwrap_ok sort_quick v2;
    let v4 %Vec i32 unwrap_ok push v3 5;
    let n %i32 len &v4;
    free v4;
    n
```

## sort_heap_i32_basic

neplg2:test
ret: 1234
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/math" as *
#import "core/result" as *
#import "core/option" as *

fn make_vec4 %impure fn void Vec i32 \void:
    let mut v %Vec i32 unwrap_ok new;
    set v unwrap_ok push v 4;
    set v unwrap_ok push v 1;
    set v unwrap_ok push v 3;
    set v unwrap_ok push v 2;
    v

fn main %impure fn void i32 \void:
    let v %Vec i32 make_vec4;
    match sort_heap &v:
        Result::Ok _:
            let n len &v
            let a unwrap get &v 0
            let b unwrap get &v 1
            let c unwrap get &v 2
            let d unwrap get &v 3
            free v
            if eq n 4 (add (mul a 1000) (add (mul b 100) (add (mul c 10) d))) 0
        Result::Err _:
            free v
            0
```

## sort_heap_owned_i32_sorted_values

neplg2:test
ret: 1434
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/mem" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *

fn make_vec4 %impure fn void Vec i32 \void:
    let mut v %Vec i32 unwrap_ok new;
    set v unwrap_ok push v 4;
    set v unwrap_ok push v 1;
    set v unwrap_ok push v 3;
    set v unwrap_ok push v 2;
    v

fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok sort_heap make_vec4;
    let n %i32 len &v;
    let bn %bool eq n 4;
    let b0 %bool match get &v 0:
        Option::Some x:
            eq x 1
        Option::None:
            false
    let b1 %bool match get &v 1:
        Option::Some x:
            eq x 2
        Option::None:
            false
    let b2 %bool match get &v 2:
        Option::Some x:
            eq x 3
        Option::None:
            false
    let b3 %bool match get &v 3:
        Option::Some x:
            eq x 4
        Option::None:
            false
    let ok %bool and bn and b0 and b1 and b2 b3;
    free v;
    if ok 1434 0
```

## sort_heap_owned_len0_noop

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok sort_heap v0;
    let n %i32 len &v1;
    free v1;
    n
```

## sort_heap_owned_len1_noop

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok push v0 42;
    let v2 %Vec i32 unwrap_ok sort_heap v1;
    let n %i32 len &v2;
    free v2;
    n
```

## sort_heap_owned_vec_is_reusable_after_sort

neplg2:test
ret: 3
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok push v0 4;
    let v2 %Vec i32 unwrap_ok push v1 1;
    let v3 %Vec i32 unwrap_ok sort_heap v2;
    let v4 %Vec i32 unwrap_ok push v3 5;
    let n %i32 len &v4;
    free v4;
    n
```

## sort_merge_owned_i32_sorted_values

neplg2:test
ret: 1534
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/mem" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *

fn make_vec4 %impure fn void Vec i32 \void:
    let mut v %Vec i32 unwrap_ok new;
    set v unwrap_ok push v 4;
    set v unwrap_ok push v 1;
    set v unwrap_ok push v 3;
    set v unwrap_ok push v 2;
    v

fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok sort_merge make_vec4;
    let n %i32 len &v;
    let bn %bool eq n 4;
    let b0 %bool match get &v 0:
        Option::Some x:
            eq x 1
        Option::None:
            false
    let b1 %bool match get &v 1:
        Option::Some x:
            eq x 2
        Option::None:
            false
    let b2 %bool match get &v 2:
        Option::Some x:
            eq x 3
        Option::None:
            false
    let b3 %bool match get &v 3:
        Option::Some x:
            eq x 4
        Option::None:
            false
    let ok %bool and bn and b0 and b1 and b2 b3;
    free v;
    if ok 1534 0
```

## sort_merge_owned_len0_noop

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok sort_merge v0;
    let n %i32 len &v1;
    free v1;
    n
```

## sort_merge_owned_len1_noop

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok push v0 42;
    let v2 %Vec i32 unwrap_ok sort_merge v1;
    let n %i32 len &v2;
    free v2;
    n
```

## sort_merge_owned_vec_is_reusable_after_sort

neplg2:test
ret: 3
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok push v0 4;
    let v2 %Vec i32 unwrap_ok push v1 1;
    let v3 %Vec i32 unwrap_ok sort_merge v2;
    let v4 %Vec i32 unwrap_ok push v3 5;
    let n %i32 len &v4;
    free v4;
    n
```

## sort_error_payload_direct_constructor_is_restricted

neplg2:test[compile_fail]
diag_codes: type.owner_aggregate.constructor_restricted
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/field" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    let v1 %Vec i32 unwrap_ok push v0 7;
    // VecSortError は owner-consuming sort が失敗時に返す owner payload であり、
    // ordinary source が直接構築して Vec owner を捏造してはいけない。
    let err %VecSortError i32 VecSortError v1 StdErrorKind::OutOfMemory;
    0
```

## sort_default_dispatch_i32

neplg2:test
ret: 1234
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/math" as *
#import "core/result" as *
#import "core/option" as *

fn make_vec4 %impure fn void Vec i32 \void:
    let mut v %Vec i32 unwrap_ok new;
    set v unwrap_ok push v 4;
    set v unwrap_ok push v 1;
    set v unwrap_ok push v 3;
    set v unwrap_ok push v 2;
    v

fn main %impure fn void i32 \void:
    let v %Vec i32 make_vec4;
    match sort &v:
        Result::Ok _:
            let n len &v
            let a unwrap get &v 0
            let b unwrap get &v 1
            let c unwrap get &v 2
            let d unwrap get &v 3
            free v
            if eq n 4 (add (mul a 1000) (add (mul b 100) (add (mul c 10) d))) 0
        Result::Err _:
            free v
            0
```

## is_sorted_transition

neplg2:test
ret: 10
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/math" as *
#import "core/result" as *

fn make_vec4 %impure fn void Vec i32 \void:
    let mut v %Vec i32 unwrap_ok new;
    set v unwrap_ok push v 4;
    set v unwrap_ok push v 1;
    set v unwrap_ok push v 3;
    set v unwrap_ok push v 2;
    v

fn main %impure fn void i32 \void:
    let before_v %Vec i32 make_vec4;
    let before %bool is_sorted &before_v;
    free before_v;
    let after_v %Vec i32 block:
        let mut v %Vec i32 unwrap_ok new;
        set v unwrap_ok push v 1;
        set v unwrap_ok push v 2;
        set v unwrap_ok push v 3;
        set v unwrap_ok push v 4;
        v
    let after %bool is_sorted &after_v;
    free after_v;
    if and not before after 10 0
```

## sort_i32 is not exported from safe sort facade

neplg2:test[compile_fail]
diag_codes: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v0 %Vec i32 unwrap_ok new;
    sort_i32 0 0;
    free v0;
    0
```

## パイプと関数値で所有権の授受を区別する

neplg2:test
ret: 135
```neplg2
#entry main
#target core
#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/math" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let input %Vec i32:
        unwrap_ok new
        |> push 5 |> unwrap_ok
        |> push 1 |> unwrap_ok
        |> push 3 |> unwrap_ok
    let sorted input |> sort |> unwrap_ok
    let arrange %impure fn &Vec i32 Result unit StdErrorKind @sort_heap
    unwrap_ok arrange &sorted
    let a unwrap get &sorted 0
    let b unwrap get &sorted 1
    let c unwrap get &sorted 2
    free sorted
    add (mul 100 a) (add (mul 10 b) c)
```

## is_sorted_requires_each_adjacent_pair_to_be_ordered

要素数 0 と 1 では比較する組がない。NaN を含む隣接対は比較不能である。正の零と負の零は同順位である。

neplg2:test
ret: 27
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn ordered %impure fn f32 impure fn f32 bool \a\b:
    let v %Vec f32 unwrap_ok new
    assert is_sorted &v
    let one unwrap_ok push v a
    assert is_sorted &one
    let two unwrap_ok push one b
    let result is_sorted &two
    free two
    result

fn main %impure fn void i32 \void:
    let nan reinterpret_i32_to_f32 0x7fc00000
    let p reinterpret_i32_to_f32 0
    let n reinterpret_i32_to_f32 -2147483648
    assert not ordered nan p
    assert not ordered p nan
    assert not ordered nan nan
    assert ordered n p
    assert ordered p n
    27
```
