# NUL 終端文字列の読み取り範囲

## cstr_scan_requires_the_entire_prefix

読み取り上限と同じサイズの領域を確保した場合でも、先頭 1 バイトだけの初期化では走査範囲を満たさない。

neplg2:test[compile_fail]
diag_code: resource.cell.uninit
```neplg2
#entry main
#indent 4
#target std
#import "std/env/cliarg/cstr" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match alloc_region<u8> 4:
        Result::Err _:
            0
        Result::Ok region:
            let p %MemPtr u8 region_ptr &region
            unwrap_ok store p 65
            let status %i32 match cstr_len_bounded_result p 4:
                Result::Ok _s:
                    1
                Result::Err _:
                    0
            match dealloc_region<u8> region:
                Result::Ok _:
                    status
                Result::Err _:
                    0
```

## cstr_scan_accepts_the_initialized_prefix

終端を含まない 4 バイトの初期化済み領域は、上限まで読み取った後にエラーを返す。

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std
#import "std/env/cliarg/cstr" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match alloc_region<u8> 4:
        Result::Err _:
            0
        Result::Ok region:
            let p %MemPtr u8 region_ptr &region
            unwrap_ok fill p 4 65
            let status %i32 match cstr_len_bounded_result p 4:
                Result::Ok _s:
                    1
                Result::Err _:
                    0
            match dealloc_region<u8> region:
                Result::Ok _:
                    status
                Result::Err _:
                    0
```
