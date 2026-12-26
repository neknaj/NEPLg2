# NEPLg2 self-host diagnostic and outcome

## diagnostic_value_and_collection

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as *
#import "core/field" as field
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/span" as *
#import "std/test" as *
#import "core/field" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new
    let span %SelfhostSourceSpan source_span_new_unchecked 4 10 14
    let label %SelfhostDiagnosticLabel selfhost_diag_label_new span "identifier"
    let diag0 %SelfhostDiagnostic selfhost_diag_error SelfhostDiagnosticCode::Parser SelfhostParserDiagnosticCode::ImportAliasExpected "expected identifier"
    let diag1 %SelfhostDiagnostic selfhost_diag_with_primary_label diag0 label
    let diag2 %SelfhostDiagnostic selfhost_diag_with_note diag1 "while parsing import"
    set checks checks_push checks check_str_eq "error" selfhost_diag_severity_name field::get diag2 "severity"
    set checks checks_push checks check_str_eq "parser.import.alias_expected" selfhost_diag_code_name field::get diag2 "code"
    match field::get diag2 "primary_label":
        Option::Some got:
            let got_span %SelfhostSourceSpan field::get got "span"
            set checks checks_push checks check_eq_i32 10 field::get got_span "start"
            set checks checks_push checks check_str_eq "identifier" field::get got "message"
        Option::None:
            set checks checks_push checks Result::Err "expected primary label"
    match field::get diag2 "note":
        Option::Some note:
            set checks checks_push checks check_str_eq "while parsing import" note
        Option::None:
            set checks checks_push checks Result::Err "expected note"

    match push_diagnostic empty_diagnostics diag2:
        Result::Ok ds0:
            let warn %SelfhostDiagnostic selfhost_diag_warning SelfhostDiagnosticCode::Parser SelfhostParserDiagnosticCode::RawBlockExpectedIndent "recovered"
            match push_diagnostic ds0 warn:
                Result::Ok ds1:
                    set checks checks_push checks check_eq_i32 2 diagnostic_count &ds1
                    set checks checks_push checks check has_errors &ds1
                    match diagnostic_at &ds1 1:
                        Option::Some got:
                            set checks checks_push checks check_str_eq "warning" selfhost_diag_severity_name field::get got "severity"
                        Option::None:
                            set checks checks_push checks Result::Err "expected second diagnostic"
                    free ds1
                Result::Err _e:
                    set checks checks_push checks Result::Err "diagnostics push failed"
        Result::Err _e:
            set checks checks_push checks Result::Err "diagnostics one failed"

    let shown checks_print_report checks
    checks_exit_code shown
```

## outcome_keeps_result_and_diagnostics_separate

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as *
#import "core/result" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/outcome" as *
#import "std/test" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new

    let ok0 %SelfhostOutcome i32 str outcome Result::Ok 42
    set checks checks_push checks check_eq_i32 0 diagnostic_count &ok0
    set checks checks_push checks check not has_errors &ok0
    let warn selfhost_diag_warning SelfhostDiagnosticCode::Parser SelfhostParserDiagnosticCode::RawBlockExpectedIndent "recovered"
    match ok0 |> push_diagnostic warn:
        Result::Ok ok1:
            set checks checks_push checks check_eq_i32 1 diagnostic_count &ok1
            set checks checks_push checks check not has_errors &ok1
            match into_result ok1:
                Result::Ok value:
                    set checks checks_push checks check_eq_i32 42 value
                Result::Err _:
                    set checks checks_push checks Result::Err "expected ok result"
        Result::Err failure:
            let _ into_result failure
            set checks checks_push checks Result::Err "push warning failed"
    let err0 %SelfhostOutcome i32 str outcome Result::Err "bad"
    let diag selfhost_diag_error SelfhostDiagnosticCode::Parser SelfhostParserDiagnosticCode::TokenIndex "type mismatch"
    match push_diagnostic err0 diag:
        Result::Ok err1:
            set checks checks_push checks check_eq_i32 1 diagnostic_count &err1
            set checks checks_push checks check has_errors &err1
            match into_result err1:
                Result::Ok _:
                    set checks checks_push checks Result::Err "expected err result"
                Result::Err msg:
                    set checks checks_push checks check_str_eq "bad" msg
        Result::Err failure:
            let _ into_result failure
            set checks checks_push checks Result::Err "push error diagnostic failed"
    let shown checks_print_report checks
    checks_exit_code shown
```

## outcome_free_calls_result_payload_cleanup

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "okerr"
```neplg2
#entry main
#target std
#indent 4

#import "core/result" as *
#import "neplg2/core/infra/outcome" as *
#import "std/stdio" as *

fn print_payload %impure fn str unit \value:
    print value

fn unexpected %impure fn i32 unit \_:
    print "unexpected branch"

fn main %impure fn void i32 \void:
    let ok_state %SelfhostOutcome str i32 outcome Result::Ok "ok"
    ok_state |> free @print_payload @unexpected
    let err_state %SelfhostOutcome i32 str outcome Result::Err "err"
    free err_state @unexpected @print_payload
    0
```
