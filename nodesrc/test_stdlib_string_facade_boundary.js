#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { stripNeplComments } = require('./source_policy/stdlib_builder_owner');

const repoRoot = path.resolve(__dirname, '..');
const rootRelPath = 'stdlib/alloc/string.nepl';
const rootSrc = fs.readFileSync(path.join(repoRoot, rootRelPath), 'utf8');
const rootCode = stripNeplComments(rootSrc);
const stdlibMapSrc = fs.readFileSync(path.join(repoRoot, 'stdlib/neplg2/core/module/stdlib_map.nepl'), 'utf8');
const rawBoundaryEvidencePattern = /\b(?:mem_ptr_wrap|mem_ptr_addr|mem_ptr_add|alloc_ptr|realloc_ptr|dealloc_ptr|alloc_region|alloc_region_bytes|dealloc_region|(?:load|store)(?:_u8)?|mem_copy|RegionToken)\b/;

const selfhostStringQualifiedFiles = [
    'stdlib/neplg2/core/infra/text.nepl',
    'stdlib/neplg2/core/resolve/name_resolver.nepl',
    'stdlib/neplg2/core/syntax/lexer.nepl',
    'stdlib/neplg2/core/module/import_spec.nepl',
    'stdlib/neplg2/core/module/stdlib_map.nepl',
    'stdlib/neplg2/core/module/loader.nepl',
    'stdlib/neplg2/core/module/graph.nepl',
];

assert.match(rootCode, /pub\s+#import\s+"core\/str"\s+as\s+\*/);
assert.match(rootCode, /pub\s+#import\s+"core\/str\/number"\s+as\s+\*/);
const safeRootReexports = [
    'builder',
    'slice',
    'split',
    'integer',
    'float',
    'concat',
    'builder_ext',
];

const hiddenRawModules = [
    'utf8',
    'storage',
];

for (const moduleName of safeRootReexports) {
    assert.match(
        rootSrc,
        new RegExp(`pub #import "\\./string/${moduleName}" as \\*`),
        `alloc/string facade must re-export ${moduleName}`,
    );
}

for (const moduleName of hiddenRawModules) {
    assert.doesNotMatch(
        rootSrc,
        new RegExp(`pub #import "\\./string/${moduleName}" as \\*`),
        `alloc/string facade must not re-export raw ${moduleName} helpers`,
    );
    assert.ok(
        fs.existsSync(path.join(repoRoot, `stdlib/alloc/string/${moduleName}.nepl`)),
        `alloc/string/${moduleName}.nepl must remain available for explicit raw-boundary imports`,
    );
}

assert.doesNotMatch(rootCode, /\bfn\s+/, 'alloc/string facade must not own function bodies');
assert.doesNotMatch(rootCode, /\b(?:struct|enum)\s+/, 'alloc/string facade must not own data definitions');

const mapCode = stripNeplComments(stdlibMapSrc);
assert.match(
    mapCode,
    /#import\s+"alloc\/string\/builder"\s+as\s+\*/,
    'self-host stdlib_map must import the checked builder directly',
);
assert.match(mapCode, /\btry_append_slice\b/, 'path segments must be appended from the source range');
assert.match(mapCode, /\btry_build\b/, 'assembling a path must propagate builder errors');
assert.doesNotMatch(
    mapCode,
    /#import\s+"alloc\/string(?:\/concat)?"|\b(?:string::)?concat(?:_result)?\b/,
    'self-host stdlib_map must not concatenate temporary strings through a facade or a direct import',
);

for (const relPath of [
    'stdlib/alloc/string/storage.nepl',
    'stdlib/alloc/string/utf8.nepl',
    'stdlib/alloc/string/concat.nepl',
    'stdlib/alloc/string/integer/format.nepl',
    'stdlib/alloc/string/float/format.nepl',
]) {
    const code = stripNeplComments(fs.readFileSync(path.join(repoRoot, relPath), 'utf8'));
    assert.match(
        code,
        rawBoundaryEvidencePattern,
        `${relPath} must carry source-level raw memory boundary evidence`,
    );
}

for (const relPath of [
    'stdlib/alloc/string/builder/append.nepl',
    'stdlib/alloc/string/builder/build.nepl',
    'stdlib/alloc/string/builder/reserve.nepl',
    'stdlib/alloc/string/builder/types.nepl',
    'stdlib/alloc/string/builder_ext.nepl',
]) {
    const code = stripNeplComments(fs.readFileSync(path.join(repoRoot, relPath), 'utf8'));
    assert.doesNotMatch(
        code,
        rawBoundaryEvidencePattern,
        `${relPath} is a StringBuilder wrapper and must not regain direct raw memory evidence`,
    );
}

for (const relPath of [
    'stdlib/alloc/string.nepl',
    'stdlib/alloc/string/builder.nepl',
    'stdlib/core/str/number.nepl',
    'stdlib/alloc/string/integer.nepl',
    'stdlib/alloc/string/float.nepl',
]) {
    const code = stripNeplComments(fs.readFileSync(path.join(repoRoot, relPath), 'utf8'));
    assert.doesNotMatch(
        code,
        rawBoundaryEvidencePattern,
        `${relPath} facade-only module must not carry direct raw memory evidence`,
    );
}

for (const relPath of selfhostStringQualifiedFiles) {
    const source = fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
    const code = stripNeplComments(source);
    assert.doesNotMatch(
        code,
        /#import\s+"alloc\/string"\s+as\s+string\b/,
        `${relPath} must import concrete alloc/string submodules instead of the root facade as string`,
    );
    if (/\bstring::/.test(code)) {
        assert.match(code, /#import\s+"core\/str"\s+as\s+string\b/, `${relPath} must resolve string through core/str`);
    }
}

console.log('alloc/string facade boundary regression passed');
