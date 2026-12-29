#!/usr/bin/env node
// 構文木の項目順を維持し、定義の登録順を反転して型検査と共通 IR の参照先を照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { before, test }: typeof import("node:test") = require("node:test");
const { ready, compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { header, examples }: import("./higher_order_cases.cts").HigherOrderCases = require("./higher_order_cases.cts");

const programs = [examples.typedOverloads, examples.inferredOverloads];
const aggregates = String.raw`#entry main
#target core
#no_prelude
struct Check:
    value %i32
enum Status:
    Check %i32
fn main %fn void i32 \void:
    let value %Check Check 4
    0
`;
const locals = String.raw`#entry main
#target core
#no_prelude
fn helper %fn i32 i32 \x: x
fn main %fn void i32 \void:
    fn id %fn bool bool \x: x
    fn id %fn i32 i32 \x: x
    let f %fn i32 i32 @id
    f helper 3
`;
const conflict = String.raw`#entry main
#target core
#no_prelude
struct Clash:
    value %i32
// 重複する宣言のバイト位置
enum Clash:
    Empty
fn main %fn void i32 \void: 0
`;

let main: (which: number, mode: number, x: number) => number;
before(async () => {
    await ready;
    const inputs = programs.map(({ body }, i) => `        ${i}: ${JSON.stringify(header + body)}`).join("\n");
    const compiler = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as text
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/module/loader" as *
#import "neplg2/core/syntax/ast/module_ast" as *
#import "neplg2/core/resolve/name_resolver" as *
#import "neplg2/core/check/module/function_body" as { selfhost_check_declared_functions }
#import "neplg2/core/lower/ir/entry" as { directives }
#import "neplg2/core/lower/ir/module" as { lower_declarations }
#import "compiler/ir/module" as ir
#import "compiler/ir/module/interpreter" as runtime

fn reverse_order %impure fn str impure fn &SelfhostModuleAst SelfhostNameScope \source\ast:
    let mut i selfhost_module_ast_len ast
    let mut state unwrap_ok selfhost_module_scope i
    while gt i 0:
        do:
            set i sub i 1
            let item unwrap selfhost_module_ast_get ast i
            set state unwrap_ok selfhost_name_scope_hoist_declaration_item source state i item
    state

fn run %impure fn str impure fn &SelfhostLoadedModuleTokens impure fn SelfhostNameScope impure fn i32 i32 \source\loaded\names\x:
    let eof source_span_empty_unchecked 17 text::len source
    let settings unwrap_ok directives selfhost_loaded_module_ast loaded eof
    let program unwrap_ok lower_declarations source loaded names settings
    let value unwrap_ok runtime::evaluate &program x
    ir::free program
    value

fn check %impure fn str impure fn &SelfhostLoadedModuleTokens impure fn SelfhostNameScope i32 \source\loaded\names:
    let ast selfhost_loaded_module_ast loaded
    let tokens selfhost_loaded_module_tokens_tokens loaded
    match selfhost_check_declared_functions source tokens ast names:
        Result::Err diagnostic:
            let code selfhost_diag_code_name diagnostic.code
            if text::eq code "checker.expression.invalid_state":
                then: -1
                else if text::eq code "resolve.item.name_conflict":
                    then:
                        let label unwrap diagnostic.primary_label
                        label.span.start
                    else: -3
        Result::Ok summary:
            if or gt summary.deferred_expressions 0 gt summary.deferred_functions 0:
                then: -2
                else: summary.checked_expressions

fn invalid_slot %impure fn i32 i32 \slot:
    let pending selfhost_name_binding_pending "value" SelfhostDefKind::Function source_span_empty_unchecked 7 0
    let initial unwrap_ok selfhost_module_scope 1
    let scope unwrap_ok selfhost_name_scope_add_declaration initial 0 pending
    match selfhost_name_scope_add_declaration scope slot pending:
        Result::Ok unexpected:
            free unexpected
            0
        Result::Err e:
            match e:
                StdErrorKind::InvalidOperation: 1
                StdErrorKind::IndexOutOfBounds: 2
                _: 3

fn inspect %impure fn str impure fn i32 impure fn i32 i32 \source\mode\x:
    let loaded unwrap_ok selfhost_load_module_tokens SelfhostVirtualFile 17 "first.nepl" source
    let ast selfhost_loaded_module_ast &loaded
    let scope if or eq mode 0 eq mode 6:
        then: unwrap_ok selfhost_name_scope_hoist_module_declarations source ast
        else: reverse_order source ast
    let result match mode:
        2: check source &loaded scope
        3:
            let second unwrap_ok selfhost_load_module_tokens SelfhostVirtualFile 18 "second.nepl" source
            let value check source &second scope
            selfhost_loaded_module_tokens_free second
            value
        4:
            let copy unwrap_ok selfhost_name_scope_fork &scope
            free scope
            check source &loaded copy
        6: check source &loaded scope
        _: run source &loaded scope x
    selfhost_loaded_module_tokens_free loaded
    result

fn main %impure fn i32 impure fn i32 impure fn i32 i32 \which\mode\x:
    let source match which:
${inputs}
        ${programs.length}: ${JSON.stringify(aggregates)}
        ${programs.length + 1}: ${JSON.stringify(locals)}
        _: ${JSON.stringify(conflict)}
    if eq mode 5:
        then: invalid_slot x
        else: inspect source mode x
`, compilerSources("neplg2/core/lower/", "neplg2/core/check/expr/", "neplg2/core/check/module/",
        "neplg2/core/resolve/name_resolver", "neplg2/core/resolve/name_resolver/", "neplg2/core/resolve/type_resolver/"));
    main = new WebAssembly.Instance(compiler).exports.main as typeof main;
});

test("登録順に依存しない直接呼び出しと関数値の選択", () => {
    programs.forEach(({ values }, which) => {
        for (const [input, expected] of values) {
            assert.equal(main(which, 0, input), expected);
            assert.equal(main(which, 1, input), expected);
        }
    });
});

test("型宣言、同名の構成子、複製した宣言表の照合", () => {
    assert.equal(main(programs.length, 2, 0), 2);
    assert.equal(main(programs.length, 4, 0), 2);
});

test("局所関数と外側の関数を参照するオーバーロード", () => {
    assert.equal(main(programs.length + 1, 2, 0), 5);
});

test("登録順に依存しない重複宣言の診断位置", () => {
    const at = Buffer.from(conflict).lastIndexOf("Clash");
    assert.equal(main(programs.length + 2, 6, 0), at);
    assert.equal(main(programs.length + 2, 2, 0), at);
});

test("同じ名前とバイト位置を持つ別ファイルの宣言表の拒否", () => {
    assert.equal(main(programs.length, 3, 0), -1);
});

test("同じ項目の二重登録と範囲外の位置の区別", () => {
    assert.equal(main(0, 5, 0), 1);
    assert.equal(main(0, 5, -1), 2);
    assert.equal(main(0, 5, 1), 2);
});
