#!/usr/bin/env node
// 同じ要素を追加する新旧のプログラムで、出力と確保要求を比較する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { loadCompilerFromDist } = require("./compiler_loader.js");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

type Kind = "array" | "object";

function program(kind: Kind, legacy: boolean) {
    const array = kind === "array";
    const push = legacy ? `json_${kind}_push b ${array ? "" : '"k" '}json_number 1`
        : `push b ${array ? "json 1" : 'json_member "k" json 1'}`;
    const finish = legacy ? `json_serialize json_${kind} b`
        : `unwrap_ok serialize json unwrap_ok finish b`;
    return String.raw`#entry main
#target core
#import "alloc/encoding/json" as *
#import "core/math" as *
#import "core/result" as *

fn main %fn i32 str \n:
    let mut b unwrap_ok json_${kind}_new
    let mut i 0
    while lt i n:
        do:
            set b unwrap_ok ${push}
            set i add i 1
    ${finish}
`;
}

function check(memory: WebAssembly.Memory, ptr: number, expected: Buffer) {
    const size = new DataView(memory.buffer).getUint32(ptr, true);
    assert.deepEqual(Buffer.from(memory.buffer, ptr + 4, size), expected);
}

async function compare(dist: string, legacy: boolean) {
    const { api } = await loadCompilerFromDist(path.resolve(dist));
    const allocator = allocatorFiles(api.get_bundled_stdlib_vfs());
    const rows = [];
    for (const kind of ["array", "object"] as const) {
        const source = program(kind, legacy);
        function build(files: Record<string, string>) {
            const compiler = new api.CompilerSession();
            try {
                return new WebAssembly.Module(compiler.compile_source_with_vfs_and_profile(
                    "/virtual/entry.nepl", source, files, "release",
                ));
            } finally {
                compiler.free();
            }
        }
        const plain = build({});
        const instrumented = build(allocator);
        for (const n of [0, 1, 16, 128, 512, 1024]) {
            const expected = Buffer.from(kind === "array" ? "[" + Array(n).fill("1").join(",") + "]"
                : "{" + Array(n).fill('"k":1').join(",") + "}");
            const { main, memory } = new WebAssembly.Instance(plain).exports;
            assert.ok(memory instanceof WebAssembly.Memory && typeof main === "function");
            check(memory, main(n), expected);
            const run = observe(instrumented, n);
            check(run.memory, run.result, expected);
            assert.equal(run.memory.buffer.byteLength, memory.buffer.byteLength);
            rows.push({
                kind, n, bytes: expected.length, calls: run.requests.length,
                requested: run.requests.reduce((a, b) => a + b, 0),
                aggregateBytes: run.aggregateBytes, frees: run.frees,
                finalKiB: memory.buffer.byteLength / 1024,
            });
        }
    }
    return rows;
}

async function main() {
    const [, , before, after] = process.argv;
    assert.ok(before && after, "node nodesrc/measure_json_builder.cts OLD_DIST NEW_DIST");
    const oldRows = await compare(before, true);
    const newRows = await compare(after, false);
    console.log(JSON.stringify({ node: process.version, v8: process.versions.v8, before: oldRows, after: newRows }, null, 2));
}

main().catch(error => {
    console.error(error);
    process.exitCode = 1;
});
