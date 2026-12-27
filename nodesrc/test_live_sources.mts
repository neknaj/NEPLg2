import { strict as assert } from "node:assert";
import { test } from "node:test";
import { compilerSources } from "./live/sources.mts";

test("同梱コンパイラのキャッシュは推移的な import の変更を区別する", () => {
    const entry = "/examples/compiler/rpn/main.nepl";
    const dir = "/examples/compiler/rpn/";
    const files = new Map([
        [entry, "./frontend ./frontend.nepl"],
        [dir + "frontend.nepl", "compiler/ir/model ../rpn/main"],
        ["/stdlib/compiler/ir/model.nepl", "./types"],
        ["/stdlib/compiler/ir/types.nepl", ""],
        ["/stdlib/unused.nepl", ""],
    ]);
    const reads = new Set<string>();
    function collect(version = "build") {
        reads.clear();
        return compilerSources(entry, version, text => text ? text.split(" ") : [], path => {
            assert.ok(!reads.has(path));
            reads.add(path);
            const source = files.get(path);
            if (source === undefined) throw new Error("missing " + path);
            return source;
        });
    }
    const original = collect();
    assert.equal(original.source, files.get(entry));
    assert.equal(reads.size, 4);
    assert.deepEqual(Object.keys(original.files), [dir + "frontend.nepl", "/stdlib/compiler/ir/model.nepl",
        "/stdlib/compiler/ir/types.nepl"]);
    files.set("/stdlib/unused.nepl", "invalid");
    assert.deepEqual(collect(), original);
    assert.notEqual(collect("other build").key, original.key);
    files.set("/stdlib/compiler/ir/types.nepl", "../ir/model");
    assert.notEqual(collect().key, original.key);
    files.set("/stdlib/compiler/ir/types.nepl", "");
    files.set(dir + "frontend.nepl", "compiler/ir/model");
    assert.notEqual(collect().key, original.key);
    files.delete("/stdlib/compiler/ir/types.nepl");
    assert.throws(() => collect(), /missing \/stdlib\/compiler\/ir\/types\.nepl/);
});
