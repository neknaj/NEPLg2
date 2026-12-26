#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const { source, implementation, verifyReports } = require("./source_policy/btree_contract");

for (const collection of ["btreemap", "btreeset"]) {
    verifyReports(collection, "search", [
        "key_eq", "lower_bound", "is_at", "lower_bound_storage", "is_at_storage",
    ]);
    const name = collection + "/search";
    for (const text of ["low <= result <= high", "Option::None", "idx >= len0", "O(log n)", "所有権"]) {
        assert.ok(source(name).includes(text), "missing search contract " + text);
    }
    const code = implementation(name);
    assert.match(code, /pub #import "\.\.\/btree\/search" as \*/);
    assert.match(code, /lower_bound \(key_slots storage\) key low high/);
    assert.match(code, /is_at \(key_slots storage\) len0 idx key/);
    assert.doesNotMatch(code, /\b(?:while|ord::lt|ord::le)\b/, "array search belongs in the shared module");
}

const shared = implementation("btree/search");
assert.match(shared, /pub fn equivalent <\.T: Ord&Copy> %fn \.T fn \.T bool/);
assert.match(shared, /ord::le a b then ord::le b a/);
assert.match(shared, /add left \(div_s \(sub right left\) 2\)/);
assert.match(shared, /Option::None:\s+set left mid\s+set right mid/);
assert.doesNotMatch(shared, /\b(?:btreemap|btreeset)_/);
console.log("stdlib btree search doc report contract passed");
