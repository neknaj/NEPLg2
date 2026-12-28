# 文字列からバイト範囲を複製する

範囲の両端を UTF-8 の文字境界に限定する。元の文字列を変更せず、選択したバイトを順に取り出せる。

## 多バイト文字と空の範囲

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#import "alloc/io/bytebuf" as *
#import "alloc/diag/error" as *
#import "core/result" as *
#import "core/traits/eq" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let text "Aあ𠮷B"
    let buf unwrap_ok from_str_range text 1 8
    assert eq 7 len &buf
    assert eq "あ𠮷" unwrap_ok from_utf8 &buf 0 7
    let n len &buf
    free buf
    let empty_buffer unwrap_ok from_str_range text 9 9
    assert eq 0 len &empty_buffer
    free empty_buffer
    assert eq "Aあ𠮷B" text
    n
```

## 文字の途中、逆転した範囲、上限を超える終端

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/io/bytebuf" as *
#import "alloc/diag/error" as *
#import "core/result" as *
#import "core/traits/eq" as *
#import "core/test" as *

fn rejected %fn Result ByteBuf StdErrorKind fn str bool \value\expected:
    match value:
        Result::Err kind: eq std_error_kind_str kind expected
        Result::Ok buf:
            free buf
            false

fn main %fn void i32 \void:
    assert rejected from_str_range "Aあ𠮷B" 2 4 "InvalidUtf8"
    assert rejected from_str_range "Aあ𠮷B" 1 6 "InvalidUtf8"
    assert rejected from_str_range "Aあ𠮷B" 3 3 "InvalidUtf8"
    assert rejected from_str_range "Aあ𠮷B" 4 1 "IndexOutOfBounds"
    assert rejected from_str_range "Aあ𠮷B" -1 1 "IndexOutOfBounds"
    assert rejected from_str_range "Aあ𠮷B" 0 2147483647 "IndexOutOfBounds"
    0
```

## 同じバイト列、末尾の差、長さの差、空の列

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#import "alloc/io/bytebuf" as *
#import "core/traits/eq" as *
#import "core/math/bool" as *
#import "core/result" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let a unwrap_ok from_str_range "Aあ𠮷B" 1 8
    let b unwrap_ok from_str_range "あ𠮷" 0 7
    let c unwrap_ok from_str_range "あ𠮸" 0 7
    let empty_buffer empty
    assert eq &a &b
    assert eq &b "あ𠮷"
    assert not eq &a &c
    assert not eq &a &empty_buffer
    assert not eq &c "あ𠮷"
    assert not eq &a "あ"
    assert eq &empty_buffer ""
    let other_empty empty
    assert eq &empty_buffer &other_empty
    assert not eq &empty_buffer &a
    assert eq &empty_buffer &empty_buffer
    free other_empty
    let n len &a
    free empty_buffer
    free c
    free b
    free a
    n
```
