# セルフホスト版における前置式の引数の型検査

## 引数の個数と型から入れ子の呼び出しの範囲を決定する

字句解析は入力の末尾に改行がない場合も `Newline` と `Eof` を生成する。`Eof` を除いた範囲を構文解析器に渡し、式行の範囲を取得する。`Newline` を含む範囲をそのまま前置式の検査に渡すと、引数の検査に先立って `PrefixBuildFailed` の `InvalidToken` が発生する。

受理例では、外側の `add` の第 1 引数の直後と第 2 引数の先頭を、前置式の要素番号で検査する。`%i32` は `%` と `i32` の 2 要素であり、引数の値を表す範囲はその直後から始まる。拒否例は診断の種類と UTF-8 バイト単位の半開区間を検査する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
    ##: [8] ok
```neplg2
#entry main
#target std
#indent 4
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/resolve/name_resolver" as *
#import "neplg2/core/syntax/ast/prefix_expr" as *
#import "neplg2/core/syntax/token" as *
#import "neplg2/core/syntax/parser/body_segmenter" as *
#import "neplg2/core/syntax/parser/range" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/ty/effect" as *
#import "neplg2/core/ty/ty" as *
#import "neplg2/core/check/expr/call_candidate" as *
#import "neplg2/core/check/expr/candidate_collection" as *
#import "neplg2/core/check/expr/value_evidence" as *
#import "neplg2/core/check/expr/argument_payload" as *
#import "neplg2/core/check/expr/model" as *
#import "neplg2/core/check/expr/body_line" as *
#import "std/test" as *

struct ArgumentBoundary:
    first_end %i32
    second_start %i32

enum Expected:
    Accepted %ArgumentBoundary
    Rejected %SelfhostCallReduceError

fn boundary %fn i32 fn i32 Expected \first_end\second_start:
    Expected::Accepted ArgumentBoundary first_end second_start

fn reject %fn SelfhostCallReduceErrorKind fn i32 fn i32 Expected \kind\start\end:
    Expected::Rejected selfhost_call_reduce_error_new kind source_span_new_unchecked 0 start end

fn diagnostic %fn SelfhostExpressionLineCheckError str \error:
    match error:
        SelfhostExpressionLineCheckError::PrefixBuildFailed reason:
            match reason.kind:
                SelfhostExprPrefixBuildErrorKind::InvalidToken: "PrefixBuildFailed InvalidToken"
                _: "PrefixBuildFailed"
        SelfhostExpressionLineCheckError::CallReduceFailed reason:
            match reason.kind:
                SelfhostCallReduceErrorKind::PartialApplicationRejected: "PartialApplicationRejected"
                SelfhostCallReduceErrorKind::ArgumentTypeMismatch: "ArgumentTypeMismatch"
                SelfhostCallReduceErrorKind::ExtraValue: "ExtraValue"
                SelfhostCallReduceErrorKind::OverloadNoCandidate: "OverloadNoCandidate"
                SelfhostCallReduceErrorKind::ArgumentAscriptionExpectedTypeConflict: "ArgumentAscriptionExpectedTypeConflict"
                _: "CallReduceFailed"
        SelfhostExpressionLineCheckError::AscriptionFailed _: "AscriptionFailed"
        SelfhostExpressionLineCheckError::AscriptionExpectedTypeConflict _: "AscriptionExpectedTypeConflict"
        SelfhostExpressionLineCheckError::NotExpressionLine _: "NotExpressionLine"
        SelfhostExpressionLineCheckError::NotBlockIntro _: "NotBlockIntro"

fn check_failure %fn SelfhostExpressionLineCheckError fn Expected Result unit str \error\expected:
    match expected:
        Expected::Accepted _: Result::Err diagnostic error
        Expected::Rejected target:
            if selfhost_expression_line_check_error_is_call_reduce_kind error target.kind:
                then:
                    match error:
                        SelfhostExpressionLineCheckError::CallReduceFailed actual:
                            let start_ok eq actual.span.start target.span.start
                            let end_ok eq actual.span.end target.span.end
                            let file_ok eq actual.span.file_id target.span.file_id
                            if and file_ok and start_ok end_ok Result::Ok unit Result::Err "unexpected diagnostic span"
                        _: Result::Err diagnostic error
                else: Result::Err diagnostic error

fn check_success %fn &SelfhostExpressionLineCheckSuccess fn Expected Result unit str \success\expected:
    match expected:
        Expected::Rejected _: Result::Err "unexpected acceptance"
        Expected::Accepted split:
            let args selfhost_expression_line_check_success_checked_arguments success
            if eq v::len args 2:
                then:
                    let first unwrap v::get args 0
                    let second unwrap v::get args 1
                    let left eq first.next_index split.first_end
                    let right eq second.start_index split.second_start
                    if and left right Result::Ok unit Result::Err "unexpected argument boundary"
                else: Result::Err "expected two checked arguments"

fn check_segment %impure fn &Vec SelfhostToken impure fn str impure fn SelfhostBodySegment impure fn Expected Result unit str \tokens\source\line\expected:
    let prim unwrap_ok selfhost_type_arena_add_primitive unwrap_ok selfhost_type_arena_new SelfhostPrimitiveTypeKind::I32
    let num selfhost_type_arena_alloc_type_id &prim
    let params %Vec SelfhostTypeId unwrap_ok v::new
    let params1 unwrap_ok v::push params num
    let params2 unwrap_ok v::push params1 num
    let func unwrap_ok selfhost_type_arena_add_function selfhost_type_arena_alloc_into_arena prim params2 num
    let ty selfhost_type_arena_alloc_type_id &func
    let span source_span_new_unchecked 0 0 3
    let def unwrap_ok selfhost_name_scope_add_binding unwrap_ok selfhost_name_scope_new selfhost_name_binding_pending "add" SelfhostDefKind::Function span
    let id selfhost_name_scope_add_result_def_id &def
    let scope selfhost_name_scope_add_result_into_scope def
    let values unwrap_ok selfhost_value_type_evidence_table_new
    let signature selfhost_callable_signature_new id ty SelfhostEffectKind::Pure SelfhostGenericInferenceState::NoneRequired span
    let signatures unwrap_ok selfhost_callable_signature_table_add unwrap_ok selfhost_callable_signature_table_new signature
    let candidate selfhost_callable_candidate_new "add" id ty SelfhostEffectKind::Pure SelfhostGenericInferenceState::NoneRequired span
    let empty %Vec SelfhostCallableCandidate unwrap_ok v::new
    let candidates unwrap_ok v::push empty candidate
    let reduced selfhost_check_expr_reduce_body_segment_with_arena tokens source line selfhost_type_arena_alloc_into_arena func &scope &values &signatures &candidates none
    v::free candidates
    free signatures
    free values
    free scope
    match reduced:
        Result::Ok success:
            let result check_success &success expected
            selfhost_expression_line_check_success_free success
            result
        Result::Err error: check_failure error expected

fn check_call %impure fn str impure fn Expected Result unit str \source\expected:
    let tokens unwrap_ok lex_all source
    let count v::len &tokens
    let range selfhost_parser_syntax_range_from_indices &tokens count 0 sub count 1
    let result match selfhost_body_segment_list_from_envelope &tokens range:
        Result::Err _: Result::Err "body segmentation failed"
        Result::Ok segments:
            let single eq selfhost_body_segment_list_len &segments 1
            let first selfhost_body_segment_list_get &segments 0
            free segments
            match first:
                Option::None: Result::Err "missing expression line"
                Option::Some line:
                    if single:
                        then: check_segment &tokens source line expected
                        else: Result::Err "expected a single expression line"
    v::free tokens
    result

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let checks1 checks_push checks0 check_call "add 1 2" boundary 2 2
    let checks2 checks_push checks1 check_call "add %i32 1 2" boundary 4 4
    let checks3 checks_push checks2 check_call "add add 1 2 3" boundary 4 4
    let checks4 checks_push checks3 check_call "add 1 add 2 3" boundary 2 2
    let checks5 checks_push checks4 check_call "add %i32 add 1 2 %i32 3" boundary 6 8
    let checks6 checks_push checks5 check_call "add add 1 2" reject SelfhostCallReduceErrorKind::PartialApplicationRejected 0 3
    let checks7 checks_push checks6 check_call "add 1 2 3" reject SelfhostCallReduceErrorKind::ExtraValue 8 9
    let checks8 checks_push checks7 check_call "add true 2" reject SelfhostCallReduceErrorKind::ArgumentTypeMismatch 4 8
    let checks9 checks_push checks8 check_call "add 1 add 2 3 4" reject SelfhostCallReduceErrorKind::ExtraValue 14 15
    let shown checks_print_report checks9
    checks_exit_code shown
```
