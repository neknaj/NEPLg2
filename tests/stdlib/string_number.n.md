# 数値の区間と符号

`NumberText` の区間は符号と基数の接頭辞を含まない。整数の基数は省略すると 10 になる。
同じ区間から得る型は、`parse` の結果に対する型注釈で選択する。
整数の解析には `IntegerParseError`、浮動小数点数の解析には `FloatParseError` を用いる。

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
    let single %Result f32 FloatParseError parse digits
    let wide %Result f64 FloatParseError parse digits
    assert eq unwrap_ok single 42.0
    assert eq unwrap_ok wide %f64 cast 42
    let exponent %Result f64 FloatParseError parse NumberText "前.42e+2後" 3 9 true
    assert eq unwrap_ok exponent %f64 cast -42
    let read %fn str Result f32 FloatParseError parse
    let read_range %fn NumberText Result f64 FloatParseError parse
    assert eq unwrap_ok read "-.42e+2" -42.0
    assert eq unwrap_ok read_range number_text "前-.42e+2後" 3 10 %f64 cast -42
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
    let read %fn i32 fn NumberText Result i32 IntegerParseError parse
    let large NumberText max 0 len max false
    let low NumberText magnitude 0 len magnitude true
    assert eq unwrap_ok read radix large 2147483647
    assert eq unwrap_ok read radix low -2147483648
    assert eq error_name unwrap_err read radix NumberText magnitude 0 len magnitude false "positive overflow"
    assert eq error_name unwrap_err read radix NumberText more 0 len more true "negative overflow"

fn main %fn void i32 \void:
    let read %fn i32 fn NumberText Result i32 IntegerParseError parse
    signed_limits 2 "1111111111111111111111111111111" "10000000000000000000000000000000" "10000000000000000000000000000001"
    signed_limits 8 "17777777777" "20000000000" "20000000001"
    signed_limits 10 "2147483647" "2147483648" "2147483649"
    signed_limits 16 "7ffffFFF" "80000000" "80000001"
    assert eq unwrap_ok read 16 NumberText "-0x2a" 3 5 true -42
    let text "前-42後"
    assert eq unwrap_ok read 10 number_text text 3 6 -42
    assert eq unwrap_ok read 10 number_text text 4 6 42
    assert eq error_name unwrap_err read 10 number_text text 3 3 "empty input"
    assert eq error_name unwrap_err read 10 number_text text 3 4 "missing digits"
    assert eq error_name unwrap_err read 10 number_text text 1 6 "invalid range"
    assert eq error_name unwrap_err read 10 number_text text 3 7 "invalid range"
    assert eq error_name unwrap_err read 10 number_text text 6 3 "invalid range"
    assert eq error_name unwrap_err read 10 number_text text -1 6 "invalid range"
    assert eq error_name unwrap_err read 10 number_text text 3 2147483647 "invalid range"
    assert eq error_name unwrap_err read 10 number_text "+1" 0 2 "invalid digit"
    assert eq error_name unwrap_err read 16 number_text "-0x2a" 0 5 "unexpected prefix"
    assert eq unwrap_ok %Result i32 IntegerParseError parse number_text text 3 6 -42
    assert eq error_name unwrap_err %Result i32 IntegerParseError parse number_text text 3 7 "invalid range"
    assert eq error_name unwrap_err %Result i32 IntegerParseError parse number_text text 6 3 "invalid range"
    assert eq unwrap_ok %Result i32 IntegerParseError parse 16 "-80000000" -2147483648
    let plus match unwrap_err %Result i32 IntegerParseError parse "+42":
        IntegerParseError::InvalidDigit digit:
            and eq digit.radix 10 and eq digit.start 0 eq digit.end 1
        _: false
    assert plus
    assert eq error_name unwrap_err %Result i32 IntegerParseError parse "-" "missing digits"
    assert eq error_name unwrap_err %Result i32 IntegerParseError parse "2147483648" "positive overflow"
    assert eq error_name unwrap_err read 3 NumberText "2" 0 1 false "invalid radix"
    assert eq error_name unwrap_err read 2 NumberText "102" 0 3 false "invalid digit"
    assert eq error_name unwrap_err read 8 NumberText "08" 0 2 false "invalid digit"
    assert eq error_name unwrap_err read 16 NumberText "0x1" 0 3 false "unexpected prefix"
    assert eq error_name unwrap_err read 16 NumberText "g" 0 1 false "invalid digit"
    assert eq error_name unwrap_err read 10 NumberText "9" 1 1 false "empty input"
    assert eq error_name unwrap_err read 10 NumberText "-" 1 1 true "missing digits"
    assert eq error_name unwrap_err read 10 NumberText "+" 0 1 false "missing digits"
    assert eq error_name unwrap_err read 10 NumberText "1" -1 1 false "invalid range"
    assert eq error_name unwrap_err read 10 NumberText "前1" 1 4 false "invalid range"
    assert eq error_name unwrap_err read 10 NumberText "1後" 0 2 false "invalid range"
    assert eq error_name unwrap_err read 10 NumberText "2147483648x" 0 11 false "invalid digit"
    assert eq error_name unwrap_err read 10 NumberText "2147483649x" 0 11 false "positive overflow"
    assert eq unwrap_ok read 16 NumberText "0b" 0 2 false 11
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

fn same_error %fn IntegerParseError fn FloatParseError bool \integer\floating:
    match integer:
        IntegerParseError::InvalidRange:
            match floating:
                FloatParseError::InvalidRange: true
                _: false
        IntegerParseError::EmptyInput:
            match floating:
                FloatParseError::EmptyInput: true
                _: false
        IntegerParseError::InvalidDigit digit:
            match floating:
                FloatParseError::InvalidCharacter span:
                    and eq span.start digit.start eq span.end digit.end
                _: false
        _: false

fn rejected %fn NumberText IntegerParseError \digits:
    let integer unwrap_err %Result i32 IntegerParseError parse digits
    let single unwrap_err %Result f32 FloatParseError parse digits
    let wide unwrap_err %Result f64 FloatParseError parse digits
    assert same_error integer single
    assert same_error integer wide
    integer

fn invalid_range %fn NumberText bool \digits:
    match rejected digits:
        IntegerParseError::InvalidRange: true
        _: false

fn empty_body %fn NumberText bool \digits:
    match rejected digits:
        IntegerParseError::EmptyInput: true
        _: false

fn invalid_digit %fn NumberText fn i32 bool \digits\position:
    match rejected digits:
        IntegerParseError::InvalidDigit digit:
            and eq digit.radix 10 and eq digit.start position eq digit.end add position 1
        _: false

fn main %fn void i32 \void:
    assert invalid_range NumberText "42" -1 1 false
    assert empty_body NumberText "42" 1 1 false
    assert invalid_range NumberText "42" 1 0 false
    assert invalid_range NumberText "42" 0 2147483647 true
    assert invalid_range NumberText "前42後" 1 5 false
    assert invalid_range NumberText "前42後" 3 6 false
    assert invalid_digit NumberText "-42" 0 3 true 0
    assert invalid_digit NumberText "42 " 0 3 false 2
    assert invalid_digit NumberText "42x" 0 3 false 2
    assert empty_body NumberText "" 0 0 false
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
    let read %fn i32 fn NumberText Result i32 IntegerParseError parse
    match unwrap_err read base digits:
        IntegerParseError::InvalidDigit digit:
            and eq digit.radix base and eq digit.start start eq digit.end end
        _: false

fn main %fn void i32 \void:
    let read %fn i32 fn NumberText Result i32 IntegerParseError parse
    assert invalid 2 NumberText "前0b102後" 5 8 false 7 8
    assert invalid 8 NumberText "前0o78後" 5 7 true 6 7
    assert invalid 10 NumberText "前42雪後" 3 8 false 5 8
    assert invalid 10 number_text "前-42雪後" 3 9 6 9
    assert invalid 16 NumberText "前-0xff𠮷後" 6 12 true 8 12
    assert invalid 16 NumberText "前00é後" 3 7 true 5 7
    let bad_base unwrap_err read 17 NumberText "42" 0 2 false
    let bad_prefix unwrap_err read 10 NumberText "前0x42" 3 7 false
    let rejected match bad_base:
        IntegerParseError::InvalidRadix base: eq base 17
        _: false
    let marked match bad_prefix:
        IntegerParseError::UnexpectedPrefix digit:
            and eq digit.radix 10 and eq digit.start 4 eq digit.end 5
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
    let parse_signed %fn i32 fn NumberText Result i64 IntegerParseError parse
    let parse_unsigned %fn NumberText Result u128 IntegerParseError parse
    let decimal NumberText "255" 0 3 false
    let low unwrap_ok unsigned
    let other unwrap_ok parse_unsigned decimal
    let positive unwrap_ok wide
    assert eq unwrap_ok byte %u8 cast 255
    assert eq unwrap_ok word 255
    assert eq unwrap_ok signed unwrap_ok parse_signed 16 digits
    assert eq low.lo other.lo
    assert eq positive.lo %i64 cast 255
    assert eq positive.hi %i64 cast 0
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
    let low %Result i64 IntegerParseError parse NumberText "9223372036854775808" 0 19 true
    assert eq unwrap_ok low shl %i64 cast 1 %i64 cast 63
    let high %Result i64 IntegerParseError parse NumberText "9223372036854775808" 0 19 false
    let overflow match unwrap_err high:
        IntegerParseError::PositiveOverflow: true
        _: false
    assert overflow
    let wide %Result i128 IntegerParseError parse NumberText "170141183460469231731687303715884105729" 0 39 true
    let negative match unwrap_err wide:
        IntegerParseError::NegativeOverflow: true
        _: false
    assert negative
    let unsigned_text match unwrap_err %Result u128 IntegerParseError parse "-0":
        IntegerParseError::NegativeUnsigned: true
        _: false
    let overflow_text match unwrap_err %Result i64 IntegerParseError parse "9223372036854775808":
        IntegerParseError::PositiveOverflow: true
        _: false
    assert and unsigned_text overflow_text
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
    let value parse NumberText "42" 0 2 false
    0
```

## 文字列を解析する式の戻り値

同じ文字列が `i32` の上限を超える場合にも、`i64` として正確に解析できる。
式の型注釈、関数の戻り値、関数値の型、パイプ全体の期待型から同じ実装を選択する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/str/integer/parse" as *
#import "core/str/number" as *
#import "core/math" as *
#import "core/cast" as *
#import "core/result" as *
#import "core/test" as *

fn signed %fn str Result i64 IntegerParseError \text:
    parse text

fn main %fn void i32 \void:
    let text "2147483648"
    assert and is_err %Result i32 IntegerParseError parse text is_ok %Result i64 IntegerParseError parse text
    let overflow match unwrap_err %Result i32 IntegerParseError parse text:
        IntegerParseError::PositiveOverflow: true
        _: false
    assert overflow
    let expected add %i64 cast 2147483647 %i64 cast 1
    assert eq unwrap_ok %Result i64 IntegerParseError parse text expected
    assert eq unwrap_ok %Result i64 IntegerParseError parse %str text expected
    assert eq unwrap_ok %Result i64 IntegerParseError parse %i32 16 %str "80000000" expected
    assert eq unwrap_ok %Result i64 IntegerParseError parse %NumberText number_text text 0 10 expected
    let nested %i64 unwrap_ok parse text
    let piped %Result i64 IntegerParseError:
        text
        |> parse
    assert eq nested expected
    assert eq unwrap_ok piped expected
    assert eq unwrap_ok signed text expected
    let decimal %fn str Result i64 IntegerParseError @parse
    let hexadecimal %fn i32 fn str Result i64 IntegerParseError parse
    assert eq unwrap_ok decimal text expected
    assert eq unwrap_ok hexadecimal 16 "80000000" expected
    assert eq unwrap_ok %Result i64 IntegerParseError parse NumberText text 0 10 false expected
    0
```

## 利用側の型に対する整数の解析

`Count` は `i32` の範囲を持つ独自型である。`ParseInteger` を実装すると、`str` と `NumberText` のいずれからも値を取得できる。
`convert` の仮引数の型と `read` の戻り値の型は、ともに `parse` の実装を指定する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/str/integer/parse" as *
#import "core/str/number" as *
#import "core/str/float/parse" as *
#import "core/traits/eq" as *
#import "core/result" as *
#import "core/test" as *

struct Count:
    value %i32

impl ParseInteger for Count:
    fn parse %fn i32 fn NumberText Result Count IntegerParseError \radix\digits:
        match %Result i32 IntegerParseError parse radix digits:
            Result::Ok value: Result::Ok Count value
            Result::Err error: Result::Err error

fn read <.T: ParseInteger> %fn str Result .T IntegerParseError \text:
    parse text

fn convert %fn fn str Result Count IntegerParseError fn str Result Count IntegerParseError \parser\text:
    parser text

fn overflow %fn Result Count IntegerParseError bool \parsed:
    match unwrap_err parsed:
        IntegerParseError::PositiveOverflow: true
        _: false

fn main %fn void i32 \void:
    let direct unwrap_ok convert parse "42"
    assert eq direct.value 42
    let count unwrap_ok %Result Count IntegerParseError read "42"
    let from_hex %fn i32 fn str Result Count IntegerParseError parse
    let hex unwrap_ok from_hex 16 "2a"
    assert eq count.value 42
    assert eq hex.value 42
    assert overflow parse "2147483648"
    assert overflow parse NumberText "2147483648" 0 10 false
    0
```

## 基数、符号と失敗時の戻り値

整数の `parse` は、`str` と `NumberText` のいずれを受け取る場合も `IntegerParseError` に原因を保持する。
不正な桁の位置は元の文字列の先頭から数えたバイト数で表す。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#import "alloc/string" as *
#import "core/math" as *
#import "core/cast" as *
#import "core/result" as *
#import "core/test" as *

fn invalid_digit %fn IntegerParseError fn i32 fn i32 fn i32 bool \error\base\start\end:
    match error:
        IntegerParseError::InvalidDigit digit:
            and eq digit.radix base and eq digit.start start eq digit.end end
        _: false

fn main %fn void i32 \void:
    assert eq unwrap_ok %Result u8 IntegerParseError parse 16 "Ff" %u8 cast 255
    let overflow match unwrap_err %Result u8 IntegerParseError parse "256":
        IntegerParseError::PositiveOverflow: true
        _: false
    let negative match unwrap_err %Result u8 IntegerParseError parse "-0":
        IntegerParseError::NegativeUnsigned: true
        _: false
    assert and overflow negative
    assert eq unwrap_ok %Result i32 IntegerParseError parse "-0" 0
    let empty match unwrap_err %Result i32 IntegerParseError parse "":
        IntegerParseError::EmptyInput: true
        _: false
    let sign match unwrap_err %Result i64 IntegerParseError parse "-":
        IntegerParseError::SignWithoutDigits: true
        _: false
    let radix match unwrap_err %Result i128 IntegerParseError parse 17 "10":
        IntegerParseError::InvalidRadix base: eq base 17
        _: false
    assert and empty and sign radix
    assert invalid_digit unwrap_err %Result i64 IntegerParseError parse "+42" 10 0 1
    assert invalid_digit unwrap_err %Result i64 IntegerParseError parse "--" 10 1 2
    assert invalid_digit unwrap_err %Result i32 IntegerParseError parse 16 number_text "前-+後" 3 5 16 4 5
    assert invalid_digit unwrap_err %Result u128 IntegerParseError parse 2 "102" 2 2 3
    assert invalid_digit unwrap_err %Result i32 IntegerParseError parse 16 "1雪" 16 1 4
    assert invalid_digit unwrap_err %Result i32 IntegerParseError parse 16 NumberText "1雪" 0 4 false 16 1 4
    0
```

## 文字列だけでは整数型を特定できない

neplg2:test[compile_fail]
diag_code: type.generic_call.unresolved_type_args
```neplg2
#entry main
#target core
#import "core/str/integer/parse" as *

fn main %fn void i32 \void:
    let value parse "42"
    0
```

## 基数を指定した場合も整数型を特定する必要がある

neplg2:test[compile_fail]
diag_code: type.generic_call.unresolved_type_args
```neplg2
#entry main
#target core
#import "alloc/string" as *

fn main %fn void i32 \void:
    let value parse 16 "ff"
    0
```

## 整数型の制約を満たさない戻り値

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#target core
#import "core/str/integer/parse" as *
#import "core/result" as *

fn main %fn void i32 \void:
    if is_ok %Result f32 IntegerParseError parse "42" 1 0
```

## 文字列全体の整数解析に数値のエラー型を指定すると拒否する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#import "core/str/integer/parse" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let value %Result i32 i32 parse "42"
    if is_ok value 1 0
```

## 区間の整数解析に数値のエラー型を指定すると拒否する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#import "core/str/integer/parse" as *
#import "core/str/number" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let value %Result i32 i32 parse number_text "42" 0 2
    if is_ok value 1 0
```

## 文字列を受け取る関数値のエラー型

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#import "core/str/integer/parse" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let read %fn str Result i32 i32 parse
    if is_ok read "42" 1 0
```

## 基数と区間を受け取る関数値のエラー型

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#import "core/str/integer/parse" as *
#import "core/str/number" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let read %fn i32 fn NumberText Result i64 i32 @parse
    if is_ok read 16 NumberText "2a" 0 2 false 1 0
```

## 関数値を通じた呼び出しでも整数型の制約を検査する

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#target core
#import "core/str/integer/parse" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let read %fn str Result f32 IntegerParseError parse
    if is_ok read "42" 1 0
```
