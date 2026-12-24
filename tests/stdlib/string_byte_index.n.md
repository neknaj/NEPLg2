# バイト位置の検査対象

## byte_index_rejects_a_different_string

`"AZ"` の添字 1 は有効だが、`"A"` の末尾を越える。読み出し時に別の文字列を指定する呼び出しを拒否する。

neplg2:test[compile_fail]
diag_code: type.stack.extra_values
```neplg2
#entry main
#target core
#import "alloc/string/byte_index" as *
#import "core/option" as *

fn main %fn void i32 \void:
    match checked_string_byte_index "AZ" 1:
        Option::Some index:
            string_byte_at_checked "A" index
        Option::None:
            0
```

## byte_index_preserves_the_checked_string

変数を再代入しても検査済みのバイト位置は元の文字列を参照する。

neplg2:test
ret: 90
```neplg2
#entry main
#target core
#import "alloc/string/byte_index" as *
#import "core/option" as *

fn main %fn void i32 \void:
    let mut source "AZ"
    let checked checked_string_byte_index source 1
    set source "A"
    match checked:
        Option::Some index:
            string_byte_at_checked index
        Option::None:
            0
```

## byte_index_counts_utf8_bytes

「あ」の UTF-8 符号列は E3 81 82 である。添字 2 は最後のバイトを指す。

neplg2:test
ret: 130
```neplg2
#entry main
#target core
#import "alloc/string/byte_index" as *
#import "core/option" as *

fn main %fn void i32 \void:
    match checked_string_byte_index "あ" 2:
        Option::Some index:
            string_byte_at_checked index
        Option::None:
            0
```

## byte_index_rejects_negative_and_past_end

負の添字、空の文字列の先頭、長さと等しい添字は範囲外である。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#import "alloc/string/byte_index" as *
#import "core/option" as *

fn main %fn void i32 \void:
    match checked_string_byte_index "A" -1:
        Option::Some _:
            0
        Option::None:
            match checked_string_byte_index "" 0:
                Option::Some _:
                    0
                Option::None:
                    match checked_string_byte_index "あ" 3:
                        Option::Some _:
                            0
                        Option::None:
                            1
```
