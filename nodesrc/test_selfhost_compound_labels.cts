#!/usr/bin/env node
// モジュール全体を読み込まず、先頭の型注釈から推論した局所ラベルと失敗時の所有権を検査する。
const path: typeof import("node:path") = require("node:path");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as string
#import "neplg2/core/check/expr/annotation_labels" as *
#import "neplg2/core/check/expr/ascription" as *
#import "neplg2/core/check/expr/call_candidate" as *
#import "neplg2/core/check/expr/candidate_collection" as *
#import "neplg2/core/check/module/function_bindings" as *
#import "neplg2/core/check/module/local_type_label" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/resolve/name_resolver" as *
#import "neplg2/core/resolve/type_resolver/constructor" as *
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/syntax/parser/range" as { lower_bound }
#import "neplg2/core/syntax/token" as *
#import "neplg2/core/ty/effect" as *
#import "neplg2/core/ty/ty" as *

fn sample %fn i32 str \mode:
    match mode:
        0: "%fn i32 .T %fn i32 bool f"
        1: "%fn .T .U %fn i32 bool f"
        2: "%fn .T .T %fn i32 i32 f"
        3: "%fn . . %fn i32 bool f"
        4: "%fn .T .U %fn .U .T %fn i32 bool f"
        5: "%fn .T fn .U .T %fn i32 fn bool i32 f"
        6: "%.T %i32 x"
        _: "%fn .T .U %fn i32 bool f"

fn describe %fn &SelfhostTypeArena fn str fn &SelfhostFunctionBindings i32 \arena\source\bindings:
    let labels visible_labels callables bindings
    let mut code 0
    let mut i 0
    while lt i v::len labels:
        do:
            match v::get labels i:
                Option::None: set code -100
                Option::Some label:
                    let name label.span
                    let weight if string::range_eq source name.start name.end ".T" 1 10
                    let value match selfhost_type_arena_get_kind arena label.ty:
                        Option::None: -100
                        Option::Some kind:
                            match kind:
                                SelfhostTypeKind::I32: 1
                                SelfhostTypeKind::Bool: 2
                                _: -100
                    set code add code mul weight value
            set i add i 1
    code

fn resolve %impure fn &SelfhostTypeArena impure fn str impure fn &Vec SelfhostToken impure fn &Vec AnnotationSlot impure fn SelfhostTypeId impure fn bool i32 \arena\source\tokens\slots\actual\forward:
    match selfhost_name_scope_new:
        Result::Err _: -1
        Result::Ok scope:
            let span source_span_empty_unchecked 0 0
            let signature selfhost_callable_signature_new SelfhostDefId 0 actual SelfhostEffectKind::Pure SelfhostGenericInferenceState::NoneRequired span
            let table module_signatures v::empty empty_constructors
            let empty function_bindings &scope source tokens SelfhostSyntaxRange::Empty arena &table signature
            free table
            free scope
            match empty:
                Result::Err _: -1
                Result::Ok initial:
                    match bind_annotation_labels initial source arena slots actual forward:
                        Result::Err diag:
                            let code selfhost_diag_code_name diag.code
                            if string::eq code "type.annotation.mismatch":
                                then: -2
                                else: if string::eq code "type.generic_call.unresolved_type_args" -3 -1
                        Result::Ok bindings:
                            let result describe arena source &bindings
                            free bindings
                            result

fn project %impure fn str impure fn &Vec SelfhostToken impure fn SelfhostSyntaxRange impure fn &Vec AnnotationSlot impure fn bool i32 \source\tokens\range\slots\forward:
    match selfhost_type_arena_new:
        Result::Err _: -1
        Result::Ok arena:
            match ascribed_statement tokens source none arena range none none some slots:
                Result::Err _: -1
                Result::Ok projected:
                    let wanted projected.expected
                    let next ascribed_arena projected
                    let result match wanted:
                        Option::None: -10
                        Option::Some requirement: resolve &next source tokens slots requirement.expected_type forward
                    selfhost_type_arena_free next
                    result

fn main %impure fn i32 i32 \mode:
    let source sample mode
    match lex_all source:
        Result::Err _: -1
        Result::Ok tokens:
            let n string::len source
            let range selfhost_syntax_range_new_unchecked 0 lower_bound &tokens n source_span_new_unchecked 0 0 n
            let result match annotation_slots &tokens range:
                Result::Err _: -1
                Result::Ok slots:
                    let code project source &tokens range &slots eq mode 7
                    v::free slots
                    code
            v::free tokens
            result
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

test("複合型のラベルを初出位置に対応付け、反復、匿名、連続する注釈と前方参照を区別する", () => {
    // 一の位が .T、十の位が .U であり、1 は i32、2 は bool を示す。
    for (const [mode, expected] of [2, 21, 1, 0, -2, 21, 1, -3].entries()) {
        assert.equal(run(mode).result, expected, `mode ${mode}`);
    }
});

test("型ラベルの記録、対応表の作成、束縛の登録で確保に失敗しても所有領域を解放する", () => {
    const complete = run(1);
    assert.equal(complete.result, 21);
    assert.ok(complete.requests.length > 0);
    for (let i = 1; i <= complete.requests.length; ++i) {
        assert.equal(run(1, i).result, -1, `allocation ${i}`);
    }
});
