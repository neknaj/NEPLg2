#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { fnSignaturePattern, stripNeplComments } = require("./source_policy/nepl_source_view");

const repoRoot = path.resolve(__dirname, "..");
const modules = [
    {
        name: "kpfenwick",
        collection: "fenwick",
        operations: [
            ["create", "new", ["i32"], "Result Fenwick Diag"],
            ["cleanup", "free", ["Fenwick"], "unit"],
            ["update", "add", ["Fenwick", "i32", "i32"], "Result Fenwick FenwickAddError"],
            ["query", "sum_prefix", ["&Fenwick", "i32"], "Result i32 Diag"],
            ["query", "sum_range", ["&Fenwick", "i32", "i32"], "Result i32 Diag"],
        ],
    },
    {
        name: "kpdsu",
        collection: "disjoint_set",
        operations: [
            ["create", "new", ["i32"], "Result DisjointSet Diag"],
            ["cleanup", "free", ["DisjointSet"], "unit"],
            ["observer", "find", ["&DisjointSet", "i32"], "Result i32 Diag"],
            ["observer", "same", ["&DisjointSet", "i32", "i32"], "Result bool Diag"],
            ["mutation", "union", ["DisjointSet", "i32", "i32"], "Result DisjointSet DisjointSetUpdateError"],
            ["observer", "size", ["&DisjointSet", "i32"], "Result i32 Diag"],
        ],
    },
];

function implementation(modulePath) {
    return stripNeplComments(fs.readFileSync(path.join(repoRoot, "stdlib", modulePath + ".nepl"), "utf8"));
}

for (const { name, collection, operations } of modules) {
    const facade = implementation("kp/" + name);
    const root = "alloc/collections/" + collection;
    assertNoRawMemoryBoundary(name, facade);
    assert.ok(facade.includes('pub #import "' + root + '" as @merge'), name + " must re-export the collection");
    assert.doesNotMatch(facade, /\bpub\s+fn\b/, name + " must not introduce owner-handle wrappers");
    assert.ok(implementation(root).includes('pub #import "./' + collection + '/api" as @merge'));
    const api = implementation(root + "/api");
    for (const [file, operation, args, result] of operations) {
        assert.ok(api.includes('pub #import "./api/' + file + '" as @merge'));
        const code = implementation(root + "/api/" + file);
        const signature = fnSignaturePattern(operation, args, result, { public: true, effect: "impure" });
        assert.match(code, new RegExp(signature + "\\b"), name + " must expose the typed " + operation + " API");
        const raw = operation === "new" ? "i32\\s+i32" : "i32";
        assert.doesNotMatch(code, new RegExp("\\bpub\\s+fn\\s+" + operation + "\\s+%(?:impure\\s+)?fn\\s+" + raw + "\\b"),
            name + " must not expose raw i32 owner handles");
    }
}

console.log("kp Fenwick/DSU owner-boundary regression passed");

function assertNoRawMemoryBoundary(moduleName, implementation) {
    for (const rawImport of [
        /#import\s+"core\/mem"/,
        /#import\s+"core\/mem\/internal"/,
        /#import\s+"core\/mem\/allocator"/,
        /#import\s+"core\/mem\/raw"/,
    ]) {
        assert.doesNotMatch(
            implementation,
            rawImport,
            `${moduleName} must not be a raw-memory-boundary module`,
        );
    }

    for (const rawHelper of [
        /\balloc_raw\b/,
        /\bdealloc_raw\b/,
        /\bload(?:_i32)?\b/,
        /\bstore(?:_i32)?\b/,
        /\bmem_ptr_addr\b/,
        /\bdata_mem_ptr\b/,
    ]) {
        assert.doesNotMatch(
            implementation,
            rawHelper,
            `${moduleName} must not manipulate raw storage directly`,
        );
    }
}
