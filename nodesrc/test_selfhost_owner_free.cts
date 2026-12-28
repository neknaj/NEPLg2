#!/usr/bin/env node
// 同名の free を選択してインポートし、各所有者が確保した領域の解放を観測する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const imports = [
    '#import "alloc/collections/vec" as { free }',
    '#import "neplg2/core/resolve/name_resolver" as { free, SelfhostNameScope, SelfhostDefKind, selfhost_name_binding_pending, selfhost_name_scope_new, selfhost_name_scope_add_binding, selfhost_name_scope_add_result_def_id, selfhost_name_scope_add_result_into_scope }',
    '#import "neplg2/core/syntax/parser/body_segmenter" as { free, SelfhostBodySegmentKind, selfhost_body_segment_new, selfhost_body_segment_list_new }',
    '#import "neplg2/core/check/expr/checked_tree" as { free, SelfhostCheckedExprNodeKind, selfhost_checked_expr_node_new, selfhost_checked_expr_tree_new, selfhost_checked_expr_tree_add_node, into_tree }',
    '#import "neplg2/core/check/expr/value_evidence" as { free, selfhost_value_type_evidence_new, selfhost_value_type_evidence_table_new, selfhost_value_type_evidence_table_add }',
    '#import "neplg2/core/check/expr/candidate_collection" as { free, SelfhostCallableSignatureTable, selfhost_callable_signature_new, selfhost_callable_signature_table_new, selfhost_callable_signature_table_add, selfhost_callable_signature_table_fork, signature_entries }',
];

function fixture(order: readonly string[]) {
    return String.raw`#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "core/math/i32" as *
#import "core/result" as *
#import "neplg2/core/infra/span" as { source_span_new_unchecked }
#import "neplg2/core/ty/ty" as { selfhost_type_id_new }
#import "neplg2/core/ty/effect" as { SelfhostEffectKind }
#import "neplg2/core/check/expr/argument_payload" as { SelfhostCheckedArgumentKind }
#import "neplg2/core/check/expr/call_candidate" as { SelfhostGenericInferenceState }
#import "neplg2/core/syntax/ast/module_ast" as { selfhost_syntax_range_new_unchecked, selfhost_syntax_range_empty }
${order.join("\n")}

fn duplicate %impure fn &SelfhostCallableSignatureTable i32 \original:
    match selfhost_callable_signature_table_fork original:
        Result::Ok fork:
            let size v::len signature_entries &fork
            free fork
            size
        Result::Err kind:
            match kind:
                StdErrorKind::OutOfMemory: -1
                _: -2

fn main %impure fn i32 i32 \copy:
    let span source_span_new_unchecked 1 0 3
    let ty selfhost_type_id_new 0
    let binding selfhost_name_binding_pending "add" SelfhostDefKind::Function span
    let bound unwrap_ok selfhost_name_scope_add_binding unwrap_ok selfhost_name_scope_new binding
    let id selfhost_name_scope_add_result_def_id &bound
    let names selfhost_name_scope_add_result_into_scope bound
    let evidence selfhost_value_type_evidence_new id ty span
    let values unwrap_ok selfhost_value_type_evidence_table_add unwrap_ok selfhost_value_type_evidence_table_new evidence
    let signature selfhost_callable_signature_new id ty SelfhostEffectKind::Pure SelfhostGenericInferenceState::NoneRequired span
    let signatures unwrap_ok selfhost_callable_signature_table_add unwrap_ok selfhost_callable_signature_table_new signature
    let range selfhost_syntax_range_new_unchecked 0 1 span
    let segment selfhost_body_segment_new SelfhostBodySegmentKind::ExpressionLine range selfhost_syntax_range_empty
    let segments selfhost_body_segment_list_new unwrap_ok v::push v::empty segment
    let node selfhost_checked_expr_node_new ty span SelfhostCheckedExprNodeKind::Value SelfhostCheckedArgumentKind::I32Literal 42
    let tree into_tree unwrap_ok selfhost_checked_expr_tree_add_node selfhost_checked_expr_tree_new node
    let ids unwrap_ok v::push v::empty id
    let status if eq copy 0 0 duplicate &signatures
    let intact eq v::len signature_entries &signatures 1
    let release %impure fn SelfhostNameScope unit free
    release names
    free values
    signatures |> free
    free segments
    free tree
    free ids
    if intact status -3
`;
}

test("5 型の所有者と Vec の free を import 順、前置式、パイプ、関数型で選択する", () => {
    const files = allocatorFiles();
    for (const order of [imports, [...imports].reverse()]) {
        const source = fixture(order);
        assert.doesNotMatch(source, /[()（）﹙﹚]/u);
        const module = compile(source, files);
        const original = observe(module, 0);
        assert.equal(original.result, 0);
        assert.ok(original.requests.length >= 6);
        assert.equal(original.live.size, 0);
        assert.equal(original.frees, original.requests.length);

        const copied = observe(module, 1);
        assert.equal(copied.result, 1);
        assert.equal(copied.live.size, 0);
        assert.equal(copied.frees, copied.requests.length);
        assert.ok(copied.requests.length > original.requests.length);
        assert.deepEqual(copied.requests.slice(0, original.requests.length), original.requests);
        for (let i = original.requests.length + 1; i <= copied.requests.length; ++i) {
            const failed = observe(module, 1, i);
            assert.equal(failed.result, -1);
            assert.deepEqual(failed.requests, copied.requests.slice(0, i));
            assert.equal(failed.live.size, 0);
            assert.equal(failed.frees, i - 1);
        }
    }
});
