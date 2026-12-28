# 格納する値と書き込み位置の区別

## 4 バイトの格納に対して値の大きさを領域の長さに使用しない

初期容量が 8 バイトの配列にリトルエンディアンで整数を格納する。値 123 は先頭バイトの内容であり、位置は 0 から 3 までである。

neplg2:test
ret: 123
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *
#import "core/option" as *
#import "alloc/io/endian/little" as little

fn main %impure fn void i32 \void:
    let empty %Vec u8 unwrap_ok v::new
    let bytes unwrap_ok little::append empty 123
    let value unwrap little::read &bytes 0
    v::free bytes
    value
```

## 末尾の 2 バイトに値 7 を格納できる

`region_ptr_at` で位置 6 の 1 バイトを検査する。`fill` が長さ 2 で使用する位置は 6 と 7 である。

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let owner %RegionToken u8 unwrap_ok alloc_region 8
    let at %MemPtr u8 unwrap_ok region_ptr_at &owner 6
    unwrap_ok fill at 2 7
    let last %MemPtr u8 unwrap_ok region_ptr_at &owner 7
    let result unwrap load last
    unwrap_ok dealloc_region owner
    result
```

## 格納値と位置を入れ替えると範囲を超える

位置 7 の 1 バイトは有効である。`fill` が 2 バイト目として位置 8 を要求するため、容量 8 に対する必要量 9 の診断を期待する。

neplg2:test[compile_fail]
diag_code: resource.owner.unavailable
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let owner %RegionToken u8 unwrap_ok alloc_region 8
    let at %MemPtr u8 unwrap_ok region_ptr_at &owner 7
    unwrap_ok fill at 2 6
    let last %MemPtr u8 unwrap_ok region_ptr_at &owner 7
    let result unwrap load last
    unwrap_ok dealloc_region owner
    result
```
