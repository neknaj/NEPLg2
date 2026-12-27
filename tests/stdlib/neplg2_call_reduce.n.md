# NEPLg2 self-host call reduction input boundary

## direct_call_and_fail_closed_errors

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#target std
#indent 4

#import "neplg2/core/check/expr" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let checks1 checks_push checks0 check_eq 0 selfhost_check_expr_stage0
    let shown checks_print_report checks1
    checks_exit_code shown
```

## literal_string_payload_decode

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
    ##: [8] ok
    ##: [9] ok
    ##: [10] ok
    ##: [11] ok
    ##: [12] ok
    ##: [13] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/str" as text
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/check/expr/argument_payload" as *
#import "neplg2/core/check/expr/literal_payload" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/syntax/ast/prefix_expr" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/syntax/token" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn decode %fn &Vec SelfhostToken fn str fn i32 Result SelfhostCheckedArgument SelfhostLiteralArgumentError \tokens\source\index:
    let token unwrap v::get tokens index
    let item unwrap selfhost_expr_prefix_item_from_token token index
    selfhost_literal_argument_checked_with_source tokens source item index (add index 1) (selfhost_type_id_new 52)

// 字句解析で拒否される入力からトークンを直接構築し、型検査の入力検証も独立に確認する。
fn malformed %impure fn str Result SelfhostCheckedArgument SelfhostLiteralArgumentError \source:
    let token selfhost_token_new TokenKind::StringLiteral 0 0 text::len source
    let empty %Vec SelfhostToken unwrap_ok v::new
    let tokens unwrap_ok v::push empty token
    let result decode &tokens source 0
    v::free tokens
    result

fn string_payload_value_is %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError fn str Result unit str \result\expected:
    match result:
        Result::Ok argument:
            match argument.kind:
                SelfhostCheckedArgumentKind::StrLiteral value:
                    check_eq expected value
                _:
                    Result::Err "checked argument was not StrLiteral"
        Result::Err _error:
            Result::Err "string literal payload decode failed"

fn string_payload_error_is_unsupported %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError Result unit str \result:
    match result:
        Result::Err error:
            match error.kind:
                SelfhostLiteralArgumentErrorKind::StringEscapeUnsupported:
                    Result::Ok unit
                _:
                    Result::Err "string literal error was not StringEscapeUnsupported"
        Result::Ok _argument:
            Result::Err "unsupported string escape unexpectedly decoded"

fn string_payload_error_is_malformed %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError Result unit str \result:
    match result:
        Result::Err error:
            match error.kind:
                SelfhostLiteralArgumentErrorKind::StringEscapeMalformed:
                    Result::Ok unit
                _:
                    Result::Err "string literal error was not StringEscapeMalformed"
        Result::Ok _argument:
            Result::Err "malformed string escape unexpectedly decoded"

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let source "\"line\\nnext\" \"tab\\tend\" \"carriage\\rend\" \"slash\\\\tail\" \"say\\\"hi\" \"nul\\0end\" \"A\\x42\" \"あ\\xFF𠮷\\n\\t終\" \"\" \"日本語\""
    match lex_all source:
        Result::Ok tokens:
            let checks1:
                checks0
                |> checks_push string_payload_value_is (decode &tokens source 0) "line\nnext"
                |> checks_push string_payload_value_is (decode &tokens source 1) "tab\tend"
                |> checks_push string_payload_value_is (decode &tokens source 2) "carriage\rend"
                |> checks_push string_payload_value_is (decode &tokens source 3) "slash\\tail"
                |> checks_push string_payload_value_is (decode &tokens source 4) "say\"hi"
                |> checks_push string_payload_value_is (decode &tokens source 5) "nul\0end"
                |> checks_push string_payload_value_is (decode &tokens source 6) "AB"
                |> checks_push string_payload_value_is (decode &tokens source 7) "あÿ𠮷\n\t終"
                |> checks_push string_payload_value_is (decode &tokens source 8) ""
                |> checks_push string_payload_value_is (decode &tokens source 9) "日本語"
                |> checks_push string_payload_error_is_unsupported malformed "\"\\b\""
                |> checks_push string_payload_error_is_unsupported malformed "\"\\f\""
                |> checks_push string_payload_error_is_unsupported malformed "\"\\'\""
                |> checks_push string_payload_error_is_malformed malformed "\"\\xG1\""
            v::free tokens
            let shown checks_print_report checks1
            checks_exit_code shown
        Result::Err _diag:
            let checks1 checks_push checks0 Result::Err "lexer returned Err"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## literal_i32_radix_payload_decode

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
    ##: [8] ok
    ##: [9] ok
    ##: [10] ok
    ##: [11] ok
    ##: [12] ok
    ##: [13] ok
    ##: [14] ok
    ##: [15] ok
    ##: [16] ok
    ##: [17] ok
    ##: [18] ok
    ##: [19] ok
    ##: [20] ok
    ##: [21] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/check/expr/argument_payload" as *
#import "neplg2/core/check/expr/literal_payload" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/syntax/ast/prefix_expr" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/syntax/token" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn decode %fn &Vec SelfhostToken fn str fn i32 Result SelfhostCheckedArgument SelfhostLiteralArgumentError \tokens\source\index:
    let token unwrap v::get tokens index
    let item unwrap selfhost_expr_prefix_item_from_token token index
    selfhost_literal_argument_checked_with_source tokens source item index (add index 1) (selfhost_type_id_new 53)

fn value_is %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError fn i32 Result unit str \result\expected:
    match result:
        Result::Ok argument:
            match argument.kind:
                SelfhostCheckedArgumentKind::I32Literal value:
                    check_eq expected value
                _:
                    Result::Err "checked argument was not I32Literal"
        Result::Err _error:
            Result::Err "i32 literal payload decode failed"

fn invalid %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError Result unit str \result:
    match result:
        Result::Err error:
            match error.kind:
                SelfhostLiteralArgumentErrorKind::I32Invalid:
                    Result::Ok unit
                _:
                    Result::Err "i32 literal error was not I32Invalid"
        Result::Ok _argument:
            Result::Err "invalid i32 literal unexpectedly decoded"

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let source "42 0x2a 0X2A 2147483647 2147483648 0x 0x80000000 0b101010 0B101010 0o52 0O52 0b 0O 0b102 0o8 0xZ 0x01_ 0b1suffix 0o17777777777 0o20000000000 0b1111111111111111111111111111111 0B10000000000000000000000000000000"
    match lex_all source:
        Result::Ok tokens:
            let checks1:
                checks0
                |> checks_push value_is (decode &tokens source 0) 42
                |> checks_push value_is (decode &tokens source 1) 42
                |> checks_push value_is (decode &tokens source 2) 42
                |> checks_push value_is (decode &tokens source 3) 2147483647
                |> checks_push invalid (decode &tokens source 4)
                |> checks_push invalid (decode &tokens source 5)
                |> checks_push invalid (decode &tokens source 6)
                |> checks_push value_is (decode &tokens source 7) 42
                |> checks_push value_is (decode &tokens source 8) 42
                |> checks_push value_is (decode &tokens source 9) 42
                |> checks_push value_is (decode &tokens source 10) 42
                |> checks_push invalid (decode &tokens source 11)
                |> checks_push invalid (decode &tokens source 12)
                |> checks_push invalid (decode &tokens source 13)
                |> checks_push invalid (decode &tokens source 14)
                |> checks_push invalid (decode &tokens source 15)
                |> checks_push invalid (decode &tokens source 16)
                |> checks_push invalid (decode &tokens source 17)
                |> checks_push value_is (decode &tokens source 18) 2147483647
                |> checks_push invalid (decode &tokens source 19)
                |> checks_push value_is (decode &tokens source 20) 2147483647
                |> checks_push invalid (decode &tokens source 21)
            v::free tokens
            let shown checks_print_report checks1
            checks_exit_code shown
        Result::Err _diag:
            let checks1 checks_push checks0 Result::Err "lexer returned Err"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## literal_f32_payload_decode

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/check/expr/argument_payload" as *
#import "neplg2/core/check/expr/literal_payload" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/syntax/ast/prefix_expr" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/syntax/token" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn float_token_at %fn &Vec SelfhostToken fn i32 SelfhostToken \tokens\idx:
    unwrap v::get tokens idx

fn float_item_for %fn SelfhostToken fn i32 SelfhostExprPrefixItem \token\token_index:
    selfhost_expr_prefix_item_new SelfhostExprPrefixItemKind::FloatLiteral token_index token.span

fn f32_payload_value_is %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError fn f32 Result unit str \result\expected:
    match result:
        Result::Ok argument:
            match argument.kind:
                SelfhostCheckedArgumentKind::F32Literal value:
                    check eq value expected
                _:
                    Result::Err "checked argument was not F32Literal"
        Result::Err _error:
            Result::Err "f32 literal payload decode failed"

fn f32_payload_error_is_invalid %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError Result unit str \result:
    match result:
        Result::Err error:
            match error.kind:
                SelfhostLiteralArgumentErrorKind::F32Invalid:
                    Result::Ok unit
                _:
                    Result::Err "f32 literal error was not F32Invalid"
        Result::Ok _argument:
            Result::Err "invalid f32 literal unexpectedly decoded"

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let source %str "1.5 0.25 invalid"
    match lex_all source:
        Result::Ok tokens:
            let f32_ty %SelfhostTypeId selfhost_type_id_new 54
            let t0 %SelfhostToken float_token_at &tokens 0
            let t1 %SelfhostToken float_token_at &tokens 1
            let t2 %SelfhostToken float_token_at &tokens 2
            let item0 %SelfhostExprPrefixItem float_item_for t0 0
            let item1 %SelfhostExprPrefixItem float_item_for t1 1
            let item2 %SelfhostExprPrefixItem float_item_for t2 2
            let decoded0 %Result SelfhostCheckedArgument SelfhostLiteralArgumentError selfhost_literal_argument_checked_with_source &tokens source item0 0 1 f32_ty
            let decoded1 %Result SelfhostCheckedArgument SelfhostLiteralArgumentError selfhost_literal_argument_checked_with_source &tokens source item1 1 2 f32_ty
            let invalid %Result SelfhostCheckedArgument SelfhostLiteralArgumentError selfhost_literal_argument_checked_with_source &tokens source item2 2 3 f32_ty
            let expected0 %f32 1.5
            let expected1 %f32 0.25
            let checks1:
                checks0
                |> checks_push f32_payload_value_is decoded0 expected0
                |> checks_push f32_payload_value_is decoded1 expected1
                |> checks_push f32_payload_error_is_invalid invalid
            v::free tokens
            let shown checks_print_report checks1
            checks_exit_code shown
        Result::Err _diag:
            let checks1 checks_push checks0 Result::Err "lexer returned Err"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## expression_line_segment_connects_to_direct_call_reduction

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#target std
#indent 4

#import "neplg2/core/check/expr" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let checks1 checks_push checks0 check_eq 0 selfhost_check_expr_stage1_direct_body_line
    let shown checks_print_report checks1
    checks_exit_code shown
```

## literal_char_payload_decode

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
    ##: [8] ok
    ##: [9] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/char" as *
#import "core/math" as *
#import "core/str" as text
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/check/expr/argument_payload" as *
#import "neplg2/core/check/expr/literal_payload" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/syntax/ast/prefix_expr" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/syntax/token" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn decode %fn &Vec SelfhostToken fn str fn i32 Result SelfhostCheckedArgument SelfhostLiteralArgumentError \tokens\source\index:
    let token unwrap v::get tokens index
    let item unwrap selfhost_expr_prefix_item_from_token token index
    selfhost_literal_argument_checked_with_source tokens source item index (add index 1) (selfhost_type_id_new 54)

// 字句解析で拒否される入力からトークンを直接構築し、型検査の入力検証も独立に確認する。
fn malformed %impure fn str Result SelfhostCheckedArgument SelfhostLiteralArgumentError \source:
    let token selfhost_token_new TokenKind::CharLiteral 0 0 text::len source
    let empty %Vec SelfhostToken unwrap_ok v::new
    let tokens unwrap_ok v::push empty token
    let result decode &tokens source 0
    v::free tokens
    result

fn char_payload_code_is %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError fn i32 Result unit str \result\expected:
    match result:
        Result::Ok argument:
            match argument.kind:
                SelfhostCheckedArgumentKind::CharLiteral value:
                    check_eq expected char_to_i32 value
                _:
                    Result::Err "checked argument was not CharLiteral"
        Result::Err _error:
            Result::Err "char literal payload decode failed"

fn char_payload_error_is_multiple_scalars %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError Result unit str \result:
    match result:
        Result::Err error:
            match error.kind:
                SelfhostLiteralArgumentErrorKind::CharMultipleScalars:
                    Result::Ok unit
                _:
                    Result::Err "char literal error was not CharMultipleScalars"
        Result::Ok _argument:
            Result::Err "multi-scalar char literal unexpectedly decoded"

fn char_payload_error_is_escape_unsupported %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError Result unit str \result:
    match result:
        Result::Err error:
            match error.kind:
                SelfhostLiteralArgumentErrorKind::CharEscapeUnsupported:
                    Result::Ok unit
                _:
                    Result::Err "char literal error was not CharEscapeUnsupported"
        Result::Ok _argument:
            Result::Err "unsupported char escape unexpectedly decoded"

fn char_payload_error_is_invalid_scalar %fn Result SelfhostCheckedArgument SelfhostLiteralArgumentError Result unit str \result:
    match result:
        Result::Err error:
            match error.kind:
                SelfhostLiteralArgumentErrorKind::CharInvalidScalar:
                    Result::Ok unit
                _:
                    Result::Err "char literal error was not CharInvalidScalar"
        Result::Ok _argument:
            Result::Err "invalid char scalar unexpectedly decoded"

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let source "'\\n' '\\u{3042}' '𠮷' '\\xFF' '\\u{0}' '\\u{10FFFF}' '\\b'"
    match lex_all source:
        Result::Ok tokens:
            let checks1:
                checks0
                |> checks_push char_payload_code_is (decode &tokens source 0) 10
                |> checks_push char_payload_code_is (decode &tokens source 1) 0x3042
                |> checks_push char_payload_code_is (decode &tokens source 2) 0x20BB7
                |> checks_push char_payload_code_is (decode &tokens source 3) 255
                |> checks_push char_payload_code_is (decode &tokens source 4) 0
                |> checks_push char_payload_code_is (decode &tokens source 5) 0x10FFFF
                |> checks_push char_payload_code_is (decode &tokens source 6) 8
                |> checks_push char_payload_error_is_multiple_scalars malformed "'ab'"
                |> checks_push char_payload_error_is_escape_unsupported malformed "'\\q'"
                |> checks_push char_payload_error_is_invalid_scalar malformed "'\\u{110000}'"
            v::free tokens
            let shown checks_print_report checks1
            checks_exit_code shown
        Result::Err _diag:
            let checks1 checks_push checks0 Result::Err "lexer returned Err"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## literal_overloads

型検査済みの引数を構築する際に、末尾の値の型でオーバーロードを選択する。同じ符号位置を表す `%char 'A'` と `%i32 'A'` は異なる種類の引数になる。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
```neplg2
#entry main
#target std
#indent 4
#import "core/math" as *
#import "core/char" as *
#import "core/str" as text
#import "neplg2/core/check/expr/argument_payload" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/ty/ty" as *
#import "std/test" as *

fn selected %fn SelfhostCheckedArgument i32 \argument:
    match argument.kind:
        SelfhostCheckedArgumentKind::BoolLiteral value:
            if value 1 0
        SelfhostCheckedArgumentKind::I32Literal value:
            if (eq value 65) 2 0
        SelfhostCheckedArgumentKind::F32Literal value:
            if (eq value 1.5) 3 0
        SelfhostCheckedArgumentKind::CharLiteral value:
            if (eq (char_to_i32 value) 65) 4 0
        SelfhostCheckedArgumentKind::StrLiteral value:
            if (text::eq value "A") 5 0
        _:
            0

fn main %impure fn void i32 \void:
    let span source_span_new_unchecked 7 10 13
    let checks:
        checks_new
        |> checks_push check_eq 1 selected selfhost_checked_argument_literal 2 3 (selfhost_type_id_new 51) span true
        |> checks_push check_eq 2 selected selfhost_checked_argument_literal 2 3 (selfhost_type_id_new 53) span %i32 'A'
        |> checks_push check_eq 3 selected selfhost_checked_argument_literal 2 3 (selfhost_type_id_new 55) span 1.5
        |> checks_push check_eq 4 selected selfhost_checked_argument_literal 2 3 (selfhost_type_id_new 54) span %char 'A'
        |> checks_push check_eq 5 selected selfhost_checked_argument_literal 2 3 (selfhost_type_id_new 52) span "A"
    let shown checks_print_report checks
    checks_exit_code shown
```
