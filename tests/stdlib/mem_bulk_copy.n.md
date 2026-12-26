# core/mem bulk copy regression

## mem_copy_non_overlap

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target core

#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let source unwrap_ok alloc_region<u8> 16
    let src region_ptr &source
    let dst unwrap_ok region_ptr_at<u8, u8> &source 8
    unwrap_ok store_u8 src 11
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &source 1) 22
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &source 2) 33
    unwrap_ok mem_copy dst src 3
    let ok0 eq unwrap load_u8 dst 11
    let ok1 eq unwrap load_u8 (unwrap_ok region_ptr_at<u8, u8> &source 9) 22
    let ok2 eq unwrap load_u8 (unwrap_ok region_ptr_at<u8, u8> &source 10) 33
    unwrap_ok dealloc_region source
    if and ok0 and ok1 ok2 1 0
```

## mem_move_overlap

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target core

#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let region unwrap_ok alloc_region<u8> 8
    let p region_ptr &region
    unwrap_ok store_u8 p 65
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &region 1) 66
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &region 2) 67
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &region 3) 68
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &region 4) 69
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &region 5) 70
    unwrap_ok mem_move (unwrap_ok region_ptr_at<u8, u8> &region 2) p 4
    let ok0 eq unwrap load_u8 (unwrap_ok region_ptr_at<u8, u8> &region 2) 65
    let ok1 eq unwrap load_u8 (unwrap_ok region_ptr_at<u8, u8> &region 3) 66
    let ok2 eq unwrap load_u8 (unwrap_ok region_ptr_at<u8, u8> &region 4) 67
    let ok3 eq unwrap load_u8 (unwrap_ok region_ptr_at<u8, u8> &region 5) 68
    unwrap_ok dealloc_region region
    if and ok0 and ok1 and ok2 ok3 1 0
```

## mem_copy_zero_length_allows_empty_ptr

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target core

#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

#import "alloc/io/bytebuf" as *

fn main %impure fn void i32 \void:
    let bytes io_bytebuf_empty
    let empty io_bytebuf_data_ptr_ref &bytes
    let result mem_copy empty empty 0
    io_bytebuf_free bytes
    match result:
        Result::Ok _: 1
        Result::Err _: 0
```

## typed_mem_copy_rejects_non_copy_owner

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#indent 4
#target core

#import "core/mem" as *
#import "core/result" as *

struct LocalToken:
    raw %fn i32 i32

fn reject %fn MemPtr LocalToken i32 \p:
    let r %Result unit str mem_copy<LocalToken> p p 0
    0

fn main %fn void i32 \void:
    0
```

## typed_mem_move_rejects_non_copy_owner

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#indent 4
#target core

#import "core/mem" as *
#import "core/result" as *

struct LocalToken:
    raw %fn i32 i32

fn reject %fn MemPtr LocalToken i32 \p:
    let r %Result unit str mem_move<LocalToken> p p 0
    0

fn main %fn void i32 \void:
    0
```

## realloc_region_bytes_keep_preserves_bytes

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target core

#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let region unwrap_ok alloc_region<u8> 4
    let p region_ptr &region
    unwrap_ok store_u8 p 17
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &region 3) 99
    match realloc_region_bytes_keep region 12:
        Result::Err error:
            unwrap_ok dealloc_region region_realloc_error_region error
            0
        Result::Ok resized:
            let q region_ptr &resized
            let ok0 eq region_size &resized 12
            let ok1 eq unwrap load_u8 q 17
            let ok2 eq unwrap load_u8 (unwrap_ok region_ptr_at<u8, u8> &resized 3) 99
            unwrap_ok dealloc_region resized
            if and ok0 and ok1 ok2 1 0
```

## bytebuf_string_roundtrip_uses_bulk_copy_path

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std

#import "core/result" as *
#import "alloc/io" as *
#import "alloc/string" as *

fn main %impure fn void i32 \void:
    let buf %ByteBuf unwrap_ok from_str "bulk-copy-bytebuf"
    let text %str unwrap_ok from_utf8 buf
    if eq text "bulk-copy-bytebuf" 0 1
```

## large_bulk_copy_fixture

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target core

#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let len %i32 4096
    let source unwrap_ok alloc_region<u8> len
    let destination unwrap_ok alloc_region<u8> len
    let src region_ptr &source
    let dst region_ptr &destination
    unwrap_ok fill_u8 src len 0
    unwrap_ok store_u8 src 11
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &source 2048) 22
    unwrap_ok store_u8 (unwrap_ok region_ptr_at<u8, u8> &source 4095) 33
    unwrap_ok mem_copy dst src len
    let ok0 eq unwrap load_u8 dst 11
    let ok1 eq unwrap load_u8 (unwrap_ok region_ptr_at<u8, u8> &destination 2048) 22
    let ok2 eq unwrap load_u8 (unwrap_ok region_ptr_at<u8, u8> &destination 4095) 33
    unwrap_ok dealloc_region destination
    unwrap_ok dealloc_region source
    if and ok0 and ok1 ok2 1 0
```
