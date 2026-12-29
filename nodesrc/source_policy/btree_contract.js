"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { parseFile } = require("../parser");

function sourceFile(name) {
    return path.resolve(__dirname, "../../stdlib/alloc/collections", name + ".nepl");
}

// 型注釈を変換せず、コンパイラに渡す宣言と実装を検査する。
function source(name) {
    return fs.readFileSync(sourceFile(name), "utf8").replace(/\r\n/g, "\n");
}

function implementation(name) {
    return source(name).replace(/^[ \t]*\/\/.*\n/gm, "");
}

// 各例の入力、期待する標準出力、終了コードを同じテストから取得する。
function verifyReports(collection, part, reports, rejected = 0) {
    const { doctests } = parseFile(sourceFile(collection + "/" + part));
    const failures = doctests.filter(example => example.tags.includes("compile_fail"));
    assert.equal(failures.length, rejected, "missing non-Copy rejection examples");
    for (const example of failures) {
        assert.deepEqual(example.diag_codes, ["type.trait_bound.unsatisfied"]);
    }
    const examples = doctests.filter(example => !example.tags.includes("compile_fail"));
    const expected = new Set(reports.map(name => collection + "_" + name + "_doc"));
    assert.equal(examples.length, expected.size);
    for (const example of examples) {
        const match = /^test_report name="(\w+)" count=([1-9]\d*) failed=0\n/.exec(example.stdout);
        assert.ok(match, "expected a nonempty test report");
        const [, name, count] = match;
        assert.ok(expected.delete(name), "unexpected or duplicate report " + name);
        assert.deepEqual(example.tags, ["stdio", "normalize_newlines"], name);
        assert.equal(example.exit_code, 0, name);
        assert.equal(example.stdout.match(/^assertion index=\d+ status=ok /gm)?.length, Number(count), name);
        assert.ok(example.code.includes('test_report_new "' + name + '"'), name);
        assert.match(example.code, /\btest_report_print_stdout\b/, name);
        assert.match(example.code, /\btest_report_exit_code\b/, name);
        assert.doesNotMatch(example.code, /\bchecks_(?:new|exit_code|print_report)\b/, name);
    }
    assert.equal(expected.size, 0);
}

function verifyStorage(collection, reports, rejected) {
    verifyReports(collection, "storage", reports, rejected);
    const name = collection + "/storage";
    const code = implementation(name);
    for (const text of ["Option::None", "0 <= idx < len0 <= cap", "O(cap)", "CapacityExceeded", "OutOfMemory"]) {
        assert.ok(source(name).includes(text), "missing storage contract " + text);
    }
    assert.match(code, /match slots::next_capacity cap0:/);
    assert.match(code, /if tree::fits cap1:/);
    assert.match(code, /Result::Ok next_storage:\s+match tree::allocate cap1:\s+Result::Err d:\s+free next_storage\s+Result::Err BTree(?:Map|Set)InsertError (?:hm|set0) d/);
    assert.match(code, /Result::Ok next_table:\s+let len0 [^\n]+\s+let storage [^\n]+\s+let table [^\n]+\s+copy_live_slots &storage &next_storage len0\s+tree::transfer &table &next_table len0\s+vec::free table\s+free storage/);
    assert.match(code, /slots::clear_slots key_slots storage i end/);
    assert.match(code, /slots::shift_right key_slots storage idx len0/);
    assert.match(code, /slots::shift_left_after_remove key_slots storage idx len0/);
    return code;
}

module.exports = { source, implementation, verifyReports, verifyStorage };
