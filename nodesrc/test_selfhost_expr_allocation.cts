#!/usr/bin/env node
// 名前解決、パイプ、関数値の型推論、数値リテラル、末尾のブロックで確保に失敗した場合の診断と解放を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const source = String.raw`#entry main
#target core
#indent 4
#import "neplg2/core/check/expr/stage1" as *
fn main %impure fn i32 i32 \mode:
    allocation_case mode
`;

// 試験専用の仮想モジュール内で、各入力の初期化から式木の解放までを 1 回ずつ実行する。
const fixture = String.raw`
pub fn allocation_case %impure fn i32 i32 \mode:
    match mode:
        0: check_expression "x |> add x" ExpressionScope::BooleanInteger ExpressionCheck::SelectedTarget PipeSelection 1 (SelfhostDefId 2) 2
        1: check_expression "x |> add x" ExpressionScope::IntegerBoolean ExpressionCheck::SelectedTarget PipeSelection 0 (SelfhostDefId 1) 2
        2: check_expression "x |> add false" ExpressionScope::BooleanInteger SelfhostCallReduceErrorKind::PipeTargetNoApplicableCandidate
        3: check_expression "1 |> add 2 |> add 3" ExpressionScope::UnaryBinary ExpressionCheck::SelectedTarget PipeSelection 1 (SelfhostDefId 1) 2
        4: check_expression "add 1:\n    unit; add 1 1" ExpressionScope::Binary ExpressionCheck::BlockSequence
        5: check_expression "add 1 1" ExpressionScope::UnaryBinary ExpressionCheck::Prefix
        6: check_expression "1 |> add 2" ExpressionScope::Duplicate SelfhostCallReduceErrorKind::PipeTargetAmbiguous
        7: check_expression "takes @add" ExpressionScope::GenericConsumer ExpressionCheck::FunctionValue (SelfhostDefId 0)
        8: check_expression "@add |> takes" ExpressionScope::GenericConsumer ExpressionCheck::FunctionValue (SelfhostDefId 0)
        9: check_expression "takes @add" ExpressionScope::GenericAmbiguous SelfhostCallReduceErrorKind::ArgumentFunctionValueAmbiguous
        10: check_expression "takes @add" ExpressionScope::GenericMismatch SelfhostCallReduceErrorKind::ArgumentFunctionValueTypeMismatch
        _: 2
`;

test("式の検査で確保に失敗した場合は候補の選択を中止し、試行中の領域を解放する", () => {
    const files = loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib"));
    const stage = "/stdlib/neplg2/core/check/expr/stage1.nepl";
    assert.ok(files[stage]);
    const module = compile(source, { ...files, ...allocatorFiles(), [stage]: files[stage] + fixture });
    for (let mode = 0; mode <= 10; ++mode) {
        const success = observe(module, mode);
        assert.equal(success.result, 0, `mode ${mode}`);
        assert.equal(success.live.size, 0, `mode ${mode}`);
        assert.ok(success.requests.length > 0);
        for (let i = 1; i <= success.requests.length; ++i) {
            const failed = observe(module, mode, i);
            const message = `mode ${mode}, allocation ${i}`;
            assert.equal(failed.result, 1, message);
            assert.equal(failed.live.size, 0, message);
        }
    }
});
