# string_numeric_overflow.n.md

## string_parse_u128_accepts_max_decimal

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *
#import "core/math/int128/types" as { u128 }
#import "core/result" as { Result }

fn main %impure fn void i32 \void:
    match %Result u128 IntegerParseError parse "340282366920938463463374607431768211455":
        Result::Ok v:
            if eq format v "340282366920938463463374607431768211455" 1 0
        Result::Err _:
            0
```

## string_parse_u128_rejects_max_plus_one_decimal

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *
#import "core/math/int128/types" as { u128 }
#import "core/result" as { Result }

fn main %impure fn void i32 \void:
    match %Result u128 IntegerParseError parse "340282366920938463463374607431768211456":
        Result::Ok _:
            0
        Result::Err error:
            match error:
                IntegerParseError::PositiveOverflow: 1
                _: 0
```

## string_parse_u128_radix_rejects_33_hex_digits

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *
#import "core/math/int128/types" as { u128 }
#import "core/result" as { Result }

fn main %impure fn void i32 \void:
    match %Result u128 IntegerParseError parse 16 "100000000000000000000000000000000":
        Result::Ok _:
            0
        Result::Err error:
            match error:
                IntegerParseError::PositiveOverflow: 1
                _: 0
```

## string_parse_i128_accepts_signed_edges

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *

fn main %impure fn void i32 \void:
    let ok_max %bool match %Result i128 IntegerParseError parse "170141183460469231731687303715884105727":
        Result::Ok v:
            eq format v "170141183460469231731687303715884105727"
        Result::Err _:
            false
    let ok_min %bool match %Result i128 IntegerParseError parse "-170141183460469231731687303715884105728":
        Result::Ok v:
            eq format v "-170141183460469231731687303715884105728"
        Result::Err _:
            false
    if and ok_max ok_min 1 0
```

## string_parse_i128_rejects_signed_overflow_edges

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *

fn main %impure fn void i32 \void:
    let ok_high %bool match %Result i128 IntegerParseError parse "170141183460469231731687303715884105728":
        Result::Ok _:
            false
        Result::Err error:
            match error:
                IntegerParseError::PositiveOverflow: true
                _: false
    let ok_low %bool match %Result i128 IntegerParseError parse "-170141183460469231731687303715884105729":
        Result::Ok _:
            false
        Result::Err error:
            match error:
                IntegerParseError::NegativeOverflow: true
                _: false
    if and ok_high ok_low 1 0
```

## string_parse_i64_accepts_signed_edges

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *

fn main %impure fn void i32 \void:
    let ok_max %bool match %Result i64 IntegerParseError parse "9223372036854775807":
        Result::Ok v:
            eq format v "9223372036854775807"
        Result::Err _:
            false
    let ok_min %bool match %Result i64 IntegerParseError parse "-9223372036854775808":
        Result::Ok v:
            eq format v "-9223372036854775808"
        Result::Err _:
            false
    if and ok_max ok_min 1 0
```

## string_parse_i64_rejects_signed_overflow_edges

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *

fn main %impure fn void i32 \void:
    let ok_high %bool match %Result i64 IntegerParseError parse "9223372036854775808":
        Result::Ok _:
            false
        Result::Err error:
            match error:
                IntegerParseError::PositiveOverflow: true
                _: false
    let ok_low %bool match %Result i64 IntegerParseError parse "-9223372036854775809":
        Result::Ok _:
            false
        Result::Err error:
            match error:
                IntegerParseError::NegativeOverflow: true
                _: false
    if and ok_high ok_low 1 0
```

## string_parse_i32_rejects_wrapped_huge_input

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *
#import "core/result" as { Result }
#import "core/math" as *

fn main %impure fn void i32 \void:
    let ok_high %bool match %Result i32 IntegerParseError parse "2147483648":
        Result::Ok _:
            false
        Result::Err error:
            match error:
                IntegerParseError::PositiveOverflow: true
                _: false
    let ok_huge %bool match %Result i32 IntegerParseError parse "340282366920938463463374607431768211456":
        Result::Ok _:
            false
        Result::Err error:
            match error:
                IntegerParseError::PositiveOverflow: true
                _: false
    if and ok_high ok_huge 1 0
```
