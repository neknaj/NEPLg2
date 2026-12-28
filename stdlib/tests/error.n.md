# stdlib/error.n.md

`alloc/diag/error` の[値/あたい]モデルを[確/たし]かめるためのテストです。
ここでは[表示/ひょうじ]ではなく、`StdErrorKind` / `Diag` / `Diags` / `Outcome` の[構築/こうちく]と
[補助/ほじょ] API が[期待/きたい]どおりに[振/ふる]る[舞/ま]うかを[確認/かくにん]します。

## std_error_kind_and_diag_value_model

[目的/もくてき]:
- `StdErrorKind` と `Diag` の[基本/きほん] API が[値/あたい]として[正/ただ]しく[扱/あつか]えることを[確/たし]かめます。
- span / note / help / source が `Diag` に[付与/ふよ]でき、`Diags` に[集約/しゅうやく]できることを[確認/かくにん]します。

[何/なに]を[確/たし]かめるか:
- `std_error_kind_str`
- `diag_error`
- `diag_with_span`
- `diag_add_note`
- `diag_add_help`
- `diag_with_source`
- `diags_one`
- `diags_push`
- `diags_len`
- `diags_has_errors`

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"std_error_kind_and_diag_value_model\" count=8 failed=0\nassertion index=0 status=ok kind=str_eq label=\"Failure kind string\" expected=\"Failure\" actual=\"Failure\" message=\"\"\nassertion index=1 status=ok kind=str_eq label=\"OutOfMemory kind string\" expected=\"OutOfMemory\" actual=\"OutOfMemory\" message=\"\"\nassertion index=2 status=ok kind=str_eq label=\"diag message\" expected=\"with source\" actual=\"with source\" message=\"\"\nassertion index=3 status=ok kind=str_eq label=\"diag kind string\" expected=\"Failure\" actual=\"Failure\" message=\"\"\nassertion index=4 status=ok kind=eq_i32 label=\"span file id\" expected=\"4\" actual=\"4\" message=\"\"\nassertion index=5 status=ok kind=str_eq label=\"source text\" expected=\"parser\" actual=\"parser\" message=\"\"\nassertion index=6 status=ok kind=eq_i32 label=\"diags length\" expected=\"2\" actual=\"2\" message=\"\"\nassertion index=7 status=ok kind=bool label=\"diags has errors\" expected=\"true\" actual=\"true\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/diag/error" as *
#import "core/field" as field
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let mut report test_report_new "std_error_kind_and_diag_value_model";
    set report test_report_push report assert_eq "Failure kind string" "Failure" std_error_kind_str StdErrorKind::Failure;
    set report test_report_push report assert_eq "OutOfMemory kind string" "OutOfMemory" std_error_kind_str StdErrorKind::OutOfMemory;

    let sp %Span Span 4 5 6;
    let d0 %Diag diag_error StdErrorKind::Failure "with source";
    let d1 %Diag diag_with_span d0 sp;
    let d2 %Diag diag_add_note d1 "check input";
    let d3 %Diag diag_add_help d2 "doc: std/test";
    let d4 %Diag diag_with_source d3 "parser";

    set report test_report_push report assert_eq "diag message" "with source" *field::get_ref &d4 "message";
    set report test_report_push report assert_eq "diag kind string" "Failure" diag_std_error_kind_str &d4;

    match *field::get_ref &d4 "span":
        Option::Some got:
            set report test_report_push report assert_eq "span file id" 4 field::get got "file_id";
        Option::None:
            set report test_report_push report test_assertion_failed AssertionKind::EqI32 "span file id" "4" "None" "expected span";

    match *field::get_ref &d4 "source":
        Option::Some src:
            set report test_report_push report assert_eq "source text" "parser" src;
        Option::None:
            set report test_report_push report test_assertion_failed AssertionKind::StrEq "source text" "parser" "None" "expected source";

    let ds0 %Diags diags_one d4;
    let ds1 %Diags diags_push ds0 diag_warn "careful";
    set report test_report_push report assert_eq "diags length" 2 diags_len &ds1;
    set report test_report_push report assert "diags has errors" diags_has_errors ds1;
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## outcome_helpers_keep_result_and_diags_separate

`Outcome` の成否と診断列を独立に検査する。`with_diags` による診断列の置換後も成功値と失敗の原因を保持する。借用した `Outcome` から結果を複製した後も、`diags_or_empty` で診断列を取得できる。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"outcome_helpers_keep_result_and_diags_separate\" count=14 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"ok0 result\" expected=\"42\" actual=\"42\" message=\"\"\nassertion index=1 status=ok kind=eq_i32 label=\"ok0 empty diags\" expected=\"0\" actual=\"0\" message=\"\"\nassertion index=2 status=ok kind=eq_i32 label=\"ok1 result\" expected=\"42\" actual=\"42\" message=\"\"\nassertion index=3 status=ok kind=bool label=\"ok1 is ok\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=4 status=ok kind=bool label=\"ok1 is not err\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=5 status=ok kind=eq_i32 label=\"ok1 diags length\" expected=\"1\" actual=\"1\" message=\"\"\nassertion index=6 status=ok kind=bool label=\"ok2 warns only\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=7 status=ok kind=eq_i32 label=\"replace result\" expected=\"7\" actual=\"7\" message=\"\"\nassertion index=8 status=ok kind=str_eq label=\"err0 kind\" expected=\"IoError\" actual=\"IoError\" message=\"\"\nassertion index=9 status=ok kind=bool label=\"err0 is not ok\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=10 status=ok kind=bool label=\"err0 is err\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=11 status=ok kind=eq_i32 label=\"err0 empty diags\" expected=\"0\" actual=\"0\" message=\"\"\nassertion index=12 status=ok kind=bool label=\"err0 has no errors\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=13 status=ok kind=str_eq label=\"err1 kind\" expected=\"ParseError\" actual=\"ParseError\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/diag/error" as *
#import "core/result" as *
#import "std/test" as *
#import "core/math" as *

fn assert_result_ok_i32 %fn str fn Result i32 StdErrorKind fn i32 TestAssertion \label\got\expected:
    match got:
        Result::Ok v:
            assert_eq label expected v
        Result::Err kind:
            test_assertion_fail label std_error_kind_str kind

fn assert_kind_io_error %fn str fn Result i32 StdErrorKind TestAssertion \label\got:
    match got:
        Result::Ok _v:
            test_assertion_failed AssertionKind::StrEq label "IoError" "Ok" "expected Err IoError"
        Result::Err kind:
            match kind:
                StdErrorKind::IoError:
                    test_assertion_passed AssertionKind::StrEq label "IoError" "IoError"
                StdErrorKind::Failure:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "Failure" "expected IoError"
                StdErrorKind::OutOfMemory:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "OutOfMemory" "expected IoError"
                StdErrorKind::EmptyCollection:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "EmptyCollection" "expected IoError"
                StdErrorKind::IndexOutOfBounds:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "IndexOutOfBounds" "expected IoError"
                StdErrorKind::KeyNotFound:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "KeyNotFound" "expected IoError"
                StdErrorKind::CapacityExceeded:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "CapacityExceeded" "expected IoError"
                StdErrorKind::InvalidOperation:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "InvalidOperation" "expected IoError"
                StdErrorKind::InvalidUtf8:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "InvalidUtf8" "expected IoError"
                StdErrorKind::ParseError:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "ParseError" "expected IoError"
                StdErrorKind::Other:
                    test_assertion_failed AssertionKind::StrEq label "IoError" "Other" "expected IoError"

fn assert_kind_parse_error %fn str fn Result i32 StdErrorKind TestAssertion \label\got:
    match got:
        Result::Ok _v:
            test_assertion_failed AssertionKind::StrEq label "ParseError" "Ok" "expected Err ParseError"
        Result::Err kind:
            match kind:
                StdErrorKind::ParseError:
                    test_assertion_passed AssertionKind::StrEq label "ParseError" "ParseError"
                StdErrorKind::Failure:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "Failure" "expected ParseError"
                StdErrorKind::OutOfMemory:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "OutOfMemory" "expected ParseError"
                StdErrorKind::EmptyCollection:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "EmptyCollection" "expected ParseError"
                StdErrorKind::IndexOutOfBounds:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "IndexOutOfBounds" "expected ParseError"
                StdErrorKind::KeyNotFound:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "KeyNotFound" "expected ParseError"
                StdErrorKind::CapacityExceeded:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "CapacityExceeded" "expected ParseError"
                StdErrorKind::InvalidOperation:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "InvalidOperation" "expected ParseError"
                StdErrorKind::InvalidUtf8:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "InvalidUtf8" "expected ParseError"
                StdErrorKind::IoError:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "IoError" "expected ParseError"
                StdErrorKind::Other:
                    test_assertion_failed AssertionKind::StrEq label "ParseError" "Other" "expected ParseError"

fn main %impure fn void i32 \void:
    let mut report test_report_new "outcome_helpers_keep_result_and_diags_separate";
    let ok0 %Outcome i32 StdErrorKind outcome_ok 42;
    set report test_report_push report assert_result_ok_i32 "ok0 result" convert &ok0 42;
    set report test_report_push report assert_eq "ok0 empty diags" 0 diags_len diags_or_empty ok0;

    let ds %Diags diags_one diag_warn "careful";
    let ok1_base %Outcome i32 StdErrorKind outcome_ok 42;
    let ok1 %Outcome i32 StdErrorKind with_diags ok1_base ds;
    set report test_report_push report assert_result_ok_i32 "ok1 result" convert &ok1 42;
    set report test_report_push report assert "ok1 is ok" is_ok &ok1;
    set report test_report_push report assert "ok1 is not err" not is_err &ok1;
    set report test_report_push report assert_eq "ok1 diags length" 1 diags_len diags_or_empty ok1;
    let ok2_base %Outcome i32 StdErrorKind outcome_ok 42;
    let ok2 %Outcome i32 StdErrorKind with_diags ok2_base diags_one diag_warn "careful";
    set report test_report_push report assert "ok2 warns only" not has_errors ok2;

    let replace0_base %Outcome i32 StdErrorKind outcome_ok 7;
    let replace0 %Outcome i32 StdErrorKind with_diags replace0_base diags_one diag_warn "old";
    let replace1 %Outcome i32 StdErrorKind with_diags replace0 diags_one diag_warn "new";
    set report test_report_push report assert_result_ok_i32 "replace result" convert replace1 7;

    let err0 %Outcome i32 StdErrorKind outcome_err StdErrorKind::IoError;
    set report test_report_push report assert_kind_io_error "err0 kind" convert &err0;
    set report test_report_push report assert "err0 is not ok" not is_ok &err0;
    set report test_report_push report assert "err0 is err" is_err &err0;
    set report test_report_push report assert_eq "err0 empty diags" 0 diags_len diags_or_empty err0;
    let err0_empty %Outcome i32 StdErrorKind outcome_err StdErrorKind::IoError;
    set report test_report_push report assert "err0 has no errors" not has_errors err0_empty;

    let err1_result %Result i32 StdErrorKind Result::Err StdErrorKind::ParseError;
    let err1 %Outcome i32 StdErrorKind:
        convert err1_result
    set report test_report_push report assert_kind_parse_error "err1 kind" convert err1;
    let shown test_report_print_stdout report
    test_report_exit_code shown
```


## result_and_outcome_common_helpers

`Result` と `Outcome` に `is_ok`、`is_err` を適用する。`convert` は結果型に応じて、診断列を付けずに結果を移す場合と、既存の診断列を保持する場合を区別する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"result_and_outcome_common_helpers\" count=8 failed=0\nassertion index=0 status=ok kind=bool label=\"r0 is ok\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=1 status=ok kind=bool label=\"o0 is ok\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=2 status=ok kind=bool label=\"r0 is not err\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=3 status=ok kind=bool label=\"o0 is not err\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=4 status=ok kind=eq_i32 label=\"r0 result\" expected=\"9\" actual=\"9\" message=\"\"\nassertion index=5 status=ok kind=eq_i32 label=\"o0 result\" expected=\"9\" actual=\"9\" message=\"\"\nassertion index=6 status=ok kind=bool label=\"o2 is ok\" expected=\"true\" actual=\"true\" message=\"\"\nassertion index=7 status=ok kind=eq_i32 label=\"o2 diags length\" expected=\"1\" actual=\"1\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/diag/error" as *
#import "core/result" as *
#import "std/test" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let mut report test_report_new "result_and_outcome_common_helpers";
    let r0 %Result i32 StdErrorKind Result::Ok 9;
    let o0 %Outcome i32 StdErrorKind convert r0;
    set report test_report_push report assert "r0 is ok" is_ok r0;
    set report test_report_push report assert "o0 is ok" is_ok &o0;
    set report test_report_push report assert "r0 is not err" not is_err r0;
    set report test_report_push report assert "o0 is not err" not is_err &o0;

    match %Result i32 StdErrorKind convert r0:
        Result::Ok v:
            set report test_report_push report assert_eq "r0 result" 9 v;
        Result::Err _e:
            set report test_report_push report test_assertion_fail "r0 result" "expected result ok";

    match convert &o0:
        Result::Ok v:
            set report test_report_push report assert_eq "o0 result" 9 v;
        Result::Err _e:
            set report test_report_push report test_assertion_fail "o0 result" "expected outcome ok";

    let ds %Diags diags_one diag_warn "careful";
    let o1_base %Outcome i32 StdErrorKind outcome_ok 3;
    let o1 %Outcome i32 StdErrorKind with_diags o1_base ds;
    let o2 %Outcome i32 StdErrorKind convert o1;
    set report test_report_push report assert "o2 is ok" is_ok &o2;
    set report test_report_push report assert_eq "o2 diags length" 1 diags_len diags_or_empty o2;
    let shown test_report_print_stdout report
    test_report_exit_code shown
```
