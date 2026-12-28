# 再確保に失敗した領域の要素型

## 値引数から推論する要素型

負のバイト数を指定して `u8` の再確保を失敗させる。
値引数の型がエラーと回収した所有者まで伝わることを、格納済みの値から確認する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let bytes %RegionToken u8 unwrap_ok alloc_region 1
    let p region_ptr &bytes
    unwrap_ok store p 255
    let resized realloc_region_bytes_keep bytes -1
    match resized:
        Result::Ok unexpected:
            unwrap_ok dealloc_region unexpected
            1
        Result::Err cause:
            let old region_realloc_error_region cause
            let value unwrap load region_ptr &old
            assert_eq 1 region_size &old
            unwrap_ok dealloc_region old
            assert_eq 255 value
            0
```

## 再確保の結果型と要素型の一致

確保可能なバイト数の上限を超える値を指定する。成功時の所有者と失敗時のエラーに同じ `i32` を指定し、回収した領域の大きさと格納済みの負数を検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let cell %RegionToken i32 unwrap_ok alloc_region 1
    let p region_ptr &cell
    unwrap_ok store p -1234567
    let resized %Result RegionToken i32 RegionReallocError i32 realloc_region_bytes_keep cell 2147483647
    match resized:
        Result::Ok unexpected:
            unwrap_ok dealloc_region unexpected
            1
        Result::Err cause:
            let old %RegionToken i32 region_realloc_error_region cause
            let value unwrap load region_ptr &old
            assert_eq 4 region_size &old
            unwrap_ok dealloc_region old
            assert_eq -1234567 value
            0
```

## 失敗時の所有者の要素型は変更できない

`RegionToken u8` の再確保に失敗した場合、エラーの型は `RegionReallocError u8` である。
`i32` のエラーを要求する型注釈との不一致を検出する。

neplg2:test[compile_fail]
diag_code: type.annotation.mismatch
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let bytes %RegionToken u8 unwrap_ok alloc_region 4
    match realloc_region_bytes_keep bytes -1:
        Result::Ok unexpected:
            unwrap_ok dealloc_region unexpected
            1
        Result::Err cause:
            let old region_realloc_error_region %RegionReallocError i32 cause
            unwrap_ok dealloc_region old
            0
```
