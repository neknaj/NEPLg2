#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { stripNeplComments } = require("./source_policy/nepl_source_view");

const repoRoot = path.resolve(__dirname, "..");
const relPath = "stdlib/kp/kpsearch.nepl";
const source = fs.readFileSync(path.join(repoRoot, relPath), "utf8");
const implementation = stripNeplComments(source);

for (const rawImport of [
    /#import\s+"core\/mem"/,
    /#import\s+"core\/mem\/internal"/,
    /#import\s+"core\/mem\/allocator"/,
    /#import\s+"core\/mem\/raw"/,
]) {
    assert.doesNotMatch(
        implementation,
        rawImport,
        "kpsearch must be implemented through typed Vec APIs, not raw-memory-boundary imports",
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
        "kpsearch must not manipulate Vec storage through raw addresses",
    );
}

for (const name of [
    "lower_bound_i32",
    "upper_bound_i32",
    "contains_i32",
    "count_equal_range_i32",
    "unique_sorted_i32",
    "lower_bound_vec_i32",
    "upper_bound_vec_i32",
    "contains_vec_i32",
    "count_equal_range_vec_i32",
    "unique_sorted_vec_i32",
    "unique_sorted_vec_i32_get",
    "unique_sorted_vec_i32_len",
]) {
    assert.doesNotMatch(
        implementation,
        new RegExp(`\\b(?:pub\\s+)?fn\\s+${name}\\b`),
        `kpsearch.${name} must not reintroduce raw or type-specific entry points`,
    );
}

for (const [name, signature] of [
    ["lower_bound", /^pub fn lower_bound <\.T: Ord&Copy> %fn &Vec \.T fn \.T i32\s+\\/m],
    ["upper_bound", /^pub fn upper_bound <\.T: Ord&Copy> %fn &Vec \.T fn \.T i32\s+\\/m],
    ["contains_sorted", /^pub fn contains_sorted <\.T: Ord&Copy> %fn &Vec \.T fn \.T bool\s+\\/m],
    ["count_equal_range", /^pub fn count_equal_range <\.T: Ord&Copy> %fn &Vec \.T fn \.T i32\s+\\/m],
    ["unique_sorted", /^pub fn unique_sorted <\.T: Ord&Copy> %impure fn Vec \.T UniqueSortedVec \.T\s+\\/m],
    ["len", /^pub fn len <\.T> %fn &UniqueSortedVec \.T i32\s+\\/m],
    ["get", /^pub fn get <\.T: Copy> %fn &UniqueSortedVec \.T fn i32 Option \.T\s+\\/m],
    ["free", /^pub fn free <\.T: Copy> %impure fn UniqueSortedVec \.T unit\s+\\/m],
]) {
    assert.match(
        implementation,
        signature,
        `kpsearch.${name} must expose the typed Vec boundary signature`,
    );
}

assert.match(
    implementation,
    /^pub struct UniqueSortedVec<\.T>:\s+vec %Vec \.T\s+len %i32\s*$/m,
    "The compacted result must retain a typed owner and a separate logical length",
);

console.log("kpsearch Vec API boundary regression passed");
