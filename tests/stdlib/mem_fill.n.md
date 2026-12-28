# 型付きポインタによる領域の初期化

## バイト列の両端に同じ値を書き込む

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
    let bytes %RegionToken u8 unwrap_ok alloc_region 8
    let first region_ptr &bytes
    let last %MemPtr u8 unwrap_ok region_ptr_at &bytes 7
    unwrap_ok fill first 8 65
    let start unwrap load first
    let end unwrap load last
    unwrap_ok dealloc_region bytes
    assert_eq 65 start
    assert_eq 65 end
    1
```

## i32 の要素を 4 バイトずつ更新する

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
    let words %RegionToken i32 unwrap_ok alloc_region 4
    let first region_ptr &words
    let second %MemPtr i32 unwrap_ok region_ptr_at &words 4
    let third %MemPtr i32 unwrap_ok region_ptr_at &words 8
    let last %MemPtr i32 unwrap_ok region_ptr_at &words 12
    unwrap_ok fill first 4 99
    let a unwrap load first
    let b unwrap load second
    let c unwrap load third
    let d unwrap load last
    unwrap_ok dealloc_region words
    assert_eq 99 a
    assert_eq 99 b
    assert_eq 99 c
    assert_eq 99 d
    1
```

## 先頭のバイトを残して途中から末尾まで更新する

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
    let first region_ptr &bytes
    let start %MemPtr u8 unwrap_ok region_ptr_at &bytes 1
    let last %MemPtr u8 unwrap_ok region_ptr_at &bytes 3
    unwrap_ok store first 11
    unwrap_ok fill start 3 263
    let saved unwrap load first
    let a unwrap load start
    let b unwrap load last
    unwrap_ok dealloc_region bytes
    assert_eq 11 saved
    assert_eq 7 a
    assert_eq 7 b
    1
```

## 長さ 0 では両方の型で書き込みを省略する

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
    let bytes %RegionToken u8 unwrap_ok alloc_region 1
    let words %RegionToken i32 unwrap_ok alloc_region 1
    let p region_ptr &bytes
    let q region_ptr &words
    unwrap_ok store p 42
    unwrap_ok store q -7
    unwrap_ok fill p 0 1
    unwrap_ok fill q 0 1
    let byte unwrap load p
    let word unwrap load q
    unwrap_ok dealloc_region words
    unwrap_ok dealloc_region bytes
    assert_eq 42 byte
    assert_eq -7 word
    1
```

## 確保した範囲を超える u8 の fill を拒否する

neplg2:test[compile_fail]
diag_code: resource.owner.unavailable
```neplg2
#entry main
#target core
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 1
    let result fill region_ptr &region 2147483647 7
    unwrap_ok dealloc_region region
    if is_err result 1 0
```

## 確保した範囲を超える i32 の fill を拒否する

neplg2:test[compile_fail]
diag_code: resource.owner.unavailable
```neplg2
#entry main
#target core
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let region %RegionToken i32 unwrap_ok alloc_region 1
    let result fill region_ptr &region 536870912 7
    unwrap_ok dealloc_region region
    if is_err result 1 0
```

## 実行時の個数から終端の桁あふれを検出し、書き込み前の値を保持する

neplg2:test
stdin: "2147483647\n536870912\n"
ret: 0
```neplg2
#entry main
#target std
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/str" as *
#import "core/str/number" as *
#import "core/str/integer/parse" as { parse, IntegerParseError }
#import "core/test" as *
#import "std/stdio" as { read_line }

fn count %impure fn void i32 \void:
    let line read_line
    let result %Result i32 IntegerParseError parse NumberText line 0 len line false
    unwrap_ok result

fn main %impure fn void i32 \void:
    let byte_count count
    let word_count count
    let bytes %RegionToken u8 unwrap_ok alloc_region 1
    let words %RegionToken i32 unwrap_ok alloc_region 1
    let p region_ptr &bytes
    let q region_ptr &words
    unwrap_ok store p 42
    unwrap_ok store q -7
    assert is_err fill p byte_count 2
    assert is_err fill q word_count 3
    let byte unwrap load p
    let word unwrap load q
    unwrap_ok dealloc_region words
    unwrap_ok dealloc_region bytes
    assert_eq 42 byte
    assert_eq -7 word
    0

```

## 先頭からのバイト位置を加えた終端が領域の外にある場合を拒否する

neplg2:test[compile_fail]
diag_code: resource.owner.unavailable
```neplg2
#entry main
#target core
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let bytes %RegionToken u8 unwrap_ok alloc_region 8
    let at %MemPtr u8 unwrap_ok region_ptr_at &bytes 3
    let result fill at 6 7
    unwrap_ok dealloc_region bytes
    if is_err result 1 0
```

## 再確保に失敗した場合は元の領域と初期化済みの値を返す

負のバイト数を指定すると、`realloc_region_bytes_keep` は `Err` を返す。
エラーから所有者を取り出し、先頭と末尾の値を検査してから領域を解放する。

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
    unwrap_ok fill region_ptr &bytes 4 17
    let last %MemPtr u8 unwrap_ok region_ptr_at &bytes 3
    unwrap_ok store last 99
    match realloc_region_bytes_keep bytes -1:
        Result::Ok unexpected:
            unwrap_ok dealloc_region unexpected
            0
        Result::Err error:
            let saved region_realloc_error_region error
            let first unwrap load region_ptr &saved
            let end %MemPtr u8 unwrap_ok region_ptr_at &saved 3
            let value unwrap load end
            unwrap_ok dealloc_region saved
            assert_eq 17 first
            assert_eq 99 value
            1
```
