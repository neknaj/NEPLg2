#!/usr/bin/env node
// 処理結果の所有権と診断列の確保失敗を独立に検査する。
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
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/outcome" as *

fn warning %fn void SelfhostDiagnostic \void:
    selfhost_diag_warning SelfhostDiagnosticCode::Parser SelfhostParserDiagnosticCode::TokenIndex "warning"

fn recover %impure fn Result Vec i32 Vec i32 i32 \result:
    match result:
        Result::Ok payload:
            let n unwrap v::get &payload 0
            v::free payload
            n
        Result::Err payload:
            let n unwrap v::get &payload 0
            v::free payload
            sub 0 n

fn owner %impure fn Vec i32 impure fn bool i32 \payload\success:
    let carried %Result Vec i32 Vec i32 if success (Result::Ok payload) (Result::Err payload)
    let initial outcome carried
    let mut current %Result SelfhostOutcome Vec i32 Vec i32 DiagnosticPushError Vec i32 Vec i32 Result::Ok initial
    let mut i 0
    while lt i 17:
        do:
            set current match current:
                Result::Ok state:
                    set i add i 1
                    state |> push_diagnostic warning
                Result::Err e:
                    set i 17
                    Result::Err e
    match current:
        Result::Ok state:
            let n diagnostic_count &state
            let present is_some diagnostic_at &state 16
            let valid and eq n 17 and present not has_errors &state
            let value recover into_result state
            if valid value 0
        Result::Err e:
            let oom match e.kind:
                StdErrorKind::OutOfMemory:
                    true
                _:
                    false
            let value recover into_result e
            if oom add 100 value 0

fn replace %impure fn Vec i32 impure fn bool i32 \payload\success:
    let carried %Result Vec i32 Vec i32 if success (Result::Ok payload) (Result::Err payload)
    let initial outcome carried
    match push_diagnostic empty_diagnostics warning:
        Result::Err _:
            free initial @v::free @v::free
            -2
        Result::Ok diagnostics:
            let prior with_diagnostics initial diagnostics
            let before diagnostic_count &prior
            let current with_diagnostics prior empty_diagnostics
            let after diagnostic_count &current
            free current @v::free @v::free
            if and eq before 1 eq after 0 42 0

fn main %impure fn i32 i32 \mode:
    match mode:
        0:
            let state %SelfhostOutcome i32 str outcome Result::Ok 42
            let n diagnostic_count &state
            let failed has_errors &state
            let value unwrap_ok into_result state
            if and eq n 0 not failed value 0
        3:
            let mut items empty_diagnostics
            let mut i 0
            while lt i 4096:
                do:
                    set items unwrap_ok push_diagnostic items warning
                    set i add i 1
            let failed has_errors &items
            let n diagnostic_count &items
            free items
            if failed 0 n
        _:
            let empty %Vec i32 v::vec_empty
            match v::push empty 42:
                Result::Ok payload:
                    if lt mode 4 (owner payload eq mode 1) (replace payload eq mode 4)
                Result::Err e:
                    v::free v::vec_push_error_vec e
                    -1
`;

let compiled: WebAssembly.Module | undefined;
function moduleForTests() {
    return compiled ??= compile(source, allocatorFiles());
}

test("空の診断列にはバッファを確保せず、大量の警告をエラーに数えない", () => {
    const module = moduleForTests();
    const empty = observe(module, 0);
    assert.equal(empty.result, 42);
    assert.deepEqual(empty.requests, []);
    const many = observe(module, 3);
    assert.equal(many.result, 4096);
    assert.equal(many.live.size, 0);
});

test("診断の初回確保と拡張の各失敗時に Ok と Err のどちらの Vec も回収できる", () => {
    const module = moduleForTests();
    for (const [mode, expected] of [[1, 42], [2, -42]]) {
        const success = observe(module, mode);
        assert.equal(success.result, expected);
        assert.equal(success.live.size, 0);
        assert.ok(success.requests.length >= 3);
        for (let i = 1; i <= success.requests.length; ++i) {
            const failed = observe(module, mode, i);
            assert.equal(failed.result, i === 1 ? -1 : 100 + expected);
            assert.deepEqual(failed.requests, success.requests.slice(0, i));
            assert.equal(failed.live.size, 0);
        }
    }
});

test("診断列の置換時に旧バッファを解放し、処理結果を選択したコールバックへ移す", () => {
    const module = moduleForTests();
    for (const mode of [4, 5]) {
        const run = observe(module, mode);
        assert.equal(run.result, 42);
        assert.equal(run.requests.length, 2);
        assert.equal(run.live.size, 0);
        const failed = observe(module, mode, 2);
        assert.equal(failed.result, -2);
        assert.equal(failed.live.size, 0);
    }
});
