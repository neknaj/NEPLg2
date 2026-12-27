#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const repoRoot = path.resolve(__dirname, "..");

function source(relPath) {
    return fs.readFileSync(path.join(repoRoot, relPath), "utf8").replace(/\r\n/g, "\n");
}

function precedingDoc(code, declarationNeedle) {
    const index = code.indexOf(declarationNeedle);
    assert.notEqual(index, -1, `missing declaration: ${declarationNeedle}`);
    const before = code.slice(0, index).split("\n");
    const doc = [];
    let cursor = before.length - 1;
    while (cursor >= 0 && before[cursor].trim() === "") {
        cursor -= 1;
    }
    while (cursor >= 0 && before[cursor].trimStart().startsWith("//:")) {
        doc.push(before[cursor]);
        cursor -= 1;
    }
    return doc.reverse().join("\n");
}

function assertIncludes(code, needle, message) {
    assert.ok(code.includes(needle), message);
}

function assertReportDoc(code, declarationNeedle, reportName) {
    const doc = precedingDoc(code, declarationNeedle);
    assertIncludes(doc, "neplg2:test[stdio, normalize_newlines]", `${reportName} must use stdout-normalized doctest metadata`);
    assertIncludes(doc, `test_report_new "${reportName}"`, `${reportName} report doctest is missing`);
    assertIncludes(doc, "### [契約/けいやく]", `${reportName} must document stable contract`);
    assertIncludes(doc, "### [現在/げんざい]の[実装/じっそう]", `${reportName} must separate current implementation notes`);
    assertIncludes(doc, "### [計算量/けいさんりょう]", `${reportName} must document complexity`);
    return doc;
}

const hash32 = source("stdlib/core/hash/hash32.nepl");
const fnv = source("stdlib/core/hash/fnv1a32.nepl");
const sha256Api = source("stdlib/alloc/hash/sha256/api.nepl");

for (const [declaration, reportName] of [
    ["pub fn mix %fn i32 i32 \\x:", "hash32_mix_doc"],
    ["pub fn hash32 %fn bool i32 \\key:", "hash32_bool_doc"],
    ["pub fn hash32 %fn i32 i32 \\key:", "hash32_i32_doc"],
    ["pub fn hash32 %fn u8 i32 \\key:", "hash32_u8_doc"],
    ["pub fn hash32 %fn i64 i32 \\key:", "hash32_i64_doc"],
    ["pub fn hash32 %fn str i32 \\s:", "hash32_str_doc"],
]) {
    assertReportDoc(hash32, declaration, reportName);
}

for (const [declaration, reportName] of [
    ["pub struct Fnv1a32:", "fnv1a32_struct_doc"],
    ["pub fn new %fn void Fnv1a32 \\void:", "new_fnv1a32_doc"],
    ["pub fn update %fn Fnv1a32 fn i32 Fnv1a32 \\state\\byte:", "fnv1a32_update_doc"],
    ["pub fn update %fn Fnv1a32 fn str fn i32 fn i32 Fnv1a32 \\state\\source\\start\\end:", "hash32_hash_bytes_loop_doc"],
    ["pub fn finalize %fn Fnv1a32 i32 \\state:", "fnv1a32_finalize_doc"],
]) {
    assertReportDoc(fnv, declaration, reportName);
}

assertReportDoc(sha256Api, "pub fn sha256_free %impure fn Sha256 unit \\ctx:", "sha256_free_doc");

for (const [code, reportName] of [
    [hash32, "hash32_module_doc"],
    [fnv, "fnv1a32_module_doc"],
]) {
    assertIncludes(code, `test_report_new "${reportName}"`, `${reportName} module doctest is missing`);
}

function rubyText(code) {
    return code.split("\n").filter(line => line.startsWith("//:")).join("\n")
        .replace(/\[([^\[\]\n/]+)\/[ぁ-ゖー]+\]/gu, "$1");
}

for (const snippet of [
    "`i32` のビット列",
    "UTF-8 の各バイト",
    "NUL",
    "MurmurHash3",
    "上位 32 ビット",
    "下位 32 ビット",
    "衝突",
    "O(n)",
    "追加領域は O(1)",
]) {
    assertIncludes(rubyText(hash32), snippet, `hash32 must document input, mixing and cost: ${snippet}`);
}

for (const snippet of [
    "0x811c9dc5",
    "16777619",
    "(hash xor byte) * 16777619",
    "0..255",
    "符号付き `i32`",
    "32 ビット",
    "大域変数、ホスト関数、ヒープの動的確保",
    "[start, end)",
    "`start < 0`",
    "`start >= end`",
    "`start >= len source`",
    "`byte_at_or`",
    "無効な位置の値は混合しない",
    "O(1)",
]) {
    assertIncludes(rubyText(fnv), snippet, `FNV-1a must document state and byte range handling: ${snippet}`);
}

for (const snippet of [
    "`new_sha256` / `sha256_update` / `sha256_free` / `sha256_finalize`",
    "public API の所有権契約と副作用境界",
    "buffer 解放は副作用境界なので、この helper は `impure fn`",
    "`ctx` owner を消費し",
    "`Sha256.buffer` field",
    "sha256_free ctx",
]) {
    assertIncludes(sha256Api, snippet, `sha256_free docs must pin owner-closing impure boundary: ${snippet}`);
}

assert.doesNotMatch(
    hash32,
    /#import\s+"alloc\/string"\s+as\s+string/,
    "hash32 must not import the allocation-bearing string API to read a length",
);

console.log("stdlib hash32 doc report contract passed");
