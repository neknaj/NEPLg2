# tests/stdlib/neplg2_parser.n.md

## parses_raw_backend_blocks_into_module_items

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok]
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
    ##: [22] ok
```neplg2
#entry main
#target std
#indent 4

#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/syntax/parser/module_parser" as *
#import "std/test" as *
#import "core/field" as *
#import "core/math" as *

fn item_at %fn &SelfhostModuleAst fn i32 SelfhostModuleItem \ast\idx:
    let item_opt %Option SelfhostModuleItem selfhost_module_ast_get ast idx
    unwrap item_opt

fn check_item %impure fn TestReport impure fn &SelfhostModuleAst impure fn i32 impure fn str impure fn str TestReport \checks\ast\idx\expected_kind\expected_lexeme:
    let item %SelfhostModuleItem item_at ast idx
    let kind_name %str selfhost_module_item_kind_name item.kind
    let lexeme %str item.lexeme
    let checks1 checks_push checks check_eq expected_kind kind_name
    checks_push checks1 check_eq expected_lexeme lexeme

fn check_type_annotation_range %fn SelfhostSyntaxRange Result unit str \syntax_range:
    match syntax_range:
        SelfhostSyntaxRange::Range range:
            if:
                and:
                    eq range.first_token 4
                    and:
                        eq range.token_count 6
                        and and eq range.span.start 15 eq range.span.end 33 source_span_is_valid range.span
                then:
                    Result::Ok unit
                else:
                    Result::Err "expected function type annotation token range"
        SelfhostSyntaxRange::Empty:
            Result::Err "expected function type annotation range"

fn check_lambda_header_range %fn SelfhostSyntaxRange Result unit str \syntax_range:
    match syntax_range:
        SelfhostSyntaxRange::Range range:
            if:
                and:
                    eq range.first_token 10
                    and:
                        eq range.token_count 4
                        and and eq range.span.start 34 eq range.span.end 38 source_span_is_valid range.span
                then:
                    Result::Ok unit
                else:
                    Result::Err "expected function lambda header token range"
        SelfhostSyntaxRange::Empty:
            Result::Err "expected function lambda header range"

fn check_body_envelope_range %fn SelfhostSyntaxRange Result unit str \syntax_range:
    match syntax_range:
        SelfhostSyntaxRange::Range range:
            if:
                and:
                    eq range.first_token 17
                    and:
                        eq range.token_count 20
                        and and eq range.span.start 44 eq range.span.end 193 source_span_is_valid range.span
                then:
                    Result::Ok unit
                else:
                    Result::Err "expected function body envelope token range"
        SelfhostSyntaxRange::Empty:
            Result::Err "expected function body envelope range"

fn check_body_first_expression_range %fn SelfhostSyntaxRange Result unit str \syntax_range:
    match syntax_range:
        SelfhostSyntaxRange::Range range:
            if:
                and:
                    eq range.first_token 17
                    and:
                        eq range.token_count 1
                        and and eq range.span.start 44 eq range.span.end 60 source_span_is_valid range.span
                then:
                    Result::Ok unit
                else:
                    Result::Err "expected function body first expression token range"
        SelfhostSyntaxRange::Empty:
            Result::Err "expected function body first expression range"

fn check_function_declaration_body %fn SelfhostModuleItem Result unit str \item:
    match item.declaration_body:
        Option::Some body:
            match check_body_envelope_range body.envelope:
                Result::Ok _unit:
                    check_body_first_expression_range body.first_expression
                Result::Err e:
                    Result::Err e
        Option::None:
            Result::Err "expected parser declaration body evidence"

fn check_function_declaration_header %fn SelfhostModuleItem Result unit str \item:
    match item.declaration:
        Option::Some header:
            match header.kind:
                SelfhostModuleDeclarationKind::Function:
                    match header.visibility:
                        SelfhostModuleDeclarationVisibility::Private:
                            match header.head:
                                Option::Some head:
                                    match head.kind:
                                        SelfhostModuleDeclarationHeadKind::Name:
                                            if:
                                                and eq header.header_span.start 8 eq header.header_span.end 39
                                                then:
                                                    match check_type_annotation_range header.type_annotation:
                                                        Result::Ok _unit:
                                                            check_lambda_header_range header.lambda_header
                                                        Result::Err e:
                                                            Result::Err e
                                                else:
                                                    Result::Err "expected current function declaration header span"
                                        SelfhostModuleDeclarationHeadKind::TypeLabel:
                                            Result::Err "expected function name head"
                                Option::None:
                                    Result::Err "expected declaration head"
                        SelfhostModuleDeclarationVisibility::Public:
                            Result::Err "expected private declaration"
                SelfhostModuleDeclarationKind::Struct:
                    Result::Err "expected function declaration"
                SelfhostModuleDeclarationKind::Enum:
                    Result::Err "expected function declaration"
                SelfhostModuleDeclarationKind::Trait:
                    Result::Err "expected function declaration"
                SelfhostModuleDeclarationKind::Impl:
                    Result::Err "expected function declaration"
        Option::None:
            Result::Err "expected parser declaration header evidence"

fn main %impure fn void i32 \void:
    let source %str "//: doc\nfn add %fn i32 fn i32 i32 \\a\\b:\n    #if[target=wasm]\n    #wasm:\n        local.get 0\n        local.get 1\n    #if[target=llvm]\n    #llvmir:\n        %0 = add i32 %a, %b\n        ret i32 %0\n"
    let checks0 checks_new
    match selfhost_parse_module_source source:
        Result::Ok ast:
            let item_len %i32 selfhost_module_ast_len &ast
            let checks1 checks_push checks0 check_eq 10 item_len
            let checks2 check_item checks1 &ast 0 "DocComment" "//: doc"
            let checks3 check_item checks2 &ast 1 "FunctionDecl" "fn add %fn i32 fn i32 i32 \\a\\b:"
            let checks4 check_item checks3 &ast 2 "IfTargetDirective" "#if[target=wasm]"
            let checks5 check_item checks4 &ast 3 "WasmBlock" "#wasm:"
            let checks6 check_item checks5 &ast 4 "WasmText" "local.get 0"
            let checks7 check_item checks6 &ast 5 "WasmText" "local.get 1"
            let checks8 check_item checks7 &ast 6 "IfTargetDirective" "#if[target=llvm]"
            let checks9 check_item checks8 &ast 7 "LlvmIrBlock" "#llvmir:"
            let checks10 check_item checks9 &ast 8 "LlvmIrText" "%0 = add i32 %a, %b"
            let checks11 check_item checks10 &ast 9 "LlvmIrText" "ret i32 %0"
            let checks12 checks_push checks11 check_function_declaration_header item_at &ast 1
            let checks13 checks_push checks12 check_function_declaration_body item_at &ast 1
            selfhost_module_ast_free ast
            let shown checks_print_report checks13
            checks_exit_code shown
        Result::Err diag:
            let _msg %str diag.message
            let checks1 checks_push checks0 Result::Err "parser returned Err"
            let shown checks_print_report checks1
            checks_exit_code shown
```

## 式と型のグループ化、宣言の型パラメータ、組み込み命令の括弧を区別する

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok]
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
    ##: [22] ok
    ##: [23] ok
    ##: [24] ok
    ##: [25] ok
    ##: [26] ok
    ##: [27] ok
    ##: [28] ok
```neplg2
#entry main
#target std
#indent 4

#import "core/math" as *
#import "core/option" as { Option }
#import "core/result" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/syntax/parser/module_parser" as *
#import "std/test" as *

fn expect_parse_err_code_span %impure fn Result SelfhostModuleAst SelfhostDiagnostic impure fn str impure fn i32 impure fn i32 Result unit str \r\expected\span_start\span_end:
    match r:
        Result::Err diag:
            match check_eq expected selfhost_diag_code_name diag.code:
                Result::Ok _unit:
                    match diag.primary_label:
                        Option::Some label:
                            let span %SelfhostSourceSpan label.span
                            let start_ok %bool eq span.start span_start
                            let end_ok %bool eq span.end span_end
                            if:
                                and start_ok end_ok
                                then:
                                    Result::Ok unit
                                else:
                                    Result::Err "parser diagnostic primary label span mismatch"
                        Option::None:
                            Result::Err "expected parser diagnostic primary label"
                Result::Err e:
                    Result::Err e
        Result::Ok ast:
            selfhost_module_ast_free ast
            Result::Err "expected parser diagnostic"

fn expect_parse_ok %impure fn Result SelfhostModuleAst SelfhostDiagnostic Result unit str \r:
    match r:
        Result::Ok ast:
            selfhost_module_ast_free ast
            Result::Ok unit
        Result::Err _diag:
            Result::Err "expected parser success"

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let legacy_angle %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "fn add <(i32,i32)->i32> (a,b):\n    add a b\n"
    let checks1 checks_push checks0 expect_parse_err_code_span legacy_angle "parser.syntax.legacy_token" 7 8
    let grouping %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "fn main %fn void i32 \\void:\n    (add 1 2)\n"
    let checks2 checks_push checks1 expect_parse_ok grouping
    let bounded_fn %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "fn clone_add <.T: Clone & HashKey> %fn .T .T \\x:\n    x\n"
    let checks3 checks_push checks2 expect_parse_ok bounded_fn
    let bounded_struct %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "struct Box<.T: Clone>:\n    value .T\n"
    let checks4 checks_push checks3 expect_parse_ok bounded_struct
    let bounded_enum %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "enum Choice<.T: Clone>:\n    Item .T\n"
    let checks5 checks_push checks4 expect_parse_ok bounded_enum
    let bounded_trait %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "trait Hasher<.K: HashKey>:\n    fn hash %fn .K i32\n"
    let checks6 checks_push checks5 expect_parse_ok bounded_trait
    let bounded_impl %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "impl <.K: HashKey, .H: Hasher<.K>> HashKey for .H:\n    fn hash %fn .K i32 \\key:\n        0\n"
    let checks7 checks_push checks6 expect_parse_ok bounded_impl
    let misplaced_binder %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "fn add %fn i32 i32 <.T>:\n"
    let checks8 checks_push checks7 expect_parse_err_code_span misplaced_binder "parser.syntax.legacy_token" 19 20
    let unmatched_open %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "fn add <.T:\n"
    let checks9 checks_push checks8 expect_parse_err_code_span unmatched_open "parser.syntax.legacy_token" 7 8
    let unmatched_close %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "fn add >:\n"
    let checks10 checks_push checks9 expect_parse_err_code_span unmatched_close "parser.syntax.legacy_token" 7 8
    let intrinsic_empty %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#intrinsic \"unreachable\" <> ()\n"
    let checks11 checks_push checks10 expect_parse_ok intrinsic_empty
    let intrinsic_types %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#intrinsic \"store\" <i32> (16, (add 1 2))\n"
    let checks12 checks_push checks11 expect_parse_ok intrinsic_types
    let intrinsic_no_types %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#intrinsic \"unreachable\" ()\n"
    let checks13 checks_push checks12 expect_parse_ok intrinsic_no_types
    let grouped_type %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "fn apply %fn (fn i32 i32) (fn i32 i32) \\f:\n    f\n"
    let checks14 checks_push checks13 expect_parse_ok grouped_type
    let nested_groups %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "add (sub (add 4 3) 2) (mul 2 3)\n"
    let checks15 checks_push checks14 expect_parse_ok nested_groups
    let grouped_hole %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "let xs %Vec (.) unwrap_ok new\n"
    let checks16 checks_push checks15 expect_parse_ok grouped_hole
    let string_with_delimiters %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "print \"(,<>\"\n"
    let checks17 checks_push checks16 expect_parse_ok string_with_delimiters
    let call_types %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "add<i32> 1 2\n"
    let checks18 checks_push checks17 expect_parse_err_code_span call_types "parser.syntax.legacy_token" 3 4
    let call_binder %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "let xs<.T> new\n"
    let checks19 checks_push checks18 expect_parse_err_code_span call_binder "parser.syntax.legacy_token" 6 7
    let group_missing %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "add (sub 2 1\n"
    let checks20 checks_push checks19 expect_parse_err_code_span group_missing "parser.syntax.unclosed_delimiter" 4 5
    let group_extra %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "add 1 2)\n"
    let checks21 checks_push checks20 expect_parse_err_code_span group_extra "parser.syntax.unexpected_delimiter" 7 8
    let tuple_pair %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "(1, 2)\n"
    let checks22 checks_push checks21 expect_parse_err_code_span tuple_pair "parser.syntax.legacy_token" 2 3
    let intrinsic_trailing %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#intrinsic \"store\" <i32> (1,)\n"
    let checks23 checks_push checks22 expect_parse_err_code_span intrinsic_trailing "parser.syntax.unexpected_delimiter" 28 29
    let intrinsic_missing_type_close %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#intrinsic \"load\" <i32 (1)\n"
    let checks24 checks_push checks23 expect_parse_err_code_span intrinsic_missing_type_close "parser.syntax.unclosed_delimiter" 18 19
    let intrinsic_missing_args %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#intrinsic \"load\" <i32> 16\n"
    let checks25 checks_push checks24 expect_parse_err_code_span intrinsic_missing_args "parser.syntax.intrinsic" 24 26
    let intrinsic_missing_name %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#intrinsic load (1)\n"
    let checks26 checks_push checks25 expect_parse_err_code_span intrinsic_missing_name "parser.syntax.intrinsic" 11 15
    let nested_call_types %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "add (id<i32> 1) 2\n"
    let checks27 checks_push checks26 expect_parse_err_code_span nested_call_types "parser.syntax.legacy_token" 7 8
    let nested_tuple %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#intrinsic \"store\" <i32> (1,(2,3))\n"
    let checks28 checks_push checks27 expect_parse_err_code_span nested_tuple "parser.syntax.legacy_token" 30 31
    let many_separators %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#intrinsic \"store\" <i32> (1,,3)\n"
    let checks29 checks_push checks28 expect_parse_err_code_span many_separators "parser.syntax.unexpected_delimiter" 28 29
    let shown checks_print_report checks29
    checks_exit_code shown
```

## 型制約のコロンと型式の括弧を越えて仮引数と関数本体の範囲を特定する

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#target std
#indent 4
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/syntax/parser/module_parser" as *
#import "std/test" as *

fn check_extent %fn SelfhostSyntaxRange fn i32 fn i32 fn i32 fn i32 Result unit str \syntax\first\count\start\end:
    match syntax:
        SelfhostSyntaxRange::Empty: Result::Err "missing syntax range"
        SelfhostSyntaxRange::Range range:
            let tokens and eq range.first_token first eq range.token_count count
            let span and eq range.span.start start eq range.span.end end
            if and tokens span Result::Ok unit Result::Err "unexpected syntax range"

fn main %impure fn void i32 \void:
    let source "fn apply <.T: Clone> %fn (fn .T .T) fn .T .T \\f\\x:\n    f x\n"
    let ast unwrap_ok selfhost_parse_module_source source
    let item unwrap selfhost_module_ast_get &ast 0
    let header unwrap item.declaration
    let body unwrap item.declaration_body
    let checks0 checks_new
    let checks1 checks_push checks0 check_extent header.type_annotation 8 14 21 44
    let checks2 checks_push checks1 check_extent header.lambda_header 22 4 45 49
    let checks3 checks_push checks2 check_extent body.envelope 29 3 55 58
    let checks4 checks_push checks3 check_extent body.first_expression 29 2 55 58
    selfhost_module_ast_free ast
    let shown checks_print_report checks4
    checks_exit_code shown
```

## 公開範囲と修飾子を区別して宣言名を取得する

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
```neplg2
#entry main
#target std
#indent 4
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/syntax/parser/module_parser" as *
#import "std/test" as *

fn check_header %impure fn str impure fn i32 impure fn i32 impure fn i32 impure fn bool impure fn SelfhostModuleDeclarationModifier Result unit str \source\keyword\start\end\is_public\expected:
    let ast unwrap_ok selfhost_parse_module_source source
    let item unwrap selfhost_module_ast_get &ast 0
    let header unwrap item.declaration
    let head unwrap header.head
    let single eq selfhost_module_ast_len &ast 1
    selfhost_module_ast_free ast
    let visible %bool match header.visibility:
        SelfhostModuleDeclarationVisibility::Private: not is_public
        SelfhostModuleDeclarationVisibility::Public: is_public
    let modifier %bool match header.modifier:
        SelfhostModuleDeclarationModifier::NoShadow:
            match expected:
                SelfhostModuleDeclarationModifier::NoShadow: true
                _: false
        SelfhostModuleDeclarationModifier::Linear:
            match expected:
                SelfhostModuleDeclarationModifier::Linear: true
                _: false
        SelfhostModuleDeclarationModifier::Ordinary:
            match expected:
                SelfhostModuleDeclarationModifier::Ordinary: true
                _: false
    let span and eq header.header_span.start 0 eq header.keyword_span.start keyword
    let name and eq head.span.start start eq head.span.end end
    if and single and visible and modifier and span name Result::Ok unit Result::Err "unexpected declaration header"

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let checks1 checks_push checks0 check_header "pub fn noshadow keep<.T> %fn .T .T \\x:\n    x\n" 4 16 20 true SelfhostModuleDeclarationModifier::NoShadow
    let checks2 checks_push checks1 check_header "pub linear enum Packet<.T>:\n    Sent %.T\n" 11 16 22 true SelfhostModuleDeclarationModifier::Linear
    let checks3 checks_push checks2 check_header "linear enum Ticket:\n    Issued\n" 7 12 18 false SelfhostModuleDeclarationModifier::Linear
    let checks4 checks_push checks3 check_header "fn linear %fn i32 i32 \\linear:\n    linear\n" 0 3 9 false SelfhostModuleDeclarationModifier::Ordinary
    let shown checks_print_report checks4
    checks_exit_code shown
```

## rejects_invalid_raw_and_dedent_states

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
#import "core/result" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/syntax/parser/module_parser" as *
#import "neplg2/core/syntax/token" as *
#import "std/test" as *

fn parser_test_token %fn TokenKind fn i32 fn i32 SelfhostToken \kind\start\end:
    selfhost_token_new kind source_span_new_unchecked 0 start end

fn expect_parse_err_code %impure fn Result SelfhostModuleAst SelfhostDiagnostic impure fn str Result unit str \r\expected:
    match r:
        Result::Err diag:
            check_eq expected selfhost_diag_code_name diag.code
        Result::Ok ast:
            selfhost_module_ast_free ast
            Result::Err "expected parser diagnostic"

fn raw_unclosed_tokens %impure fn void Vec SelfhostToken \void:
    let tokens0 %Vec SelfhostToken unwrap_ok v::new
    let tokens1 %Vec SelfhostToken unwrap_ok v::push tokens0 parser_test_token TokenKind::DirWasm 0 6
    let tokens2 %Vec SelfhostToken unwrap_ok v::push tokens1 parser_test_token TokenKind::Indent 7 7
    let tokens3 %Vec SelfhostToken unwrap_ok v::push tokens2 parser_test_token TokenKind::WasmText 8 19
    unwrap_ok v::push tokens3 parser_test_token TokenKind::Eof 19 19

fn extra_dedent_tokens %impure fn void Vec SelfhostToken \void:
    let tokens0 %Vec SelfhostToken unwrap_ok v::new
    let tokens1 %Vec SelfhostToken unwrap_ok v::push tokens0 parser_test_token TokenKind::Dedent 0 0
    unwrap_ok v::push tokens1 parser_test_token TokenKind::Eof 0 0

fn main %impure fn void i32 \void:
    let checks0 checks_new
    let pending_result %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_source "#wasm:\n"
    let checks1 checks_push checks0 expect_parse_err_code pending_result "parser.raw_block.expected_indent"
    let raw_source %str "#wasm:\n    local.get 0"
    let raw_tokens %Vec SelfhostToken raw_unclosed_tokens
    let raw_result %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_tokens raw_source &raw_tokens
    v::free raw_tokens
    let checks2 checks_push checks1 expect_parse_err_code raw_result "parser.raw_block.unclosed"
    let dedent_tokens %Vec SelfhostToken extra_dedent_tokens
    let dedent_result %Result SelfhostModuleAst SelfhostDiagnostic selfhost_parse_module_tokens "" &dedent_tokens
    v::free dedent_tokens
    let checks3 checks_push checks2 expect_parse_err_code dedent_result "parser.indent.invalid_dedent"
    let shown checks_print_report checks3
    checks_exit_code shown
```

## 宣言と指令の文字列を抽出する際の UTF-8 境界検査

入力トークンの範囲がソースと一致しない場合は `parser.token.index_unavailable` を返す。終端を超える範囲を切り詰めた文字列や、UTF-8 の文字の途中で切れた空文字列が構文木に登録されることを防ぐ。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4

#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/result" as *
#import "core/traits/eq" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/syntax/parser/module_parser" as *
#import "neplg2/core/syntax/token" as *

fn rejected %impure fn str impure fn TokenKind impure fn SelfhostModuleItemKind impure fn i32 impure fn i32 bool \source\kind\item_kind\start\end:
    let token selfhost_token_new kind source_span_new_unchecked 0 start end
    let empty %Vec SelfhostToken v::vec_empty
    let tokens %Vec SelfhostToken unwrap_ok v::push empty token
    let ast %SelfhostModuleAst unwrap_ok selfhost_module_ast_new
    let parsed selfhost_parser_push_item source &tokens 1 0 ast token item_kind
    v::free tokens
    match parsed:
        Result::Err diag: eq (selfhost_diag_code_name diag.code) "parser.token.index_unavailable"
        Result::Ok accepted:
            selfhost_module_ast_free accepted
            false

fn main %impure fn void i32 \void:
    let wrong_end rejected "fn あ" TokenKind::KwFn SelfhostModuleItemKind::FunctionDecl 0 4
    let past_end rejected "fn" TokenKind::KwFn SelfhostModuleItemKind::FunctionDecl 0 3
    let wrong_start rejected "あ" TokenKind::DirTarget SelfhostModuleItemKind::TargetDirective 1 3
    let reversed rejected "#target" TokenKind::DirTarget SelfhostModuleItemKind::TargetDirective 2 1
    if and and wrong_end past_end and wrong_start reversed 0 1
```
