#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');

function read(rel) {
    return fs.readFileSync(path.join(repoRoot, rel), 'utf8');
}

const types = read('stdlib/alloc/encoding/json/types.nepl');
const builders = read('stdlib/alloc/encoding/json/builders.nepl');
const access = read('stdlib/alloc/encoding/json/access.nepl');
const serialize = read('stdlib/alloc/encoding/json/serialize.nepl');
const typedTests = read('tests/stdlib/json_typed_values.n.md');
const stdlibTests = read('stdlib/tests/json.n.md');

assert.match(types, /pub struct JsonArray:\s*\r?\n\s+text %str/, 'JsonArray must be a typed JSON fragment');
assert.match(types, /pub struct JsonObject:\s*\r?\n\s+text %str/, 'JsonObject must be a typed JSON fragment');
assert.match(types, /Array %JsonArray/, 'JsonValue::Array must hold JsonArray');
assert.match(types, /Object %JsonObject/, 'JsonValue::Object must hold JsonObject');
assert.doesNotMatch(types, /Array %Vec JsonValue/, 'JsonValue::Array must not depend on Vec<JsonValue>');
assert.doesNotMatch(types, /Object %Vec JsonMember/, 'JsonValue::Object must not depend on Vec<JsonMember>');

assert.doesNotMatch(builders, /#import "alloc\/collections\/vec"/, 'JSON builders must not import Vec');
assert.doesNotMatch(builders, /\bnew<Json(?:Value|Member)>/, 'JSON builders must not construct Vec<Json*>');
assert.doesNotMatch(builders, /\bpush<Json(?:Value|Member)>/, 'JSON builders must not push into Vec<Json*>');
for (const [name, type, item] of [['array', 'JsonArray', 'JsonValue'], ['object', 'JsonObject', 'JsonMember']]) {
    const owner = type + 'Builder';
    assert.match(builders, new RegExp('pub struct ' + owner + ':\\s+out %StringBuilder'));
    assert.doesNotMatch(builders, new RegExp('impl Copy for ' + owner + '\\b'));
    assert.ok(builders.includes('json_' + name + '_new %fn void Result ' + owner + ' StdErrorKind'));
    assert.ok(builders.includes('push %fn ' + owner + ' fn ' + item + ' Result ' + owner + ' StdErrorKind'));
    assert.ok(builders.includes('finish %fn ' + owner + ' Result ' + type + ' StdErrorKind'));
    assert.ok(builders.includes('free %fn ' + owner + ' unit'));
}
assert.doesNotMatch(builders, /\b(?:concat\d*|sb_append|sb_build)\b/, 'appends must preserve allocation failures');
assert.match(builders, /\bappend_value\b/, 'write each new value into the existing buffer');

for (const [type, variant] of [
    ['bool', 'Bool'], ['i32', 'Number'], ['str', 'String'],
    ['JsonArray', 'Array'], ['JsonObject', 'Object'],
]) {
    assert.ok(types.includes(variant + ' %' + type), variant + ' must store ' + type);
    assert.ok(builders.includes('pub fn json %fn ' + type + ' JsonValue '), 'json must accept ' + type);
    assert.ok(access.includes('pub fn extract %fn JsonValue Option ' + type + ' '), 'extract must return Option ' + type);
}
assert.doesNotMatch(builders, /\bpub fn json_(?:bool|number|string|array|object)\b/);
assert.doesNotMatch(access, /\bpub fn json_as_(?:bool|number|string|array|object)\b/);

assert.doesNotMatch(serialize, /#import "core\/mem/, 'JSON serialize must not import raw memory modules');
assert.doesNotMatch(serialize, /\bmem_ptr_addr\b/, 'JSON serialize must not expose raw addresses');
assert.doesNotMatch(serialize, /\bload<Json(?:Value|Member)>/, 'JSON serialize must not raw-load Json payloads');
assert.match(serialize, /serialize %fn JsonArray str/, 'read the finalized array');
assert.match(serialize, /serialize %fn JsonObject str/, 'read the finalized object');
assert.match(serialize, /serialize %fn JsonValue Result str StdErrorKind/, 'scalar serialization can fail');

for (const text of [typedTests, stdlibTests]) {
    assert.match(text, /json_array_new[\s\S]*finish/);
    assert.match(text, /json_object_new[\s\S]*finish/);
    assert.doesNotMatch(text, /json_(?:array|object)_push\b/);
}
assert.match(typedTests, /%Vec JsonValue/, 'verify adjacent JsonValue layouts independently of the builders');

console.log('json builder fragment contract passed');
