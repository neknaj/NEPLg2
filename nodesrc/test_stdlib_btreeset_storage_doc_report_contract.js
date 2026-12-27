#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const { verifyStorage } = require("./source_policy/btree_contract");

const code = verifyStorage("btreeset", [
    "capacity",
    "key_at", "store_key", "key_slot", "store_key_slot", "free_storage", "alloc_storage",
    "copy_live_slots", "clear_slots", "shift_right", "shift_left_after_remove", "grow",
], 1);

assert.doesNotMatch(code, /Vec Option \.V|value_slots|\.V: Copy/);
assert.match(code, /Result::Err d: Result::Err BTreeSetInsertError set0 d/);
console.log("stdlib btreeset storage doc report contract passed");
