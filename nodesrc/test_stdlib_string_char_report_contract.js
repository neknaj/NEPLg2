#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const { parseFile } = require("./parser");

const repoRoot = path.resolve(__dirname, "..");
const file = path.join(repoRoot, "tests", "stdlib", "string_char.n.md");
const parsed = parseFile(file);

const expectedCheckCounts = [8, 7, 2];

const reports = parsed.doctests.filter((test) => !test.tags.includes("compile_fail"));
const failures = parsed.doctests.filter((test) => test.tags.includes("compile_fail"));
assert.equal(reports.length, expectedCheckCounts.length, "string_char report count changed");
assert.equal(failures.length, 1, "string_char must check the ambiguous overload");
assert.deepEqual(failures[0].tags, ["compile_fail"]);
assert.deepEqual(failures[0].diag_codes, ["type.overload.ambiguous"]);
assert.match(failures[0].code, /\btry_append\s+'A'/);

function expectedStdout(count) {
    const statuses = Array.from({ length: count }, () => "ok").join(",");
    const rows = Array.from({ length: count }, (_value, index) => `[${index}] ok`);
    return [`Checked [${statuses}]`, ...rows, ""].join("\n");
}

reports.forEach((doctest, index) => {
    const name = `string_char doctest#${index + 1}`;

    assert.equal(doctest.ret, null, `${name} must not use ret: as an exit-code substitute`);
    assert.equal(doctest.exit_code, 0, `${name} must pin exit_code: 0`);
    assert.deepEqual(
        doctest.tags,
        ["stdio", "normalize_newlines"],
        `${name} must be a stdout-normalized stdio fixture`,
    );
    assert.equal(
        doctest.stdout,
        expectedStdout(expectedCheckCounts[index]),
        `${name} must pin the std/test report stdout`,
    );
    assert.match(
        doctest.code,
        /checks_print_report[\s\S]*checks_exit_code/,
        `${name} must print the report before returning its exit code`,
    );
});

console.log("stdlib string_char report contract passed");
