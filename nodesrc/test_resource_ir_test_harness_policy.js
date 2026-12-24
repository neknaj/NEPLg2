#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');
const testPath = path.join(repoRoot, 'nepl-core', 'tests', 'resource_ir.rs');
const code = fs.readFileSync(testPath, 'utf8').replace(/\r\n/g, '\n');

// 型番号は HIR を構築した TypeCtx に属する。個別のテスト名や変数名には依存しない。
assert.doesNotMatch(
    code,
    /\b(?:lower_hir_module_skeleton|compare_hir_resource_lowering)\s*\(|\b(?:lower_hir_module|compare_hir_resource_lowering_typed)\s*\([^;]*?&\s*TypeCtx::(?:new|default)\s*\(/,
    'Resource IR tests must keep the type context used to construct the HIR',
);
assert.doesNotMatch(
    code,
    /\bfunc_ty\s*:\s*TypeId\s*\(\s*\d+\s*\)/,
    'Build function types in the fixture TypeCtx instead of assuming an allocation order',
);

console.log('resource_ir test harness policy passed');
