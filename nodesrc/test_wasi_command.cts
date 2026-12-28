#!/usr/bin/env node
// main の返り値と WASI コマンドの終了方法を、ホストの呼び出し回数とともに確認する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

function source(target: string, body: string, type = "i32") {
    return String.raw`#entry check
#target ${target}
#no_prelude

fn check %fn void ${type} \void:
    ${body}
`;
}

function load(program: WebAssembly.Module) {
    const exits: number[] = [];
    const stopped = new Error("process exited");
    const { exports } = new WebAssembly.Instance(program, {
        wasi_snapshot_preview1: {
            proc_exit(code: number) {
                exits.push(code);
                throw stopped;
            },
        },
    });
    return {
        exits, stopped, main: exports.main as () => number, start: exports._start as () => unknown,
    };
}

for (const target of ["std", "wasi", "wasix"]) {
    test(target + " の非ゼロ終了は proc_exit にだけ渡す", () => {
        const program = compile(source(target, "7"));
        assert.deepEqual(WebAssembly.Module.imports(program),
            [{ module: "wasi_snapshot_preview1", name: "proc_exit", kind: "function" }]);
        const { exits, stopped, main, start } = load(program);
        assert.equal(main(), 7);
        assert.deepEqual(exits, []);
        assert.throws(start, error => error === stopped);
        assert.deepEqual(exits, [7]);
    });
}

test("終了コードが 0 なら _start は値を返さずに終了する", () => {
    const { start, main, exits } = load(compile(source("std", "0")));
    assert.equal(main(), 0);
    assert.equal(start(), undefined);
    assert.deepEqual(exits, []);
});

test("Wasm 上で i32 と表現される真偽値を終了コードに使わない", () => {
    const program = compile(source("wasi", "true", "bool"));
    assert.deepEqual(WebAssembly.Module.imports(program), []);
    const { main, start } = load(program);
    assert.equal(main(), 1);
    assert.equal(start(), undefined);
});

test("ホストを必要としない core の入口は従来の返り値を保持する", () => {
    const program = compile(source("core", "7"));
    assert.deepEqual(WebAssembly.Module.imports(program), []);
    const { main, start } = load(program);
    assert.equal(main(), 7);
    assert.equal(start(), 7);
});

test("unit を返す入口は proc_exit を必要としない", () => {
    const program = compile(source("std", "unit", "unit"));
    assert.deepEqual(WebAssembly.Module.imports(program), []);
    const { start, exits } = load(program);
    assert.equal(start(), undefined);
    assert.deepEqual(exits, []);
});

test("引数を必要とする入口では宣言位置に診断を出す", () => {
    const program = source("std", "n").replace("void i32 \\void", "i32 i32 \\n");
    assert.throws(() => compile(program), /backend\.wasm\.function_signature_unsupported/);
});

test("明示した proc_exit の宣言を検査し、同じ import を入口からも呼ぶ", () => {
    function exitSource(result: string) {
        return String.raw`#entry main
#target std
#no_prelude
#extern "wasi_snapshot_preview1" "proc_exit" fn finish %impure fn i32 ${result}
fn main %impure fn void i32 \void:
    finish 9;
    2
`;
    }
    const program = compile(exitSource("unit"));
    assert.deepEqual(WebAssembly.Module.imports(program),
        [{ module: "wasi_snapshot_preview1", name: "proc_exit", kind: "function" }]);
    const { start, exits, stopped } = load(program);
    assert.throws(start, error => error === stopped);
    assert.deepEqual(exits, [9]);
    assert.throws(() => compile(exitSource("i32")), /backend\.wasm\.extern_signature_unsupported/);
});
