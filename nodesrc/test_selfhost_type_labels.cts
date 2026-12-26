#!/usr/bin/env node
// 型ラベルの境界、束縛と推論変数の共有を字句解析から TypeArena への登録まで検査する。
const path: typeof import("node:path") = require("node:path");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#target core
#entry main
#no_prelude
#import "alloc/collections/vec" as v
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as string
#import "core/traits/eq" as *
#import "neplg2/core/check/expr/ascription" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/resolve/type_resolver" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/syntax/parser/module_parser" as *
#import "neplg2/core/ty/ty" as *

fn annotation %fn i32 str \mode:
    match mode:
        1: "fn f %fn T .T \\x:\n    x\n"
        2: "fn f %fn .i32 i32 \\x:\n    x\n"
        3: "fn f %fn .U .U \\x:\n    x\n"
        4: "fn f %fn . . \\x:\n    x\n"
        5: "fn f %fn . T \\x:\n    x\n"
        6: "fn f %fn .U .V \\x:\n    x\n"
        7: "fn f %fn .U .T \\x:\n    x\n"
        8: "fn f %fn Self .Self \\x:\n    x\n"
        9: "fn f %fn .impure .impure \\x:\n    x\n"
        10: "fn f %fn .U .U \\x:\n    x\n"
        11: "fn f %fn . . \\x:\n    x\n"
        12: "fn f %fn .i32 .i32 \\x:\n    x\n"
        _: "fn f %fn .T .T \\x:\n    x\n"

fn kind %fn &SelfhostTypeArena fn SelfhostTypeId i32 \arena\id:
    match selfhost_type_arena_get_kind arena id:
        Option::None:
            match selfhost_type_arena_inference_variable_id arena id:
                Option::Some _: 4
                Option::None: 0
        Option::Some ty:
            match ty:
                SelfhostTypeKind::Named: 1
                SelfhostTypeKind::Parameter: 2
                SelfhostTypeKind::I32: 3
                _: 0

fn describe %fn &SelfhostTypeArena fn SelfhostTypeId i32 \arena\id:
    match selfhost_type_arena_function_arg arena id 0:
        Option::None: -4
        Option::Some arg:
            match selfhost_type_arena_function_result arena id:
                Option::None: -5
                Option::Some ret:
                    let distinct add (mul (kind arena arg) 10) (kind arena ret)
                    if (eq arg ret) (add 100 distinct) distinct

fn project %impure fn bool impure fn &SelfhostTypeConstructorTable impure fn &str impure fn &SelfhostResolvedTypeTreeRoot i32 \simple\constructors\text\root:
    match selfhost_type_arena_new:
        Result::Err _: -1
        Result::Ok arena:
            match selfhost_type_arena_add_primitive arena SelfhostPrimitiveTypeKind::I32:
                Result::Err _: -1
                Result::Ok first:
                    let seeded selfhost_type_arena_alloc_into_arena first
                    let projected if:
                        simple
                        then: selfhost_type_project_root_into_arena seeded root
                        else: selfhost_type_project_root_with_constructors_into_arena seeded text constructors root
                    match projected:
                        Result::Err _: -1
                        Result::Ok allocated:
                            let id selfhost_type_arena_alloc_type_id &allocated
                            let updated selfhost_type_arena_alloc_into_arena allocated
                            let summary describe &updated id
                            selfhost_type_arena_free updated
                            summary

fn check_annotation %impure fn bool impure fn &SelfhostTypeConstructorTable impure fn &SelfhostTypeParameterEnv impure fn str i32 \simple\constructors\params\text:
    match lex_all text:
        Result::Err _: -1
        Result::Ok tokens:
            let range selfhost_parser_header_type_annotation_range &tokens v::len &tokens 0
            let built selfhost_type_prefix_list_from_syntax_range &tokens range
            v::free tokens
            match built:
                Result::Err _: -1
                Result::Ok items:
                    let reduced if:
                        simple
                        then: reduce text &items
                        else: reduce text constructors params &items
                    free items
                    match reduced:
                        Result::Err _: -1
                        Result::Ok root:
                            let summary project simple constructors &text &root
                            selfhost_resolved_type_tree_root_free root
                            summary

fn check_parameter %impure fn &SelfhostTypeConstructorTable impure fn i32 i32 \constructors\mode:
    let span source_span_empty_unchecked 0 0
    let name match mode:
        2: "i32"
        8: "Self"
        9: "impure"
        -1: "void"
        -2: "enum"
        -3: "1A"
        _: "T"
    match selfhost_type_parameter_env_new:
        Result::Err _: -1
        Result::Ok empty:
            match selfhost_type_parameter_env_add_checked empty name 0 span:
                Result::Err e:
                    match e.kind:
                        SelfhostTypeParameterEnvErrorKind::ReservedTypeParameterName: -10
                        _: -1
                Result::Ok added:
                    let params selfhost_type_parameter_env_add_result_into_env added
                    if:
                        eq mode -4
                        then:
                            match selfhost_type_parameter_env_add_checked params name 0 span:
                                Result::Err e:
                                    match e.kind:
                                        SelfhostTypeParameterEnvErrorKind::DuplicateTypeParameter: -11
                                        _: -1
                                Result::Ok twice:
                                    selfhost_type_parameter_env_free selfhost_type_parameter_env_add_result_into_env twice
                                    -12
                        else:
                            let summary check_annotation (or (eq mode 10) (eq mode 11)) constructors &params annotation mode
                            selfhost_type_parameter_env_free params
                            summary

fn tail_error %fn SelfhostExprAscriptionError i32 \error:
    match error:
        SelfhostExprAscriptionError::MissingExpressionTail _: -12
        _: -1

fn check_ascription %impure fn &SelfhostTypeConstructorTable impure fn i32 i32 \constructors\mode:
    let sample rem_s mode 10
    let text match sample:
        0: "%.T x"
        1: "%. x"
        2: "%fn .T .T x"
        3: "%i32 x"
        4: "%.T2 x"
        5: "%.T 42"
        _: "%.T"
    let n match sample:
        0: 4
        1: 3
        2: 7
        3: 3
        4: 4
        5: 4
        _: 3
    match lex_all text:
        Result::Err _: -1
        Result::Ok tokens:
            match selfhost_type_arena_new:
                Result::Err _:
                    v::free tokens
                    -1
                Result::Ok arena:
                    let syntax_range selfhost_syntax_range_new_unchecked 0 n source_span_new_unchecked 0 0 string::len text
                    if:
                        lt mode 30
                        then:
                            let result selfhost_expr_ascription_project_head_expectation &tokens text arena syntax_range
                            v::free tokens
                            match result:
                                Result::Err error: tail_error error
                                Result::Ok projection:
                                    let first selfhost_expr_ascription_head_projection_expression_first_token &projection
                                    let expected selfhost_expr_ascription_head_projection_expectation &projection
                                    selfhost_expr_ascription_head_projection_free projection
                                    add (mul 100 first) expected.span.end
                        else:
                            let result if:
                                lt mode 40
                                then: selfhost_expr_ascription_project_expectation &tokens text arena syntax_range
                                else: selfhost_expr_ascription_project_expectation &tokens text constructors arena syntax_range
                            v::free tokens
                            match result:
                                Result::Err error: tail_error error
                                Result::Ok projection:
                                    let tail selfhost_expr_ascription_projection_tail &projection
                                    let expected selfhost_expr_ascription_projection_expectation &projection
                                    selfhost_expr_ascription_projection_free projection
                                    match tail:
                                        SelfhostSyntaxRange::Range range: add (mul 100 range.first_token) expected.span.end
                                        SelfhostSyntaxRange::Empty: -2

fn main %impure fn i32 i32 \mode:
    match selfhost_type_constructor_table_new:
        Result::Err _: -1
        Result::Ok empty:
            match selfhost_type_constructor_table_add_checked empty "T" 0 source_span_empty_unchecked 0 0:
                Result::Err _: -1
                Result::Ok added:
                    let constructors selfhost_type_constructor_add_result_into_table added
                    let summary if:
                        ge mode 20
                        then: check_ascription &constructors mode
                        else: check_parameter &constructors mode
                    selfhost_type_constructor_table_free constructors
                    summary
`;

let compiled: WebAssembly.Module | undefined;
function run(mode: number, failAt = 0) {
    compiled ??= compile(source, {
        ...loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib")),
        ...allocatorFiles(),
    });
    const { result, requests, live } = observe(compiled, mode, failAt);
    assert.equal(live.size, 0, `mode ${mode}, allocation ${failAt}`);
    return { result, requests };
}

test("名前付き型、組み込み型、型パラメータと未束縛のラベルを区別する", () => {
    // 十の位は引数、一の位は結果を示す。両者の型 ID が一致する場合は 100 を加える。
    for (const [mode, expected] of [[0, 22], [1, 12], [2, 23], [3, 144], [4, 44], [5, 41], [6, 44], [7, 42], [8, 22], [9, 22], [10, 144], [11, 44], [12, 144]]) {
        assert.equal(run(mode).result, expected, `mode ${mode}`);
    }
});

test("予約語、不正な識別子、同名の型パラメータの重複宣言を区別する", () => {
    for (const mode of [-1, -2, -3]) assert.equal(run(mode).result, -10);
    assert.equal(run(-4).result, -11);
});

test("推論変数を登録する各段階の確保に失敗した場合も所有領域を解放する", () => {
    const complete = run(3);
    assert.equal(complete.result, 144);
    assert.ok(complete.requests.length > 0);
    for (let i = 1; i <= complete.requests.length; ++i) {
        assert.equal(run(3, i).result, -1, `allocation ${i}`);
    }
});

test("型ラベルを含む式注釈から式の先頭と注釈の末尾を復元する", () => {
    // 先頭のトークン番号と注釈の終了バイト位置を照合する。末尾に式がない場合は専用の診断を要求する。
    const expected = [303, 202, 609, 204, 304, 303, -12];
    for (const base of [20, 30, 40]) {
        for (const [index, answer] of expected.entries()) {
            assert.equal(run(base + index).result, answer, `mode ${base + index}`);
        }
    }
});

test("式注釈の各段階で確保に失敗した場合も入力と構築中の表を解放する", () => {
    for (const mode of [22, 32, 42]) {
        const complete = run(mode);
        assert.equal(complete.result, 609);
        assert.ok(complete.requests.length > 0);
        for (let i = 1; i <= complete.requests.length; ++i) {
            assert.equal(run(mode, i).result, -1, `mode ${mode}, allocation ${i}`);
        }
    }
});
