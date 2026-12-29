#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { implementation } = require('./source_policy/btree_contract');

const repoRoot = path.resolve(__dirname, '..');
const mapCode = implementation('btreemap/api/observer');
const setCode = implementation('btreeset/api/observer');

assert.match(mapCode, /fn len <\.K,\.V> %fn &BTreeMap \.K \.V i32 /);
assert.match(mapCode, /fn contains <\.K: Ord&Copy,\.V: Copy> %fn &BTreeMap \.K \.V fn \.K bool /);
assert.match(mapCode, /fn get <\.K: Ord&Copy,\.V: Copy> %fn &BTreeMap \.K \.V fn \.K Option \.V /);
assert.match(setCode, /fn len <\.T> %fn &BTreeSet \.T i32 /);
assert.match(setCode, /fn contains <\.T: Ord&Copy> %fn &BTreeSet \.T fn \.T bool /);
for (const code of [mapCode, setCode]) {
    assert.doesNotMatch(code, /fn\s+(?:len_ref|contains_ref|get_ref)\b/, 'borrowed observers do not need a second name');
    assert.doesNotMatch(code, /fn (?:len|contains|get) <[^>]*> %fn BTree/, 'observers must borrow the owner');
    assert.doesNotMatch(code, /\b(?:lower_bound|is_at|key_slots|value_slots)<[^>]+>/);
}
for (const name of ['btreemap', 'btreeset']) {
    const root = implementation(name);
    const api = implementation(name + '/api');
    assert.doesNotMatch(root, /\bfn\s+/);
    assert.doesNotMatch(api, /\bfn\s+/);
    assert.match(api, /pub #import "\.\/api\/observer" as @merge/);
    for (const part of ['types', 'api']) {
        assert.ok(root.includes('pub #import "./' + name + '/' + part + '" as @merge'));
    }
}

for (const testPath of [
    'stdlib/tests/btreemap.n.md',
    'stdlib/tests/btreeset.n.md',
    'tests/stdlib/pipe_collections.n.md',
]) {
    const src = fs.readFileSync(path.join(repoRoot, testPath), 'utf8');
    assert.doesNotMatch(src, /\b(?:len_ref|contains_ref|get_ref)<i32(?:,i32)?>/, `${testPath} must not use removed BTree *_ref observers`);
    assert.doesNotMatch(src, /\b(?:len|contains|get)<i32(?:,i32)?>\s+(?:m|m[0-9]|s|s[0-9])\b/, `${testPath} must not call BTree observers by value`);
}

for (const testPath of [
    'stdlib/tests/btreemap.n.md',
    'stdlib/tests/btreeset.n.md',
]) {
    const src = fs.readFileSync(path.join(repoRoot, testPath), 'utf8');
    assert.doesNotMatch(src, /\b(?:new|insert|remove)<i32(?:,i32)?>/, `${testPath} must rely on BTree expected type or receiver evidence instead of explicit producer or mutator postfixes`);
}

const pipeCollections = fs.readFileSync(path.join(repoRoot, 'tests/stdlib/pipe_collections.n.md'), 'utf8');
const pipeMapSection = pipeCollections.match(/## pipe_btreemap_usage[\s\S]*?(?=\n## |$)/);
assert.ok(pipeMapSection, 'pipe_collections must keep a BTreeMap pipe fixture');
assert.doesNotMatch(pipeMapSection[0], /\b(?:new|insert|remove)<i32,i32>/, 'pipe BTreeMap fixture must rely on expected type or receiver evidence instead of explicit producer or mutator postfixes');
const pipeSetSection = pipeCollections.match(/## pipe_btreeset_usage[\s\S]*?(?=\n## |$)/);
assert.ok(pipeSetSection, 'pipe_collections must keep a BTreeSet pipe fixture');
assert.doesNotMatch(pipeSetSection[0], /\b(?:new|insert|remove)<i32>/, 'pipe BTreeSet fixture must rely on expected type or receiver evidence instead of explicit producer or mutator postfixes');

const costFixture = fs.readFileSync(path.join(repoRoot, 'tests/stdlib/btree_array_cost.n.md'), 'utf8');
for (const kind of ['map', 'set']) {
    const name = 'sorted_array_' + kind;
    const type = kind === 'map' ? 'SortedArrayMap' : 'SortedArraySet';
    const importPath = 'alloc/collections/' + name;
    assert.ok(costFixture.includes('#import "' + importPath + '" as ' + name));
    assert.ok(costFixture.includes('%' + type + ' i32'));
    const code = implementation(name);
    assert.ok(code.includes('pub struct ' + type + '<'));
    assert.match(code, /pub fn contains <[^>]+> %fn &SortedArray(?:Map|Set)/);
    assert.match(code, /pub fn len <[^>]+> %fn &SortedArray(?:Map|Set)/);
    assert.doesNotMatch(code, /fn\s+(?:len_ref|contains_ref|get_ref)\b/);
    assert.ok(costFixture.includes(name + '::new'));
    assert.ok(costFixture.includes(name + '::insert'));
    assert.ok(costFixture.includes(name + '::free'));
}
assert.match(costFixture, /\bsorted_array_map::get\s+&m\b/);
assert.match(costFixture, /\bsorted_array_set::contains\s+&s\b/);
assert.doesNotMatch(costFixture, /\bsorted_array_(?:map|set)::(?:len|get|contains)\s+(?:m|s)\b/);
assert.doesNotMatch(costFixture, /\bsorted_array_(?:map|set)_(?:new|insert|len|get|contains|free)\b/);

console.log('btree borrowed observer regression passed');
