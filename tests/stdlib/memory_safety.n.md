# memory safety 回帰テスト

## alloc_region/region_ptr/dealloc_region の基本動作

neplg2:test
ret: 123
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/option" as { Option }
#import "core/result" as *

fn main %impure fn void i32 \void:
    match %Result RegionToken i32 str alloc_region 1:
        Result::Err _e:
            0
        Result::Ok region:
            let p %MemPtr i32 region_ptr &region
            match store p 123:
                Result::Err _e:
                    match dealloc_region region:
                        Result::Err _cleanup:
                            0
                        Result::Ok _:
                            0
                Result::Ok _:
                    let v %i32 match load p:
                        Option::None:
                            0
                        Option::Some x:
                            x
                    match dealloc_region region:
                        Result::Err _e:
                            0
                        Result::Ok _:
                            v
```

## core/mem facade は MemPtr owner API を再公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *

fn main %impure fn void i32 \void:
    alloc_ptr<i32> 4
    0
```

## core/mem/pointer facade は MemPtr owner API を再公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "core/mem/pointer" as *

fn main %impure fn void i32 \void:
    alloc_ptr<i32> 4
    0
```

## internal MemPtr wrapper で無効 load 用 pointer は作れない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let p %MemPtr i32 mem_ptr_wrap 0
    match load p:
        Option::None:
            1
        Option::Some _v:
            0
```

## internal MemPtr wrapper で無効 store 用 pointer は作れない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let p %MemPtr i32 mem_ptr_wrap 0
    match store p 42:
        Result::Err _e:
            1
        Result::Ok _:
            0
```

## raw allocator の raw address は user source から直接操作できない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    match alloc 8:
        Result::Err _e:
            0
        Result::Ok p:
            store_i32 p 77
            let ok %i32 if eq load_i32 p 77 1 0
            match dealloc p 8:
                Result::Err _e:
                    0
                Result::Ok _:
                    ok
```

## dealloc は無効引数を Err で返す

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match dealloc 0 4:
        Result::Err _e:
            1
        Result::Ok _:
            0
```

## alloc_region/region_ptr_at/dealloc_region の基本動作

neplg2:test
ret: 321
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    match %Result RegionToken i32 str alloc_region 1:
        Result::Err _e:
            0
        Result::Ok token:
            match %Result MemPtr i32 str region_ptr_at &token 0:
                Result::Err _e:
                    match dealloc_region token:
                        Result::Err _drop:
                            0
                        Result::Ok _:
                            0
                Result::Ok p:
                    match store p 321:
                        Result::Err _e:
                            match dealloc_region token:
                                Result::Err _drop:
                                    0
                                Result::Ok _:
                                    0
                        Result::Ok _:
                            let v %i32 match load p:
                                Option::None:
                                    0
                                Option::Some x:
                                    x
                            match dealloc_region token:
                                Result::Err _e:
                                    0
                                Result::Ok _:
                                    v
```

## region_ptr_at は範囲外アクセスを Err で返す

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match %Result RegionToken i32 str alloc_region 1:
        Result::Err _e:
            0
        Result::Ok token:
            let out %Result MemPtr i32 str region_ptr_at &token 4
            let ok %i32 match out:
                Result::Err _e:
                    1
                Result::Ok _:
                    0
            match dealloc_region token:
                Result::Err _e:
                    0
                Result::Ok _:
                    ok
```

## mem_ptr_add は region_ptr_at の境界証明を迂回できない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match alloc_region<i32> 1:
        Result::Err _e:
            0
        Result::Ok token:
            let p %MemPtr i32 region_ptr &token
            let q %MemPtr i32 mem_ptr_add<i32> p 4
            let ok %i32 match store q 99:
                Result::Err _e:
                    1
                Result::Ok _:
                    2
            match dealloc_region<i32> token:
                Result::Err _e:
                    0
                Result::Ok _:
                    ok
```

## cstr_to_str_bounded_result は symbolic scan で領域長を超える証明を要求する

neplg2:test[compile_fail]
diag_code: resource.owner.unavailable
```neplg2
#entry main
#indent 4
#target std

#import "std/env/cliarg/cstr" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match alloc_region<u8> 1:
        Result::Err _e:
            0
        Result::Ok region:
            let p %MemPtr u8 region_ptr &region
            let status %i32 match cstr_to_str_bounded_result p 100:
                Result::Ok _s:
                    1
                Result::Err _e:
                    0
            match dealloc_region<u8> region:
                Result::Ok _:
                    status
                Result::Err _e:
                    0
```

## region_ptr_at は型付き projection の alignment を検査する

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match %Result RegionToken u8 str alloc_region 8:
        Result::Err _e:
            0
        Result::Ok token:
            let out %Result MemPtr i32 str region_ptr_at &token 1
            let ok %i32 match out:
                Result::Err _e:
                    1
                Result::Ok _:
                    0
            match dealloc_region token:
                Result::Err _e:
                    0
                Result::Ok _:
                    ok
```

## alloc_region は byte 数乗算 overflow を Err にする

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match %Result RegionToken i32 str alloc_region 536870909:
        Result::Err _e:
            1
        Result::Ok token:
            match dealloc_region token:
                Result::Err _drop:
                    0
                Result::Ok _:
                    0
```

## alloc_region_bytes は allocator payload 上限超過を Err にする

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match %Result RegionToken u8 str alloc_region_bytes 2147483633:
        Result::Err _e:
            1
        Result::Ok _token:
            #intrinsic "unreachable"
```

## MemPtr の引数型により fill の要素幅を選択する

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let bytes %RegionToken u8 unwrap_ok alloc_region 16
    let words %RegionToken i32 unwrap_ok alloc_region 4
    unwrap_ok fill region_ptr &bytes 16 263
    unwrap_ok fill region_ptr &words 4 263
    let byte unwrap load region_ptr &bytes
    let word unwrap load region_ptr &words
    unwrap_ok dealloc_region words
    unwrap_ok dealloc_region bytes
    assert_eq 7 byte
    assert_eq 263 word
    1
```

## 負の個数を渡すと fill は書き込みを行わずに失敗する

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let bytes %RegionToken u8 unwrap_ok alloc_region 4
    let words %RegionToken i32 unwrap_ok alloc_region 2
    let p region_ptr &bytes
    let q region_ptr &words
    unwrap_ok store p 23
    unwrap_ok store q -42
    assert is_err fill p -1 1
    assert is_err fill q -1 9
    let byte unwrap load p
    let word unwrap load q
    unwrap_ok dealloc_region words
    unwrap_ok dealloc_region bytes
    assert_eq 23 byte
    assert_eq -42 word
    1
```

## 純粋関数から MemPtr を介して i32 を読み取る操作を拒否する

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target core
#import "core/mem" as *
#import "core/option" as *
#import "core/result" as *

fn access %fn MemPtr i32 i32 \p:
    unwrap load p

fn main %impure fn void i32 \void:
    let region %RegionToken i32 unwrap_ok alloc_region 1
    let p region_ptr &region
    unwrap_ok store p 23
    let _ access p
    unwrap_ok dealloc_region region
    0
```

## 純粋関数から MemPtr を介して i32 を書き込む操作を拒否する

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target core
#import "core/mem" as *
#import "core/option" as *
#import "core/result" as *

fn access %fn MemPtr i32 unit \p:
    unwrap_ok store p 23

fn main %impure fn void i32 \void:
    let region %RegionToken i32 unwrap_ok alloc_region 1
    let p region_ptr &region
    let _ access p
    unwrap_ok dealloc_region region
    0
```

## 純粋関数から MemPtr u8 に対する fill を呼び出す操作を拒否する

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target core
#import "core/mem" as *
#import "core/option" as *
#import "core/result" as *

fn access %fn MemPtr u8 unit \p:
    unwrap_ok fill p 1 23

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 1
    let p region_ptr &region
    let _ access p
    unwrap_ok dealloc_region region
    0
```

## 純粋関数から MemPtr i32 に対する fill を呼び出す操作を拒否する

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target core
#import "core/mem" as *
#import "core/option" as *
#import "core/result" as *

fn access %fn MemPtr i32 unit \p:
    unwrap_ok fill p 1 23

fn main %impure fn void i32 \void:
    let region %RegionToken i32 unwrap_ok alloc_region 1
    let p region_ptr &region
    let _ access p
    unwrap_ok dealloc_region region
    0
```

## raw helper は user source の impure 関数から直接使えない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem/raw" as *

fn main %impure fn void i32 \void:
    store_i32 16 7
    load_i32 16
```

## internal MemPtr wrapper で forged pointer を checked store に渡せない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let p %MemPtr i32 mem_ptr_wrap<i32> 16
    match store p 7:
        Result::Ok _:
            1
        Result::Err _:
            0
```

## load の引数に指定した MemPtr i32 と実際の MemPtr u8 の不一致を検出する

neplg2:test[compile_fail]
diag_code: type.annotation.mismatch
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/option" as *
#import "core/result" as *
fn main %impure fn void i32 \void:
    let bytes %RegionToken u8 unwrap_ok alloc_region 4
    let p region_ptr &bytes
    unwrap_ok fill p 4 7
    let value unwrap load %MemPtr i32 p
    unwrap_ok dealloc_region bytes
    value
```

## load は MemPtr bool を受け付けない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/option" as *
#import "core/result" as *
fn main %impure fn void i32 \void:
    let region %RegionToken bool unwrap_ok alloc_region 1
    let p region_ptr &region
    let value unwrap load p
    unwrap_ok dealloc_region region
    value
```

## MemPtr の直 constructor は memory boundary 外で使えない

neplg2:test[compile_fail]
diag_code: type.raw_pointer.constructor_restricted
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *

fn make %fn void MemPtr u8 \void:
    MemPtr 0

fn main %fn void i32 \void:
    0
```

## MemPtr の raw field は memory boundary 外で読めない

neplg2:test[compile_fail]
diag_code: type.raw_pointer.field_access_restricted
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/field" as *

fn reveal_raw %fn void i32 \void:
    let p %MemPtr u8 mem_ptr_wrap 16
    get p "raw"

fn main %fn void i32 \void:
    0
```

## store の引数に指定した MemPtr u8 と実際の MemPtr i32 の不一致を検出する

neplg2:test[compile_fail]
diag_code: type.annotation.mismatch
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
fn main %impure fn void i32 \void:
    let words %RegionToken i32 unwrap_ok alloc_region 1
    let p region_ptr &words
    unwrap_ok store %MemPtr u8 p 1
    unwrap_ok dealloc_region words
    0
```

## store は MemPtr bool を受け付けない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
fn main %impure fn void i32 \void:
    let region %RegionToken bool unwrap_ok alloc_region 1
    let p region_ptr &region
    unwrap_ok store p 1
    unwrap_ok dealloc_region region
    0
```

## dealloc_region は RegionToken を要求する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *

fn main %fn void i32 \void:
    let p %MemPtr u8 mem_ptr_wrap 0
    dealloc_region p;
    0
```

## region_new は str_addr 由来の non-owning view を owner token にできない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn string_addr_probe %fn str i32 \s:
    #intrinsic "str_addr" s

fn forge_region_from_str %impure fn str Result unit str \s:
    let raw %i32 string_addr_probe s
    let token %RegionToken u8 region_new<u8> raw 1
    dealloc_region token

fn main %impure fn void unit \void:
    match forge_region_from_str "abc":
        Result::Ok _:
            unit
        Result::Err _e:
            unit
```

## region_new は固定 raw address を owner token にできない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn forge_fixed_region %impure fn void Result unit str \void:
    let token %RegionToken u8 region_new<u8> 16 1
    dealloc_region token

fn main %impure fn void unit \void:
    match forge_fixed_region:
        Result::Ok _:
            unit
        Result::Err _e:
            unit
```

## helper が返した固定 raw address 由来の RegionToken は owner token にならない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn forge_fixed_region %impure fn void RegionToken u8 \void:
    region_new<u8> 16 1

fn main %impure fn void unit \void:
    let token %RegionToken u8 forge_fixed_region
    match dealloc_region token:
        Result::Ok _:
            unit
        Result::Err _e:
            unit
```

## RegionToken の直 constructor は memory boundary 外で使えない

neplg2:test[compile_fail]
diag_code: type.owner_token.constructor_restricted
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn string_addr_probe %fn str i32 \s:
    #intrinsic "str_addr" s

fn forge_region_from_str %impure fn str Result unit str \s:
    let raw %i32 string_addr_probe s
    let token %RegionToken u8 RegionToken raw 1
    dealloc_region token

fn main %impure fn void unit \void:
    match forge_region_from_str "abc":
        Result::Ok _:
            unit
        Result::Err _e:
            unit
```

## RegionToken の内部 raw field は memory boundary 外で読めない

neplg2:test[compile_fail]
diag_code: type.owner_token.field_access_restricted
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/field" as *

fn reveal_region_raw %fn RegionToken u8 i32 \token:
    get token "raw"

fn main %fn void i32 \void:
    0
```

## core/mem facade は RegionToken raw identity helper を公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *

fn reveal_region_raw_ref %fn &RegionToken u8 i32 \token:
    *region_token_raw_ref token

fn main %fn void i32 \void:
    0
```

## helper が返した region_ptr は owner token にできない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn borrowed_region_ptr %fn &RegionToken u8 MemPtr u8 \token:
    region_ptr token

fn forge_region_from_region_ptr %impure fn RegionToken u8 Result unit str \token:
    let p %MemPtr u8 borrowed_region_ptr &token
    let raw %i32 mem_ptr_addr p
    let forged %RegionToken u8 region_new<u8> raw 1
    dealloc_region forged

fn main %impure fn void unit \void:
    match alloc_region<u8> 1:
        Result::Err _e:
            unit
        Result::Ok token:
            match forge_region_from_region_ptr token:
                Result::Ok _:
                    unit
                Result::Err _e:
                    unit
```

## known callback が返した region_ptr は owner token にできない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn id_ptr %fn MemPtr u8 MemPtr u8 \p:
    p

fn apply_ptr %fn MemPtr u8 fn fn MemPtr u8 MemPtr u8 MemPtr u8 \p\f:
    f p

fn borrowed_region_ptr_via_callback %fn &RegionToken u8 MemPtr u8 \token:
    let p %MemPtr u8 region_ptr token
    apply_ptr p @id_ptr

fn forge_region_from_callback_ptr %impure fn RegionToken u8 Result unit str \token:
    let p %MemPtr u8 borrowed_region_ptr_via_callback &token
    let raw %i32 mem_ptr_addr p
    let forged %RegionToken u8 region_new<u8> raw 1
    dealloc_region forged

fn main %impure fn void unit \void:
    match alloc_region<u8> 1:
        Result::Err _e:
            unit
        Result::Ok token:
            match forge_region_from_callback_ptr token:
                Result::Ok _:
                    unit
                Result::Err _e:
                    unit
```

## callback parameter が返した region_ptr は owner token ではない

neplg2:test
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn id_ptr %fn MemPtr u8 MemPtr u8 \p:
    p

fn apply_ptr %fn MemPtr u8 fn fn MemPtr u8 MemPtr u8 MemPtr u8 \p\f:
    f p

fn borrowed_region_ptr_via_callback_param %fn &RegionToken u8 fn fn MemPtr u8 MemPtr u8 MemPtr u8 \token\f:
    let p %MemPtr u8 region_ptr token
    apply_ptr p f

fn main %impure fn void unit \void:
    match %Result RegionToken u8 str alloc_region 1:
        Result::Err _e:
            unit
        Result::Ok token:
            let _p %MemPtr u8 borrowed_region_ptr_via_callback_param &token @id_ptr
            match dealloc_region token:
                Result::Ok _:
                    unit
                Result::Err _e:
                    unit
```

## region_ptr_at の Ok payload は owner token にできない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/result" as *

fn forge_region_from_region_ptr_at %impure fn RegionToken u8 Result unit str \token:
    match region_ptr_at<u8,u8> &token 0:
        Result::Err e:
            Result::Err e
        Result::Ok p:
            let raw %i32 mem_ptr_addr p
            let forged %RegionToken u8 region_new<u8> raw 1
            dealloc_region forged

fn main %impure fn void unit \void:
    match alloc_region<u8> 1:
        Result::Err _e:
            unit
        Result::Ok token:
            match forge_region_from_region_ptr_at token:
                Result::Ok _:
                    unit
                Result::Err _e:
                    unit
```

## owner token を field に持つ aggregate の直 constructor は memory boundary 外で使えない

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.constructor_restricted
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/vec" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match alloc_region<i32> 1:
        Result::Err _e:
            0
        Result::Ok region:
            let _v %Vec i32 Vec OwnedBuffer 0 0 1 VecStorage::Owned region
            0
```

## owner token を含む aggregate field は memory boundary 外で投影できない

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.field_access_restricted
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/vec" as *
#import "core/field" as field
#import "core/mem" as *

fn main %fn void i32 \void:
    let v %Vec i32 empty
    let _buffer %&OwnedBuffer i32 field::get_ref &v "buffer"
    0
```

## Vec の data_mem_view は通常 source の storage 書き込み証明にならない

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/vec" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok new<i32>
    match data_mem_view<i32> &v:
        VecDataView::Empty:
            unit
        VecDataView::Invalid _reason:
            unit
        VecDataView::Data p:
            let _r %Result unit str store p 99
            unit
    free<i32> v
    0
```

## core/mem facade は raw allocator を公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *

fn main %fn void i32 \void:
    alloc_raw 4
```

## core/mem facade は MemPtr raw wrap を公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "core/mem" as *

fn main %fn void MemPtr i32 \void:
    mem_ptr_wrap<i32> 16
```

## core/mem の load は整数アドレスを受け付けない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/option" as *
fn main %impure fn void i32 \void:
    unwrap load 0
```

## ByteBuilder の empty RegionToken sentinel helper は存在しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/io/bytebuilder" as *
#import "core/mem" as *

fn main %fn void RegionToken u8 \void:
    byte_builder_empty_region
```

## ByteBuf の empty RegionToken sentinel helper は存在しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/io/bytebuf" as *
#import "core/mem" as *

fn main %fn void RegionToken u8 \void:
    io_bytebuf_empty_region
```

## ByteBuf の直 constructor は通常 source から使えない

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.constructor_restricted
```neplg2
#entry main
#indent 4
#target std

#import "alloc/io/bytebuf" as *

fn main %impure fn void i32 \void:
    let _buf %ByteBuf ByteBuf ByteBufStorage::Empty 0
    0
```

## ByteBuf の storage field は通常 source から投影できない

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.field_access_restricted
```neplg2
#entry main
#indent 4
#target std

#import "alloc/io/bytebuf" as *
#import "core/field" as field

fn main %impure fn void i32 \void:
    let buf %ByteBuf empty
    let _storage %&ByteBufStorage field::get_ref &buf "storage"
    0
```

## string storage の MemPtr 確定 helper は公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/storage" as *

fn main %impure fn void str \void:
    string_finish_base string_data_ptr "abc" 3
```

## string storage の raw address observer は公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/storage" as *

fn main %impure fn void i32 \void:
    string_addr "abc"
```

## string storage の raw address 確定 helper は公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/storage" as *

fn main %impure fn void str \void:
    string_from_addr_unchecked 0
```

## string_from_mem_unchecked_result は caller の MemPtr span 証明を要求する

neplg2:test[compile_fail]
diag_code: resource.owner.unavailable
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/storage" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match alloc_region<u8> 1:
        Result::Err _e:
            0
        Result::Ok region:
            let p %MemPtr u8 region_ptr &region
            let copied_len %i32 match string_from_mem_unchecked_result p 100:
                Result::Ok copied:
                    1
                Result::Err _e:
                    0
            match dealloc_region region:
                Result::Ok _:
                    copied_len
                Result::Err _e:
                    0
```

## string_from_utf8_mem_result も caller の MemPtr span 証明を要求する

neplg2:test[compile_fail]
diag_code: resource.owner.unavailable
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/storage" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match alloc_region<u8> 1:
        Result::Err _e:
            0
        Result::Ok region:
            let p %MemPtr u8 region_ptr &region
            let copied_len %i32 match string_from_utf8_mem_result p 100:
                Result::Ok copied:
                    1
                Result::Err _e:
                    0
            match dealloc_region region:
                Result::Ok _:
                    copied_len
                Result::Err _e:
                    0
```

## string scanner の raw address observer は公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/scanner" as *

fn main %impure fn void i32 \void:
    scanner_string_addr "abc"
```

## string scanner の unchecked byte reader は公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/scanner" as *

fn main %impure fn void i32 \void:
    scanner_string_byte_at_unchecked "abc" 99
```

## string scanner の checked raw byte reader も公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/scanner" as *

fn main %impure fn void i32 \void:
    scanner_string_byte_at_checked_raw "abc" 99
```

## alloc/string facade は unchecked byte reader を公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *

fn main %impure fn void i32 \void:
    string_byte_at_unchecked "abc" 99
```

## 検査済みのバイト位置を要求する関数には任意の整数を渡せない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/byte_index" as *

fn main %impure fn void i32 \void:
    string_byte_at_checked 99
```

## 検査済みのバイト位置を利用側で直接生成できない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/byte_index" as *

fn main %impure fn void i32 \void:
    let idx StringByteIndex "abc" 99
    string_byte_at_checked idx
```

## core/str は unchecked byte reader を公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "core/str" as *

fn main %impure fn void i32 \void:
    string_byte_at_unchecked "abc" 99
```

## alloc/string/utf8 の raw byte reader は公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/utf8" as *

fn main %impure fn void i32 \void:
    string_utf8_byte_at "abc" 0
```

## alloc/string/utf8 の sequence validator は公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string/utf8" as *

fn main %impure fn void i32 \void:
    string_utf8_validate_two "abc" 0 3
    0
```

## std/text/validate の旧 raw byte reader 名は公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "std/text/validate" as *

fn main %impure fn void i32 \void:
    text_utf8_byte_at "abc" 0
```

## std/env/cliarg/cstr は unbounded length reader を公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "std/env/cliarg/cstr" as *
#import "alloc/string/storage" as *

fn main %impure fn void i32 \void:
    let p %MemPtr u8 string_data_ptr "nep\0";
    cstr_len p
```

## std/env/cliarg/cstr は unbounded string conversion を公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "std/env/cliarg/cstr" as *
#import "alloc/string/storage" as *

fn main %impure fn void i32 \void:
    let p %MemPtr u8 string_data_ptr "nep\0";
    cstr_to_str p
```

## alloc/io/bytebuilder は raw pointer と length の append を公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/io/bytebuilder" as *
#import "alloc/string/storage" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match byte_builder_new:
        Result::Ok b:
            let p %MemPtr u8 string_data_ptr "abc";
            match byte_builder_push_bytes_ref b &p 3:
                Result::Ok next:
                    free next
                    0
                Result::Err _:
                    1
        Result::Err _:
            1
```
