#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const { verifyStorage } = require("./source_policy/btree_contract");

const code = verifyStorage("btreemap", [
    "capacity",
    "key_at", "value_at", "store_key", "store_value",
    "key_slot", "value_slot", "store_key_slot", "store_value_slot",
    "free_storage", "alloc_storage", "copy_live_slots", "clear_slots",
    "shift_right", "shift_left_after_remove", "grow",
], 2);

assert.match(code, /Result::Err _:\s+vec::free keys\s+diag_err diag_out_of_memory/);
assert.match(code, /Result::Err d: Result::Err BTreeMapInsertError hm d/);
assert.match(code, /slots::copy_live_slots \(value_slots src\) \(value_slots dst\) len0/);
assert.match(code, /slots::clear_slots \(value_slots storage\) i end/);
assert.match(code, /slots::shift_right \(value_slots storage\) idx len0/);
assert.match(code, /slots::shift_left_after_remove \(value_slots storage\) idx len0/);
console.log("stdlib btreemap storage doc report contract passed");
