#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { legacyTypeSyntaxView, stripNeplComments } = require("./source_policy/nepl_source_view");

const repoRoot = path.resolve(__dirname, "..");
const charRelPath = "stdlib/core/char.nepl";
const bytebuilderAppendRelPath = "stdlib/alloc/io/bytebuilder/append.nepl";
const charSrc = fs.readFileSync(path.join(repoRoot, charRelPath), "utf8");
const bytebuilderAppendSrc = fs.readFileSync(path.join(repoRoot, bytebuilderAppendRelPath), "utf8");
const charCode = legacyTypeSyntaxView(charSrc);
const bytebuilderAppendCode = stripNeplComments(bytebuilderAppendSrc);

function neplFunctionBody(src, name) {
    const re = new RegExp(`(?:pub\\s+)?fn\\s+${name}\\b[\\s\\S]*?(?=\\n(?:pub\\s+)?fn\\s+|\\nstruct\\s+|\\nenum\\s+|\\n#|$)`);
    const match = src.match(re);
    assert.ok(match, `${name} must be defined`);
    return match[0];
}

assert.match(
    charCode,
    /\bpub\s+fn\s+char_utf8_byte_at\b[\s\S]*Option<i32>/,
    "char_utf8_byte_at must expose byte absence as Option<i32>",
);
for (const name of ["char_utf8_byte1", "char_utf8_byte2", "char_utf8_byte3"]) {
    assert.doesNotMatch(
        charCode,
        new RegExp(`\\bpub\\s+fn\\s+${name}\\b`),
        `${name} must not be a public precondition-based byte accessor`,
    );
}

const byteAtBody = neplFunctionBody(charCode, "char_utf8_byte_at");
assert.match(byteAtBody, /\bmatch\s+idx:/, "char_utf8_byte_at must branch by byte index");
assert.match(byteAtBody, /\bOption::None\b|\bnone\b/, "char_utf8_byte_at must return None for absent bytes");
assert.match(byteAtBody, /\bchar_utf8_len\b/, "char_utf8_byte_at must derive absence from the encoded length");

assert.doesNotMatch(
    bytebuilderAppendCode,
    /\bchar_utf8_byte[123]\b/,
    "bytebuilder must not call raw UTF-8 tail byte helpers directly",
);
const pushChar = bytebuilderAppendCode.split(/\r?\n(?=\S)/)
    .filter(block => /^pub\s+fn\s+push\s+%fn\s+ByteBuilder\s+fn\s+char\b/.test(block));
assert.equal(pushChar.length, 1, "expected exactly one ByteBuilder character overload");
const [pushAtBody] = pushChar;
assert.match(
    pushAtBody,
    /\blet\s+count\s+char_utf8_len\s+c\s+match\s+reserve\s+builder\s+count:[\s\S]*\bmatch\s+char_utf8_byte_at\s+c\s+idx:/,
    "reserve the complete encoded character before writing any byte",
);
assert.match(
    pushAtBody,
    /\bOption::Some\s+byte:\s+match\s+store\s+mem_ptr_add\s+ptr\s+add\s+start\s+idx\s+byte:/,
    "bytebuilder must write only present UTF-8 bytes",
);
assert.equal(pushAtBody.match(/\bbyte_builder_with_len\b/g)?.length, 1);
assert.match(
    pushAtBody,
    /\bOption::None:\s+set\s+written\s+false[\s\S]*\bResult::Err\s+_:\s+set\s+written\s+false\s+if\s+written:\s+then:\s+Result::Ok\s+byte_builder_with_len\s+reserved\s+add\s+start\s+count\s+else:\s+Result::Err\s+ByteBuilderError\s+reserved\s+StdErrorKind::InvalidOperation\b/,
    "publish the complete character on success and preserve the prior length on failure",
);

console.log("stdlib char UTF-8 byte contract regression passed");
