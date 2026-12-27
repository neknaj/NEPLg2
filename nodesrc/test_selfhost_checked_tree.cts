#!/usr/bin/env node
// 検査済みの式木を構築し、借用元と複製先のインデックス、値、所有権を確認する。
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
#import "neplg2/core/check/expr/argument_payload" as *
#import "neplg2/core/check/expr/call_candidate" as *
#import "neplg2/core/check/expr/checked_tree" as *
#import "neplg2/core/check/expr/checked_tree_id" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/resolve/name_resolver" as *
#import "neplg2/core/ty/effect" as *
#import "neplg2/core/ty/ty" as *

fn classify %fn StdErrorKind i32 \kind:
    match kind:
        StdErrorKind::OutOfMemory:
            -1
        StdErrorKind::InvalidOperation:
            -2
        _:
            -3

fn valid %fn &SelfhostCheckedExprTree fn SelfhostCheckedExprId fn SelfhostCheckedExprId fn i32 bool \tree\call\sequence_id\n:
    let call_node unwrap selfhost_checked_expr_tree_get_node tree call
    let block_node unwrap selfhost_checked_expr_tree_get_node tree sequence_id
    let last sub n 1
    let callee unwrap first_impure_call tree
    let location_ok and (eq callee.start 14) and (eq callee.end 19) (eq call_node.span.start 10)
    let argument_ok match call_node.kind:
        SelfhostCheckedExprNodeKind::DirectCall payload:
            let item unwrap selfhost_checked_expr_tree_get_argument tree payload.arguments last
            match item.kind:
                SelfhostCheckedArgumentKind::UnitValue:
                    eq item.start_index 3
                _:
                    false
        _:
            false
    let block_ok match block_node.kind:
        SelfhostCheckedExprNodeKind::BlockSequence ids:
            let child unwrap selfhost_checked_expr_tree_get_expr_id tree ids last
            eq (selfhost_checked_expr_id_index child) (selfhost_checked_expr_id_index call)
        _:
            false
    let size_ok and (eq 2 selfhost_checked_expr_tree_node_len tree) and (eq n selfhost_checked_expr_tree_argument_len tree) (eq n selfhost_checked_expr_tree_expr_len tree)
    and location_ok and size_ok and argument_ok block_ok

fn fork_tree %impure fn SelfhostCheckedExprTree impure fn SelfhostCheckedExprId impure fn SelfhostCheckedExprId impure fn i32 i32 \tree\call\sequence_id\n:
    let forked selfhost_checked_expr_tree_fork &tree
    let original_ok valid &tree call sequence_id n
    selfhost_checked_expr_tree_free tree
    match forked:
        Result::Err kind:
            if original_ok classify kind -4
        Result::Ok fork:
            let success and original_ok valid &fork call sequence_id n
            selfhost_checked_expr_tree_free fork
            if success n -4

fn build %impure fn &Vec SelfhostCheckedArgument impure fn bool i32 \arguments\invalid_block:
    let span source_span_new_unchecked 1 10 20
    let ty selfhost_type_id_new 7
    let candidate selfhost_callable_candidate_new "callee" (SelfhostDefId 9) ty SelfhostEffectKind::Impure SelfhostGenericInferenceState::NoneRequired span
    let n v::len arguments
    let tree selfhost_checked_expr_tree_new
    match selfhost_checked_expr_tree_add_direct_call tree candidate ty span (source_span_new_unchecked 1 14 19) arguments:
        Result::Err kind:
            classify kind
        Result::Ok added:
            let call added.expr_id
            let first into_tree added
            let id if invalid_block (unwrap_ok selfhost_checked_expr_id_new_result 1) call
            match v::filled n id:
                Result::Err kind:
                    selfhost_checked_expr_tree_free first
                    classify kind
                Result::Ok ids:
                    match selfhost_checked_expr_tree_add_block_sequence first ty span ids:
                        Result::Err kind:
                            classify kind
                        Result::Ok sequence:
                            let sequence_id sequence.expr_id
                            let second into_tree sequence
                            fork_tree second call sequence_id n

fn exercise %impure fn i32 i32 \mode:
    let span source_span_new_unchecked 1 10 12
    let ty selfhost_type_id_new 7
    let n if lt mode 0 1 mode
    let argument if:
        eq mode -1
        then:
            selfhost_checked_argument_checked_expr 3 4 ty span (unwrap_ok selfhost_checked_expr_id_new_result 0)
        else:
            selfhost_checked_argument_unit_value 3 4 ty span
    match v::filled n argument:
        Result::Err kind:
            classify kind
        Result::Ok arguments:
            let result build &arguments (eq mode -2)
            let kept eq n v::len &arguments
            v::free arguments
            if kept result -5

fn main %impure fn i32 i32 \mode:
    if:
        eq mode -3
        then:
            let empty selfhost_checked_expr_tree_new
            let forked selfhost_checked_expr_tree_fork &empty
            selfhost_checked_expr_tree_free empty
            match forked:
                Result::Err e:
                    classify e
                Result::Ok tree:
                    let n selfhost_checked_expr_tree_node_len &tree
                    selfhost_checked_expr_tree_free tree
                    n
        else:
            exercise mode
`;

let compiled: WebAssembly.Module | undefined;
function moduleForTests() {
    return compiled ??= compile(source, allocatorFiles());
}

test("空の式木の複製でバッファを確保せず、自己参照と空のブロックを拒否する", () => {
    const module = moduleForTests();
    const empty = observe(module, -3);
    assert.equal(empty.result, 0);
    assert.deepEqual(empty.requests, []);
    for (const mode of [-1, -2, 0]) {
        const invalid = observe(module, mode);
        assert.equal(invalid.result, -2);
        assert.equal(invalid.live.size, 0);
    }
});

test("長い引数列とブロックでも、確保回数を増やさず、複製先が同じ式 ID を参照する", () => {
    const module = moduleForTests();
    const small = observe(module, 1);
    assert.equal(small.result, 1);
    assert.equal(small.live.size, 0);
    const large = observe(module, 32768);
    assert.equal(large.result, 32768);
    assert.equal(large.live.size, 0);
    assert.equal(large.requests.length, small.requests.length);
});

test("式木の作成と複製の各確保失敗時に、借用元を保持し、全ての所有領域を解放する", () => {
    const module = moduleForTests();
    const run = observe(module, 17);
    assert.equal(run.result, 17);
    assert.equal(run.live.size, 0);
    assert.ok(run.requests.length > 0);
    for (let i = 1; i <= run.requests.length; ++i) {
        const failed = observe(module, 17, i);
        assert.equal(failed.result, -1);
        assert.deepEqual(failed.requests, run.requests.slice(0, i));
        assert.equal(failed.live.size, 0);
    }
});
