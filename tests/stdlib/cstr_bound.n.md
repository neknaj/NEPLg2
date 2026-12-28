# NUL 終端文字列の走査範囲

## cstr_bounded_scan_and_conversion_agree

読み取り上限は NUL を含めたバイト数で指定する。変換結果は NUL を除いた UTF-8 文字列である。
上限が非正の場合と、上限以内に NUL が存在しない場合で、長さの取得と文字列変換は同じ診断を返す。

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std
#import "std/env/cliarg/cstr" as *
#import "alloc/string/storage" as *
#import "alloc/string" as *
#import "core/mem" as *
#import "core/math" as *
#import "core/result" as *

fn both_fail %impure fn MemPtr u8 impure fn i32 impure fn str bool \p\limit\message:
    let length_ok match cstr_len_bounded_result p limit:
        Result::Ok _: false
        Result::Err e: eq e message
    let text_ok match cstr_to_str_bounded_result p limit:
        Result::Ok _: false
        Result::Err e: eq e message
    and length_ok text_ok

fn main %impure fn void i32 \void:
    let p string_data_ptr "Aあ\0"
    let zero both_fail p 0 "cliarg.cstr_len empty bound"
    let negative both_fail p -1 "cliarg.cstr_len empty bound"
    let short both_fail p 4 "cliarg.cstr_len missing nul terminator"
    let absent both_fail string_data_ptr "abc" 3 "cliarg.cstr_len missing nul terminator"
    let count_ok match cstr_len_bounded_result p 5:
        Result::Ok n: eq n 4
        Result::Err _: false
    let text_ok match cstr_to_str_bounded_result p 5:
        Result::Ok s: eq s "Aあ"
        Result::Err _: false
    let empty match cstr_to_str_bounded_result string_data_ptr "\0" 1:
        Result::Ok s: eq s ""
        Result::Err _: false
    if and and and zero negative and short absent and and count_ok text_ok empty 0 1
```

## cstr_scan_distinguishes_an_incomplete_sequence_from_a_missing_terminator

走査は先頭の NUL で終了する。NUL を含まない範囲では走査の失敗を報告する。
NUL より前の UTF-8 が不完全な場合、バイト数の取得は成功し、文字列への変換は失敗する。

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std
#import "std/env/cliarg/cstr" as *
#import "alloc/string/storage" as { string_data_ptr }
#import "alloc/string" as *
#import "core/mem" as *
#import "core/math" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let embedded string_data_ptr "前\0後"
    let short match cstr_to_str_bounded_result embedded 2:
        Result::Ok _: false
        Result::Err e: eq e "cliarg.cstr_len missing nul terminator"
    let count_ok match cstr_len_bounded_result embedded 7:
        Result::Ok n: eq n 3
        Result::Err _: false
    let first_ok match cstr_to_str_bounded_result embedded 7:
        Result::Ok text: eq text "前"
        Result::Err _: false
    let region %RegionToken u8 unwrap_ok alloc_region 2
    let p region_ptr &region
    unwrap_ok store p 227
    unwrap_ok store %MemPtr u8 unwrap_ok region_ptr_at &region 1 0
    let byte_ok match cstr_len_bounded_result p 2:
        Result::Ok n: eq n 1
        Result::Err _: false
    let invalid match cstr_to_str_bounded_result p 2:
        Result::Ok _: false
        Result::Err e: eq e "string.utf8 truncated sequence"
    unwrap_ok dealloc_region region
    if and and short count_ok and first_ok and byte_ok invalid 0 1
```

## cstr_nonpositive_limit_requires_no_initialized_bytes

読み取り上限が 0 または負の場合、先頭の 1 バイトにもアクセスせずにエラーを返す。

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std
#import "std/env/cliarg/cstr" as *
#import "alloc/string" as *
#import "core/mem" as *
#import "core/math" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 1
    let p region_ptr &region
    let zero match cstr_len_bounded_result p 0:
        Result::Ok _: false
        Result::Err e: eq e "cliarg.cstr_len empty bound"
    let negative match cstr_to_str_bounded_result p -1:
        Result::Ok _: false
        Result::Err e: eq e "cliarg.cstr_len empty bound"
    unwrap_ok dealloc_region region
    if and zero negative 0 1
```
