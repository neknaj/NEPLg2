#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const { parseFile } = require("./parser");

const repoRoot = path.resolve(__dirname, "..");
const file = path.join(repoRoot, "tests", "stdlib", "selfhost_req.n.md");
const parsed = parseFile(file);

const expected = [
    ["selfhost_req_file_io", ["bool", "missing file returns err", "true"]],
    ["selfhost_req_byte_manipulation", ["eq_i32", "first byte as i32", "222"]],
    ["selfhost_req_string_utils", ["str_eq", "function name", "main"]],
    ["selfhost_req_string_map", ["eq_i32", "hash map string key value", "10"]],
    ["selfhost_req_string_builder", ["str_eq", "builder text", "Error: 404 Not Found"]],
    ["selfhost_req_trait_extensions", ["str_eq", "first key", "Start"], ["str_eq", "second key", "Other"]],
];

assert.equal(parsed.doctests.length, expected.length, "selfhost_req doctest count changed");

function expectedStdout([name, ...checks]) {
    const lines = [`test_report name="${name}" count=${checks.length} failed=0`];
    checks.forEach(([kind, label, value], index) => {
        lines.push(`assertion index=${index} status=ok kind=${kind} label="${label}" expected="${value}" actual="${value}" message=""`);
    });
    return lines.join("\n") + "\n";
}

parsed.doctests.forEach((doctest, index) => {
    const name = `${expected[index][0]} doctest#${index + 1}`;

    assert.equal(doctest.ret, null, `${name} must not use ret: as an exit-code substitute`);
    assert.equal(doctest.exit_code, 0, `${name} must pin exit_code: 0`);
    assert.deepEqual(
        doctest.tags,
        ["stdio", "normalize_newlines"],
        `${name} must be a stdout-normalized stdio fixture`,
    );
    assert.equal(doctest.stdout, expectedStdout(expected[index]), `${name} must pin TestReport stdout`);
    assert.match(
        doctest.code,
        /#import\s+"std\/test"\s+as\s+\*[\s\S]*test_report_print_stdout[\s\S]*test_report_exit_code/,
        `${name} must print a TestReport before returning its exit code`,
    );
});

const doctestCode = parsed.doctests.map((doctest) => doctest.code).join("\n");
assert.doesNotMatch(
    doctestCode,
    /\b(?:new|push)<u8>/,
    "selfhost_req byte buffer fixture must rely on NEPLg2.1 Vec expected type or receiver evidence instead of explicit producer or mutator postfixes",
);

console.log("selfhost_req report contract passed");
