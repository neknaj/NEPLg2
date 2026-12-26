#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const { parseFile } = require("./parser");

const repoRoot = path.resolve(__dirname, "..");
const file = path.join(repoRoot, "tests", "stdlib", "features_tui.n.md");
const parsed = parseFile(file);

assert.equal(parsed.doctests.length, 5, "features_tui doctest count changed");

const boxHelpers = parsed.doctests[3];
const samples = [
    ["top 0", ""],
    ["top 1", "┌"],
    ["top 2", "┌┐"],
    ["top 3", "┌─┐"],
    ["bottom 0", ""],
    ["bottom 1", "└"],
    ["bottom 2", "└┘"],
    ["bottom 3", "└─┘"],
    ["box 0", ""],
    ["box 1", "│"],
    ["box 2", "││"],
    ["box 3", "│a│"],
    ["box 4", "│ab│"],
    ["styled 2", "││"],
    ["styled 3", "│\u001b[31m\u001b[44ma\u001b[0m│"],
];
const expectedStdout = [
    'test_report name="features_tui_box_helpers_clamp_narrow_widths" count=15 failed=0',
    ...samples.map(([label, text], index) => {
        const quoted = JSON.stringify(text);
        return `assertion index=${index} status=ok kind=str_eq label="${label}" expected=${quoted} actual=${quoted} message=""`;
    }),
    "",
].join("\n");

assert.equal(
    boxHelpers.ret,
    null,
    "features_tui box helper doctest must not use ret: as an exit-code substitute",
);
assert.equal(boxHelpers.exit_code, 0, "features_tui box helper doctest must fix exit_code");
assert.deepEqual(
    boxHelpers.tags,
    ["stdio", "normalize_newlines"],
    "features_tui box helper doctest must be a stdout-normalized stdio fixture",
);
assert.equal(
    boxHelpers.stdout,
    expectedStdout,
    "features_tui box helper doctest must fix the std/test report stdout",
);
assert.match(
    boxHelpers.code,
    /test_report_print_stdout\s+checks[\s\S]*test_report_exit_code\s+shown/,
    "features_tui box helper doctest must print the report before returning its exit code",
);
assert.doesNotMatch(
    boxHelpers.code,
    /\bchecks_(?:new|push|print_report|exit_code)\b/,
    "features_tui box helper doctest must not use the legacy checks_* report API",
);

console.log("features_tui report contract passed");
