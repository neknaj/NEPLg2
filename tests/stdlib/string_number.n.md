# 数値の区間と符号

`NumberText` の区間は符号と基数の接頭辞を含まない。整数の基数は省略すると 10 になる。
同じ区間から得る型は、`parse` の結果に対する型注釈で選択する。整数のエラーは `IntegerParseError` で区別する。

## UTF-8 の文字列から十進数を取り出す

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#import "alloc/string" as *
#import "core/math" as *
#import "core/cast" as *
#import "core/result" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let digits NumberText "前42𠮷" 3 5 false
    let integer %Result i32 IntegerParseError parse digits
    let single %Result f32 i32 parse digits
    let wide %Result f64 i32 parse digits
    assert eq (unwrap_ok single) 42.0
    assert eq (unwrap_ok wide) (%f64 cast 42)
    let exponent %Result f64 i32 parse (NumberText "前.42e+2後" 3 9 true)
    assert eq (unwrap_ok exponent) (%f64 cast -42)
    unwrap_ok integer
```

## 基数別の上限と下限、符号、桁あふれ

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string" as *
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn error_name %fn IntegerParseError str \error:
    match error:
        IntegerParseError::InvalidRadix _: "invalid radix"
        IntegerParseError::InvalidRange: "invalid range"
        IntegerParseError::EmptyInput: "empty input"
        IntegerParseError::SignWithoutDigits: "missing digits"
        IntegerParseError::UnexpectedPrefix _: "unexpected prefix"
        IntegerParseError::InvalidDigit _: "invalid digit"
        IntegerParseError::PositiveOverflow: "positive overflow"
        IntegerParseError::NegativeOverflow: "negative overflow"
        IntegerParseError::NegativeUnsigned: "negative unsigned"

fn signed_limits %fn i32 fn str fn str fn str unit \radix\max\magnitude\more:
    let read_i32 %fn i32 fn NumberText Result i32 IntegerParseError @parse
    let large NumberText max 0 (len max) false
    let low NumberText magnitude 0 (len magnitude) true
    assert eq (unwrap_ok read_i32 radix large) 2147483647
    assert eq (unwrap_ok read_i32 radix low) -2147483648
    assert eq (error_name unwrap_err read_i32 radix (NumberText magnitude 0 (len magnitude) false)) "positive overflow"
    assert eq (error_name unwrap_err read_i32 radix (NumberText more 0 (len more) true)) "negative overflow"

fn main %fn void i32 \void:
    let read_i32 %fn i32 fn NumberText Result i32 IntegerParseError @parse
    signed_limits 2 "1111111111111111111111111111111" "10000000000000000000000000000000" "10000000000000000000000000000001"
    signed_limits 8 "17777777777" "20000000000" "20000000001"
    signed_limits 10 "2147483647" "2147483648" "2147483649"
    signed_limits 16 "7ffffFFF" "80000000" "80000001"
    assert eq (unwrap_ok read_i32 16 (NumberText "-0x2a" 3 5 true)) -42
    assert eq (unwrap_ok to_i32_range "前-42後" 3 6) -42
    assert eq (unwrap_ok to_i32_radix "-80000000" 16) -2147483648
    assert eq (unwrap_err to_i32 "+42") 1
    assert eq (unwrap_err to_i32 "-") 1
    assert eq (unwrap_err to_i32 "2147483648") 1
    assert eq (error_name unwrap_err read_i32 3 (NumberText "2" 0 1 false)) "invalid radix"
    assert eq (error_name unwrap_err read_i32 2 (NumberText "102" 0 3 false)) "invalid digit"
    assert eq (error_name unwrap_err read_i32 8 (NumberText "08" 0 2 false)) "invalid digit"
    assert eq (error_name unwrap_err read_i32 16 (NumberText "0x1" 0 3 false)) "unexpected prefix"
    assert eq (error_name unwrap_err read_i32 16 (NumberText "g" 0 1 false)) "invalid digit"
    assert eq (error_name unwrap_err read_i32 10 (NumberText "9" 1 1 false)) "empty input"
    assert eq (error_name unwrap_err read_i32 10 (NumberText "-" 1 1 true)) "missing digits"
    assert eq (error_name unwrap_err read_i32 10 (NumberText "+" 0 1 false)) "missing digits"
    assert eq (error_name unwrap_err read_i32 10 (NumberText "1" -1 1 false)) "invalid range"
    assert eq (error_name unwrap_err read_i32 10 (NumberText "前1" 1 4 false)) "invalid range"
    assert eq (error_name unwrap_err read_i32 10 (NumberText "1後" 0 2 false)) "invalid range"
    assert eq (error_name unwrap_err read_i32 10 (NumberText "2147483648x" 0 11 false)) "invalid digit"
    assert eq (error_name unwrap_err read_i32 10 (NumberText "2147483649x" 0 11 false)) "positive overflow"
    assert eq (unwrap_ok read_i32 16 (NumberText "0b" 0 2 false)) 11
    0
```

## 範囲外の添字、空区間、文字の途中、区間内の符号

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string" as *
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn rejected %fn NumberText unit \digits:
    let integer %Result i32 IntegerParseError parse digits
    let single %Result f32 i32 parse digits
    let wide %Result f64 i32 parse digits
    assert is_err integer
    assert eq (unwrap_err single) 1
    assert eq (unwrap_err wide) 1

fn main %fn void i32 \void:
    rejected NumberText "42" -1 1 false
    rejected NumberText "42" 1 1 false
    rejected NumberText "42" 1 0 false
    rejected NumberText "42" 0 2147483647 true
    rejected NumberText "前42後" 1 5 false
    rejected NumberText "前42後" 3 6 false
    rejected NumberText "-42" 0 3 true
    rejected NumberText "42 " 0 3 false
    rejected NumberText "42x" 0 3 false
    rejected NumberText "" 0 0 false
    0
```

## 診断の位置は入力文字列の先頭から測った UTF-8 の半開区間である

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string" as *
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *

fn invalid %fn i32 fn NumberText fn i32 fn i32 bool \base\digits\start\end:
    let read_i32 %fn i32 fn NumberText Result i32 IntegerParseError @parse
    match unwrap_err read_i32 base digits:
        IntegerParseError::InvalidDigit digit:
            and (eq digit.radix base) and (eq digit.start start) (eq digit.end end)
        _: false

fn main %fn void i32 \void:
    let read_i32 %fn i32 fn NumberText Result i32 IntegerParseError @parse
    assert invalid 2 (NumberText "前0b102後" 5 8 false) 7 8
    assert invalid 8 (NumberText "前0o78後" 5 7 true) 6 7
    assert invalid 10 (NumberText "前42雪後" 3 8 false) 5 8
    assert invalid 16 (NumberText "前-0xff𠮷後" 6 12 true) 8 12
    assert invalid 16 (NumberText "前00é後" 3 7 true) 5 7
    let bad_base unwrap_err read_i32 17 (NumberText "42" 0 2 false)
    let bad_prefix unwrap_err read_i32 10 (NumberText "前0x42" 3 7 false)
    let rejected match bad_base:
        IntegerParseError::InvalidRadix base: eq base 17
        _: false
    let marked match bad_prefix:
        IntegerParseError::UnexpectedPrefix digit:
            and (eq digit.radix 10) and (eq digit.start 4) (eq digit.end 5)
        _: false
    assert and rejected marked
    0
```

## 整数の型を指定した解析

同じ入力を `u8`、`i32`、`i64`、`u128`、`i128` で解析する。関数値の型で候補を選んだ場合と直接呼び出した場合の結果を比較する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "core/str/number" as *
#import "core/str/integer/parse" as *
#import "core/math" as *
#import "core/cast" as *
#import "core/result" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let digits NumberText "前ff後" 3 5 false
    let byte %Result u8 IntegerParseError parse 16 digits
    let word %Result i32 IntegerParseError parse 16 digits
    let signed %Result i64 IntegerParseError parse 16 digits
    let unsigned %Result u128 IntegerParseError parse 16 digits
    let wide %Result i128 IntegerParseError parse 16 digits
    let parse_signed %fn i32 fn NumberText Result i64 IntegerParseError @parse
    let parse_unsigned %fn NumberText Result u128 IntegerParseError @parse
    let decimal NumberText "255" 0 3 false
    let low unwrap_ok unsigned
    let other unwrap_ok (parse_unsigned decimal)
    let positive unwrap_ok wide
    assert eq (unwrap_ok byte) (%u8 cast 255)
    assert eq (unwrap_ok word) 255
    assert eq (unwrap_ok signed) (unwrap_ok (parse_signed 16 digits))
    assert eq low.lo other.lo
    assert eq positive.lo (%i64 cast 255)
    assert eq positive.hi (%i64 cast 0)
    0
```

## 負号と桁あふれ

負号を指定した符号なし整数は 0 でも拒否する。符号付き整数の下限は絶対値が上限を 1 超えるため、符号ごとに判定する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "core/str/integer/parse" as *
#import "core/str/number" as *
#import "core/result" as *
#import "core/math" as *
#import "core/cast" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let zero NumberText "-0" 1 2 true
    let bad %Result u128 IntegerParseError parse zero
    let rejected match unwrap_err bad:
        IntegerParseError::NegativeUnsigned: true
        _: false
    assert rejected
    let low %Result i64 IntegerParseError parse (NumberText "9223372036854775808" 0 19 true)
    assert eq (unwrap_ok low) (shl (%i64 cast 1) (%i64 cast 63))
    let high %Result i64 IntegerParseError parse (NumberText "9223372036854775808" 0 19 false)
    let overflow match unwrap_err high:
        IntegerParseError::PositiveOverflow: true
        _: false
    assert overflow
    let wide %Result i128 IntegerParseError parse (NumberText "170141183460469231731687303715884105729" 0 39 true)
    let negative match unwrap_err wide:
        IntegerParseError::NegativeOverflow: true
        _: false
    assert negative
    assert eq (unwrap_err (to_u128 "-0")) 1
    assert eq (unwrap_err (to_i64 "9223372036854775808")) 1
    0
```

## 戻り値の型を特定できない場合の診断

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#import "alloc/string" as *

fn main %fn void i32 \void:
    let value parse (NumberText "42" 0 2 false)
    0
```
