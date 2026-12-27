#!/usr/bin/env node
// 文書例の確保処理を 1 件ずつ失敗させ、回収した入力と未解放の領域を検査する。
const path: typeof import("node:path") = require("node:path");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { parseFile } = require("./parser.js");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

type Example = { code: string; ret: number };
const root = path.resolve(__dirname, "..", "stdlib");
function examples(file: string): Example[] {
    return parseFile(path.join(root, "alloc", "collections", "vec", file + ".nepl")).doctests;
}

const types = examples("types");
const push = examples("mutation/push");
const cases = [
    { title: "空の Vec への追加", docs: types, marker: "match push empty 9:", expected: 0, setup: 0, requests: 1 },
    { title: "再確保を伴う追加", docs: push, marker: "fn recover_growth ", expected: 9, setup: 1, requests: 1 },
    { title: "写像", docs: types, marker: "match map v @square:", expected: 9, setup: 1, requests: 1 },
    { title: "分割した 2 群の格納", docs: types, marker: "fn recover_partition ", expected: 2, setup: 1, requests: 2 },
    { title: "整列前の入力の回収", docs: types, marker: "let x unwrap get &sorted 0", expected: 6, setup: 1, requests: 1 },
    { title: "整列前の入力と原因の回収", docs: types, marker: "fn recover_sort ", expected: 1, setup: 1, requests: 1 },
];

for (const { title, docs, marker, expected, setup, requests } of cases) {
    test(title + "で確保に失敗した際の所有権を検査する", () => {
        const found = docs.filter((example) => example.code.includes(marker));
        assert.equal(found.length, 1, marker);
        const entry = found[0];
        const module = compile(entry.code, { ...loadStdlibVfsFromFs(root), ...allocatorFiles() });
        const complete = observe(module, 0);
        assert.equal(complete.result, entry.ret);
        assert.equal(complete.live.size, 0);
        assert.equal(complete.requests.length, setup + requests);
        for (let i = setup + 1; i <= complete.requests.length; ++i) {
            const failed = observe(module, 0, i);
            assert.equal(failed.result, expected, `確保要求 ${i}`);
            assert.equal(failed.live.size, 0, `確保要求 ${i} で未解放の領域が残った`);
        }
    });
}
