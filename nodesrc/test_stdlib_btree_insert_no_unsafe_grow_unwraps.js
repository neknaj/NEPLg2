#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const { implementation } = require("./source_policy/btree_contract");

function verifyFacade(name, folder, parts) {
    const code = implementation(name);
    assert.doesNotMatch(code, /\bfn\s+/, name + " must only re-export its modules");
    for (const part of parts) {
        const directive = 'pub #import "./' + folder + '/' + part + '" as @merge';
        assert.ok(code.includes(directive), "missing " + directive);
    }
}

const shared = ["btree/search", "btree/slots", "btree/index", "btree/probe", "btree/insert", "btree/remove"].map(implementation);
for (const map of [true, false]) {
    const type = map ? "BTreeMap" : "BTreeSet";
    const collection = type.toLowerCase();
    const owner = map ? "hm" : "set0";
    const args = map ? ".K .V" : ".T";
    const copy = map ? "<.K: Copy,.V: Copy>" : "<.T: Copy>";
    const ordered = map ? "<.K: Ord&Copy,.V: Copy>" : "<.T: Ord&Copy>";
    const key = map ? ".K" : ".T";
    const value = map ? " impure fn .V" : "";
    const at = part => implementation(collection + "/" + part);
    const types = at("types");
    const insert = at("api/insert");
    const storage = at("storage");
    const result = "Result " + type + " " + args + " " + type + "InsertError " + args;
    const params = "%impure fn " + type + " " + args;

    verifyFacade(collection, collection, ["types", "api"]);
    verifyFacade(collection + "/api", "api", ["create", "observer", "insert", "remove", "cleanup"]);

    assert.ok(types.includes("pub struct " + type + "Storage<" + args.replace(" ", ",") + ">:"));
    assert.ok(types.includes("keys %Vec Option " + key));
    if (map) assert.ok(types.includes("values %Vec Option .V"));
    assert.ok(types.includes("owner %" + type + " " + args + "\n    diag %Diag"));
    assert.ok(insert.includes("pub fn insert " + ordered + " " + params + " impure fn " + key + value + " " + result));
    assert.ok(insert.includes("fn insert_vacant " + copy + " " + params));
    assert.doesNotMatch(insert, /pub fn insert_vacant/, "only the checked entry may insert");
    assert.match(insert, /InsertionPoint::Unordered:\s+let error diag_error StdErrorKind::InvalidOperation/);
    assert.match(insert, /InsertionPoint::Existing [^\n]+:\s+(?:store_value [^\n]+\s+)?Result::Ok (?:hm|set0)/);
    assert.ok(insert.includes("match grow " + owner + ":"));
    assert.match(insert, /Result::Err e: Result::Err e/);
    assert.ok(storage.includes("pub fn grow " + copy + " " + params + " " + result));
    assert.ok(storage.includes("Result::Err _: Result::Err " + type + "InsertError " + owner + " diag_capacity_exceeded"));
    assert.ok(storage.includes("Result::Err d: Result::Err " + type + "InsertError " + owner + " d"));
    assert.ok(storage.includes("pub fn free " + copy + " %impure fn " + type + "Storage " + args + " unit"));
    assert.ok(at("api/cleanup").includes("pub fn free " + copy + " " + params + " unit"));

    const array = implementation(map ? "sorted_array_map" : "sorted_array_set");
    assert.match(array, /rows::shift_right &storage idx len0/);
    assert.match(array, /rows::shift_left_after_remove &storage idx len0/);
    assert.match(array, /Result::Err d: Result::Err SortedArray(?:Map|Set)InsertError (?:hm|set0) d/);
    assert.match(types, /index %Vec i32/);
    assert.match(at("api/create"), /match tree::allocate cap:\s+Result::Err d:\s+free storage\s+err d/);
    assert.match(at("api/cleanup"), /vec::free field::get (?:hm|set0) "index"\s+free storage/);
    assert.match(insert, /insertion::attach &table idx len0/);
    assert.match(at("api/remove"), /removal::detach &table idx last/);
    for (const code of [insert, at("api/observer"), at("api/remove")]) {
        assert.match(code, /\bprobe::locate\b/);
        assert.doesNotMatch(code, /\b(?:lower_bound|shift_right|shift_left_after_remove)\b/);
    }
    const code = [...shared, array, types, insert, storage, ...["search", "api/create", "api/observer",
        "api/remove", "api/cleanup"].map(at)].join("\n");
    assert.doesNotMatch(code, /\b(?:unwrap|unwrap_ok|unwrap_err|uwok|uwerr|unreachable)\b/);
    assert.doesNotMatch(code, /\b(?:MemPtr|alloc_raw|dealloc_raw|alloc_ptr|realloc_ptr|(?:load|store)(?:_i32)?|mem_ptr_addr|keys_ptr|values_ptr)\b/);
    assert.doesNotMatch(code, /\bfn\s+sorted_array_(?:map|set)_/);
    assert.doesNotMatch(code, /\bhdr\s+%i32\b/);
    assert.doesNotMatch(code, /\b(?:btreemap|btreeset)_(?:lower_bound|is_at|key_eq|grow|insert_ready)\b/);
}

console.log("btree insert grow unsafe unwrap regression passed");
