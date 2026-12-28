#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const repoRoot = path.resolve(__dirname, "..");
const relPath = "stdlib/kp/kpprefix.nepl";
const source = fs.readFileSync(path.join(repoRoot, relPath), "utf8");
const implementation = source
    .split(/\r?\n/)
    .filter((line) => !/^\s*\/\//.test(line))
    .join("\n");

for (const rawImport of [
    /#import\s+"core\/mem"/,
    /#import\s+"core\/mem\/internal"/,
    /#import\s+"core\/mem\/allocator"/,
    /#import\s+"core\/mem\/raw"/,
]) {
    assert.doesNotMatch(
        implementation,
        rawImport,
        "kpprefix must not be a raw-memory-boundary module; raw storage belongs behind Vec APIs",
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
        "kpprefix must not manipulate raw prefix storage directly",
    );
}

for (const name of ["prefix_build_i32", "prefix_range_sum_i32"]) {
    assert.doesNotMatch(
        implementation,
        new RegExp(`\\b(?:pub\\s+)?fn\\s+${name}\\b`),
        `kpprefix.${name} must not reintroduce raw i32 storage-address APIs`,
    );
}

assert.match(
    implementation,
    /pub\s+struct\s+PrefixI32:\s*\n\s+data\s+%Vec\s+i32\b/,
    "PrefixI32 must own a typed Vec<i32> prefix buffer instead of a raw pointer and length pair",
);
assert.doesNotMatch(
    implementation,
    /\bimpl\s+Copy\s+for\s+PrefixI32\b|\bimpl\s+Clone\s+for\s+PrefixI32\b/,
    "PrefixI32 owns storage and must not be Copy or Clone",
);
assert.match(
    implementation,
    /pub\s+fn\s+new\s+%impure\s+fn\s+Vec\s+i32\s+Result\s+PrefixI32\s+Diag\b/,
    "new must return Result<PrefixI32, Diag>",
);
assert.match(
    implementation,
    /pub\s+fn\s+sum_range\s+%impure\s+fn\s+&PrefixI32\s+impure\s+fn\s+i32\s+impure\s+fn\s+i32\s+Result\s+i32\s+Diag\b/,
    "sum_range must borrow PrefixI32 and return Result<i32, Diag>",
);

console.log("kpprefix owner-boundary regression passed");
