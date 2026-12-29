#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { fnSignaturePattern, stripNeplComments } = require("./source_policy/nepl_source_view");

const repoRoot = path.resolve(__dirname, "..");
const charRelPath = "stdlib/core/char.nepl";
const bytebuilderAppendRelPath = "stdlib/alloc/io/bytebuilder/append.nepl";
const charSrc = fs.readFileSync(path.join(repoRoot, charRelPath), "utf8");
const bytebuilderAppendSrc = fs.readFileSync(path.join(repoRoot, bytebuilderAppendRelPath), "utf8");
const charCode = stripNeplComments(charSrc);
const bytebuilderAppendCode = stripNeplComments(bytebuilderAppendSrc);

function neplFunctionBody(src, name) {
    const re = new RegExp(`(?:pub\\s+)?fn\\s+${name}\\b[\\s\\S]*?(?=\\n(?:pub\\s+)?fn\\s+|\\nstruct\\s+|\\nenum\\s+|\\n#|$)`);
    const match = src.match(re);
    assert.ok(match, `${name} must be defined`);
    return match[0];
}

assert.match(
    charCode,
    new RegExp(fnSignaturePattern("char_utf8_byte_at", ["char", "i32"], "Option i32", { public: true })),
    "char_utf8_byte_at must expose byte absence as Option i32",
);
for (const name of ["char_utf8_byte1", "char_utf8_byte2", "char_utf8_byte3"]) {
    assert.doesNotMatch(
        charCode,
        new RegExp(`\\bpub\\s+fn\\s+${name}\\b`),
        `${name} must not be a public precondition-based byte accessor`,
    );
}

const byteAtBody = neplFunctionBody(charCode, "char_utf8_byte_at");
assert.match(byteAtBody, /\\\w+\\(\w+):[\s\S]*?\bmatch\s+\1:/, "char_utf8_byte_at must branch by byte index");
assert.match(byteAtBody, /\bOption::None\b|\bnone\b/, "char_utf8_byte_at must return None for absent bytes");
assert.match(byteAtBody, /\bchar_utf8_len\b/, "char_utf8_byte_at must derive absence from the encoded length");

assert.doesNotMatch(
    bytebuilderAppendCode,
    /\bchar_utf8_byte[123]\b/,
    "bytebuilder must not call raw UTF-8 tail byte helpers directly",
);
// 引数名を宣言から取得し、予約した区間と書き込み後に公開する区間を照合する。
function builderOverload(signature) {
    const candidates = bytebuilderAppendCode.split(/\n(?=\S)/)
        .filter(block => signature.test(block));
    assert.equal(candidates.length, 1, String(signature));
    return candidates[0].replace(/\s+/g, " ").trim();
}

function captures(body, pattern) {
    const match = pattern.exec(body);
    assert.ok(match, String(pattern));
    return match.slice(1);
}

const push = builderOverload(/^pub\s+fn\s+push\s+%fn\s+ByteBuilder\s+fn\s+char\b/);
const [, char, length] = captures(push, /\\(\w+)\\(\w+): let (\w+) char_utf8_len \2 match reserve \1 \3:/);
const [reserved, start] = captures(push, /Result::Ok (\w+): let (\w+) len &\1\b/);
const [, , writer, offset, count, input] = captures(push,
    /ByteBuilderStorage::Owned (\w+): let (\w+) (?:%MemPtr u8 )?region_ptr \1 match (\w+) mem_ptr_add \2 (\w+) (\w+) (\w+):/);
assert.deepEqual([offset, count, input], [start, length, char]);
assert.match(push, /match reserve \w+ \w+: Result::Err (\w+): Result::Err \1\b/);
assert.ok(push.includes(`Result::Ok _: Result::Ok byte_builder_with_len ${reserved} add ${start} ${length}`));
assert.doesNotMatch(push, /\bstore\b/);
assert.equal(push.match(/\bbyte_builder_with_len\b/g)?.length, 1);
const [, returned] = captures(push, /Result::Err (\w+): Result::Err ByteBuilderError (\w+) \1\b/);
assert.equal(returned, reserved);

// バイトの取得と格納がともに成功した場合に限り次の位置へ進む。
const write = builderOverload(new RegExp("^" + fnSignaturePattern(
    writer, ["MemPtr u8", "i32", "char"], "Result unit StdErrorKind", { public: false },
)));
const [ptr, size, value, index, active] = captures(write,
    /\\(\w+)\\(\w+)\\(\w+): let mut (\w+) 0 let mut (\w+) true while and \5 lt \4 \2:/);
assert.ok(write.includes(`match char_utf8_byte_at ${value} ${index}:`));
const [, address, at] = captures(write, /Option::Some (\w+): match store mem_ptr_add (\w+) (\w+) \1:/);
assert.deepEqual([address, at], [ptr, index]);
assert.ok(write.includes(`Result::Ok _: set ${index} add ${index} 1`));
assert.equal(write.match(new RegExp(`\\bset ${index}\\b`, "g"))?.length, 1);
assert.ok(write.includes(`Option::None: set ${active} false`));
assert.ok(write.includes(`Result::Err _: set ${active} false`));
assert.ok(write.endsWith(`if eq ${index} ${size}: then: Result::Ok unit else: Result::Err StdErrorKind::InvalidOperation`));

console.log("stdlib char UTF-8 byte contract regression passed");
