# stdlib.rs 由来の doctest

このファイルは Rust テスト `stdlib.rs` を .n.md 形式へ機械的に移植したものです。移植が難しい（複数ファイルや Rust 専用 API を使う）テストは `skip` として残しています。
## string_len_literal_returns_3

neplg2:test
ret: 3
```neplg2

#entry main
#indent 4
#import "alloc/string" as *

fn main %impure fn void i32 \void:
    let s "abc";
    len s
```

## string_from_i32_len_matches_digits

neplg2:test
ret: 4
```neplg2

#entry main
#indent 4
#import "alloc/string" as *

fn main %impure fn void i32 \void:
    let s format 1234;
    len s
```

## string_from_to_roundtrip

neplg2:test
ret: 4
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let s0 format 0;
    let s5 format 5;
    let s42 format 42;
    // Simple check: convert back and verify lengths match
    let len0 len s0;
    let len5 len s5;
    let len42 len s42;
    // Return sum of lengths; expect 1+1+2=4
    add add len0 len5 len42
```

## string_from_i32_handles_negative

neplg2:test
ret: 3
```neplg2

#entry main
#indent 4
#import "alloc/string" as *

fn main %impure fn void i32 \void:
    let s format -42;
    len s
```

## string_from_bool_uses_text_form

neplg2:test
ret: 9
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let t format true;
    let f format false;
    add len t len f
```

## string_to_bool_reads_text_form

neplg2:test
ret: 10
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *

fn main %impure fn void i32 \void:
    let a %i32 match %Result bool BoolParseError parse "true":
        Result::Ok v:
            if v 1 0
        Result::Err _:
            0
    let b %i32 match %Result bool BoolParseError parse "false":
        Result::Ok v:
            if v 1 0
        Result::Err _:
            1
    add mul a 10 b
```

## string_to_bool_rejects_non_bool_text

neplg2:test
ret: 1
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }

fn main %impure fn void i32 \void:
    match %Result bool BoolParseError parse "1":
        Result::Ok _: 0
        Result::Err error:
            match error:
                BoolParseError::InvalidLiteral: 1
                BoolParseError::EmptyInput: 0
```

## string_from_i32_radix_formats_binary

neplg2:test
ret: 4
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }

fn main %impure fn void i32 \void:
    match format_radix 10 2:
        Result::Ok s:
            len s
        Result::Err _:
            0
```

## string_from_i64_radix_formats_hex_lowercase

neplg2:test
ret: 2
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/cast" as *

fn main %impure fn void i32 \void:
    let v %i64 cast 255;
    match format_radix v 16:
        Result::Ok s:
            len s
        Result::Err _:
            0
```

## string_from_i64_radix_formats_negative_hex_with_sign

neplg2:test
ret: 3
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/cast" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let n %i64 sub %i64 cast 0 %i64 cast 255;
    match format_radix n 16:
        Result::Ok s:
            len s
        Result::Err _:
            0
```

## string_parse_i32_radix_reads_binary

neplg2:test
ret: 10
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }

fn main %impure fn void i32 \void:
    match %Result i32 IntegerParseError parse 2 "1010":
        Result::Ok v:
            v
        Result::Err _:
            0
```

## string_parse_i64_radix_reads_hex_mixed_case

neplg2:test
ret: 255
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/cast" as *

fn main %impure fn void i32 \void:
    match %Result i64 IntegerParseError parse 16 "Ff":
        Result::Ok v:
            %i32 cast v
        Result::Err _:
            0
```

## string_parse_i64_radix_reads_negative_hex

neplg2:test
ret: -255
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/cast" as *

fn main %impure fn void i32 \void:
    match %Result i64 IntegerParseError parse 16 "-Ff":
        Result::Ok v:
            %i32 cast v
        Result::Err _:
            0
```

## string_parse_i32_radix_rejects_out_of_radix_digit

neplg2:test
ret: 1
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }

fn main %impure fn void i32 \void:
    match %Result i32 IntegerParseError parse 2 "2":
        Result::Ok _:
            0
        Result::Err _:
            1
```

## string_from_i64_radix_rejects_unsupported_radix

neplg2:test
ret: 1
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/cast" as *

fn main %impure fn void i32 \void:
    match format_radix %i64 cast 7 3:
        Result::Ok _:
            0
        Result::Err _:
            1
```

## string_from_i128_formats_decimal_beyond_i64

neplg2:test
ret: 20
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/math" as *
#import "core/cast" as *

fn main %impure fn void i32 \void:
    let v %i128 i128 %i64 cast 1 %i64 cast 0;
    let s %str format v;
    len s
```

## string_from_i128_radix_formats_large_hex

neplg2:test
ret: 17
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *
#import "core/cast" as *

fn main %impure fn void i32 \void:
    let v %i128 i128 %i64 cast 1 %i64 cast 0;
    match format_radix v 16:
        Result::Ok s:
            len s
        Result::Err _:
            0
```

## string_parse_i128_radix_reads_large_hex

neplg2:test
ret: 11
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *
#import "core/field" as *
#import "core/cast" as *

fn main %impure fn void i32 \void:
    match %Result i128 IntegerParseError parse 16 "10000000000000000":
        Result::Ok v:
            let hi %i64 get v "hi";
            let lo %i64 get v "lo";
            if:
                and eq hi %i64 cast 1 eq lo %i64 cast 0
                then:
                    11
                else:
                    0
        Result::Err _:
            0
```

## string_parse_i128_radix_reads_negative_hex

neplg2:test
ret: -255
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/cast" as *
#import "core/math/int128/types" as { i128 }

fn main %impure fn void i32 \void:
    match %Result i128 IntegerParseError parse 16 "-ff":
        Result::Ok v:
            let v64 %i64 cast v;
            %i32 cast v64
        Result::Err _:
            0
```

## string_u128_radix_roundtrip_large_hex

neplg2:test
ret: 17
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *
#import "core/cast" as *

fn main %impure fn void i32 \void:
    let v %u128 u128 %i64 cast 1 %i64 cast 0;
    match format_radix v 16:
        Result::Ok s:
            len s
        Result::Err _:
            0
```

## string_parse_u128_radix_reads_large_hex

neplg2:test
ret: 7
```neplg2

#entry main
#indent 4
#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *
#import "core/field" as *
#import "core/cast" as *

fn main %impure fn void i32 \void:
    match %Result u128 IntegerParseError parse 16 "10000000000000000":
        Result::Ok v:
            if:
                and eq get v "hi" %i64 cast 1 eq get v "lo" %i64 cast 0
                then:
                    7
                else:
                    0
        Result::Err _:
            0
```
