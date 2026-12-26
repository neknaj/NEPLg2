# JSON と HTML のエスケープ

## escape_retains_utf8_and_checks_byte_endpoints

`"aあb"` の「あ」はバイト位置 1 から始まり、次の「b」は位置 4 から始まる。開始位置と終了位置には UTF-8 の文字境界を指定する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string/builder" as *
#import "alloc/encoding/json/escape" as json
#import "nm/html_escape" as html
#import "core/math" as *
#import "core/str" as *
#import "core/result" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let line:
        string_builder_empty
        |> json::quote "あ\x00😀"
        |> html::escape "aあ<b" add 0 1 5
        |> json::escape "a\té" 1 5
        |> sb_build
    assert eq line "\"あ\\u0000😀\"あ&lt;\\té"
    assert eq "" json::escape ""
    assert eq "\"\"" json::quote ""
    assert eq "&lt;&amp;&gt;" html::escape "<&>"
    assert eq "" sb_build html::escape string_builder_empty "あ" 3 3
    0
```

## escape_rejects_misaligned_reversed_and_outside_ranges

開始位置または終了位置が不正なときはビルダーを解放し、エラーを返す。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string/builder" as *
#import "alloc/encoding/json/escape" as json
#import "nm/html_escape" as html
#import "core/result" as *
#import "core/str" as *
#import "core/test" as *

fn rejected %fn Result StringBuilder StdErrorKind fn str bool \r\expected:
    match r:
        Result::Err e:
            eq (std_error_kind_str e) expected
        Result::Ok sb:
            string_builder_free sb
            false

fn main %fn void i32 \void:
    assert rejected json::try_escape string_builder_new "aあb" 2 5 "InvalidUtf8"
    assert rejected html::try_escape string_builder_new "aあb" 0 3 "InvalidUtf8"
    assert rejected json::try_escape string_builder_new "aあb" 4 1 "IndexOutOfBounds"
    assert rejected html::try_escape string_builder_new "aあb" -1 0 "IndexOutOfBounds"
    assert rejected json::try_escape string_builder_new "aあb" 1 2147483647 "IndexOutOfBounds"
    0
```
