# セルフホスト版における括弧付き引数の型検査

## 閉じ括弧までの式から一つの i32 を得る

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
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/syntax/parser/body_segmenter" as *
#import "neplg2/core/syntax/parser/range" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/ty/effect" as *
#import "neplg2/core/ty/ty" as *
#import "neplg2/core/check/expr/call_candidate" as *
#import "neplg2/core/check/expr/candidate_collection" as *
#import "neplg2/core/check/expr/value_evidence" as *
#import "neplg2/core/check/expr/body_line" as *
#import "std/test" as *

fn check_call %impure fn str impure fn i32 impure fn bool Result unit str \source\count\accept:
    let tokens unwrap_ok lex_all source
    let range selfhost_parser_syntax_range_from_indices &tokens v::len &tokens 0 count
    let line selfhost_body_segment_new SelfhostBodySegmentKind::ExpressionLine range selfhost_syntax_range_empty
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
    let reduced selfhost_check_expr_reduce_body_segment_with_arena &tokens source line selfhost_type_arena_alloc_into_arena func &scope &values &signatures &candidates none
    v::free candidates
    selfhost_callable_signature_table_free signatures
    selfhost_value_type_evidence_table_free values
    selfhost_name_scope_free scope
    v::free tokens
    match reduced:
        Result::Ok success:
            selfhost_expression_line_check_success_free success
            if accept Result::Ok unit Result::Err "unexpected acceptance"
        Result::Err error:
            if and not accept selfhost_expression_line_check_error_is_call_reduce error Result::Ok unit Result::Err "unexpected diagnostic"

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let checks1 checks_push checks0 check_call "add 1 2" 3 true
    let checks2 checks_push checks1 check_call "add (1) 2" 5 true
    let checks3 checks_push checks2 check_call "add (add 1 2) 3" 7 true
    let checks4 checks_push checks3 check_call "add 1 (add 2 3)" 7 true
    let checks5 checks_push checks4 check_call "add ((add 1 2)) (3)" 11 true
    let checks6 checks_push checks5 check_call "add (add 1) 2 3" 7 false
    let checks7 checks_push checks6 check_call "add (1 2) 3" 6 false
    let checks8 checks_push checks7 check_call "add (true) 2" 5 false
    let checks9 checks_push checks8 check_call "add 1 (add 2 3 4)" 8 false
    let shown checks_print_report checks9
    checks_exit_code shown
```
