#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { legacyTypeSyntaxView, stripNeplComments, fnTypePattern } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const relPaths = [
    'stdlib/alloc/collections/vec.nepl',
    'stdlib/alloc/collections/vec/types.nepl',
    'stdlib/alloc/collections/vec/invariant.nepl',
    'stdlib/alloc/collections/vec/storage.nepl',
    'stdlib/alloc/collections/vec/storage/view.nepl',
    'stdlib/alloc/collections/vec/storage/api.nepl',
    'stdlib/alloc/collections/vec/storage/alloc.nepl',
    'stdlib/alloc/collections/vec/storage/cleanup.nepl',
    'stdlib/alloc/collections/vec/storage/fill.nepl',
    'stdlib/alloc/collections/vec/access.nepl',
    'stdlib/alloc/collections/vec/access/header.nepl',
    'stdlib/alloc/collections/vec/access/data.nepl',
    'stdlib/alloc/collections/vec/access/borrow.nepl',
    'stdlib/alloc/collections/vec/transform.nepl',
    'stdlib/alloc/collections/vec/transform/map.nepl',
    'stdlib/alloc/collections/vec/transform/filter.nepl',
    'stdlib/alloc/collections/vec/transform/filter/select.nepl',
    'stdlib/alloc/collections/vec/transform/filter/partition.nepl',
    'stdlib/alloc/collections/vec/transform/filter/partition/build.nepl',
    'stdlib/alloc/collections/vec/transform/filter/partition/view.nepl',
    'stdlib/alloc/collections/vec/transform/prefix.nepl',
    'stdlib/alloc/collections/vec/query.nepl',
    'stdlib/alloc/collections/vec/query/get.nepl',
    'stdlib/alloc/collections/vec/query/aggregate.nepl',
    'stdlib/alloc/collections/vec/query/predicate.nepl',
    'stdlib/alloc/collections/vec/mutation.nepl',
    'stdlib/alloc/collections/vec/mutation/push.nepl',
    'stdlib/alloc/collections/vec/mutation/replace.nepl',
    'stdlib/alloc/collections/vec/mutation/pop.nepl',
    'stdlib/alloc/collections/vec/mutation/cleanup.nepl',
    'stdlib/alloc/collections/vec/sort.nepl',
    'stdlib/alloc/collections/vec/sort/common.nepl',
    'stdlib/alloc/collections/vec/sort/simple.nepl',
    'stdlib/alloc/collections/vec/sort/simple/insertion.nepl',
    'stdlib/alloc/collections/vec/sort/simple/selection.nepl',
    'stdlib/alloc/collections/vec/sort/simple/exchange.nepl',
    'stdlib/alloc/collections/vec/sort/simple/gap.nepl',
    'stdlib/alloc/collections/vec/sort/quick.nepl',
    'stdlib/alloc/collections/vec/sort/heap.nepl',
    'stdlib/alloc/collections/vec/sort/merge.nepl',
    'stdlib/alloc/collections/vec/sort/merge/api.nepl',
];

const codeByPath = new Map();

function readImplementation(relPath) {
    const src = fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
    return /\/vec\/(?:(?:sort|query|access|storage|mutation|transform)\/|invariant\.nepl$)/.test(relPath) ? stripNeplComments(src) : legacyTypeSyntaxView(src);
}

function walkNeplFiles(dir, out = []) {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const fullPath = path.join(dir, entry.name);
        if (entry.isDirectory()) {
            walkNeplFiles(fullPath, out);
        } else if (entry.isFile() && entry.name.endsWith('.nepl')) {
            out.push(path.relative(repoRoot, fullPath).replace(/\\/g, '/'));
        }
    }
    return out;
}

for (const relPath of relPaths) {
    codeByPath.set(relPath, readImplementation(relPath));
}

const forbidden = [
    /\bunwrap\b/,
    /\bunwrap_ok\b/,
    /\bunwrap_err\b/,
    /\buwok\b/,
    /\buwerr\b/,
];

for (const [relPath, code] of codeByPath) {
    for (const pattern of forbidden) {
        assert.doesNotMatch(code, pattern, `${relPath} must not use unsafe unwrap or checked deallocation helpers in implementation code`);
    }
    assert.deepEqual(
        unexpectedUnreachableLines(code),
        [],
        `${relPath} may only use unreachable for typed dealloc_ptr owner-cleanup invariants`,
    );
}

const vecRootCode = codeByPath.get('stdlib/alloc/collections/vec.nepl');
const vecTypesCode = codeByPath.get('stdlib/alloc/collections/vec/types.nepl');
const vecInvariantCode = codeByPath.get('stdlib/alloc/collections/vec/invariant.nepl');
const vecStorageRootCode = codeByPath.get('stdlib/alloc/collections/vec/storage.nepl');
const vecStorageViewCode = codeByPath.get('stdlib/alloc/collections/vec/storage/view.nepl');
const vecStorageApiCode = codeByPath.get('stdlib/alloc/collections/vec/storage/api.nepl');
const vecStorageAllocCode = codeByPath.get('stdlib/alloc/collections/vec/storage/alloc.nepl');
const vecStorageCleanupCode = codeByPath.get('stdlib/alloc/collections/vec/storage/cleanup.nepl');
const vecStorageCleanupSource = fs.readFileSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/storage/cleanup.nepl'), 'utf8');
const vecStorageFillCode = codeByPath.get('stdlib/alloc/collections/vec/storage/fill.nepl');
const vecStorageCode = [vecStorageRootCode, vecStorageViewCode, vecStorageApiCode, vecStorageFillCode, vecStorageAllocCode, vecStorageCleanupCode].join('\n');
const vecAccessRootCode = codeByPath.get('stdlib/alloc/collections/vec/access.nepl');
const vecAccessHeaderCode = codeByPath.get('stdlib/alloc/collections/vec/access/header.nepl');
const vecAccessDataCode = codeByPath.get('stdlib/alloc/collections/vec/access/data.nepl');
const vecAccessBorrowCode = codeByPath.get('stdlib/alloc/collections/vec/access/borrow.nepl');
const vecAccessCode = [vecAccessRootCode, vecAccessHeaderCode, vecAccessDataCode, vecAccessBorrowCode].join('\n');
const vecTransformRootCode = codeByPath.get('stdlib/alloc/collections/vec/transform.nepl');
const vecTransformMapCode = codeByPath.get('stdlib/alloc/collections/vec/transform/map.nepl');
const vecTransformFilterRootCode = codeByPath.get('stdlib/alloc/collections/vec/transform/filter.nepl');
const vecTransformFilterSelectCode = codeByPath.get('stdlib/alloc/collections/vec/transform/filter/select.nepl');
const vecTransformFilterPartitionRootCode = codeByPath.get('stdlib/alloc/collections/vec/transform/filter/partition.nepl');
const vecTransformFilterPartitionBuildCode = codeByPath.get('stdlib/alloc/collections/vec/transform/filter/partition/build.nepl');
const vecTransformFilterPartitionViewCode = codeByPath.get('stdlib/alloc/collections/vec/transform/filter/partition/view.nepl');
const vecTransformFilterPartitionCode = [vecTransformFilterPartitionRootCode, vecTransformFilterPartitionBuildCode, vecTransformFilterPartitionViewCode].join('\n');
const vecTransformFilterCode = [vecTransformFilterRootCode, vecTransformFilterSelectCode, vecTransformFilterPartitionCode].join('\n');
const vecTransformPrefixCode = codeByPath.get('stdlib/alloc/collections/vec/transform/prefix.nepl');
const vecTransformCode = [vecTransformRootCode, vecTransformMapCode, vecTransformFilterCode, vecTransformPrefixCode].join('\n');
const vecQueryRootCode = codeByPath.get('stdlib/alloc/collections/vec/query.nepl');
const vecQueryGetCode = codeByPath.get('stdlib/alloc/collections/vec/query/get.nepl');
const vecQueryAggregateCode = codeByPath.get('stdlib/alloc/collections/vec/query/aggregate.nepl');
const vecQueryPredicateCode = codeByPath.get('stdlib/alloc/collections/vec/query/predicate.nepl');
const vecQueryCode = [vecQueryRootCode, vecQueryGetCode, vecQueryAggregateCode, vecQueryPredicateCode].join('\n');
const vecMutationRootCode = codeByPath.get('stdlib/alloc/collections/vec/mutation.nepl');
const vecMutationPushCode = codeByPath.get('stdlib/alloc/collections/vec/mutation/push.nepl');
const vecMutationReplaceCode = codeByPath.get('stdlib/alloc/collections/vec/mutation/replace.nepl');
const vecMutationPopCode = codeByPath.get('stdlib/alloc/collections/vec/mutation/pop.nepl');
const vecMutationCleanupCode = codeByPath.get('stdlib/alloc/collections/vec/mutation/cleanup.nepl');
const vecMutationCode = [vecMutationRootCode, vecMutationPushCode, vecMutationReplaceCode, vecMutationPopCode, vecMutationCleanupCode].join('\n');
const vecCode = [vecTypesCode, vecInvariantCode, vecStorageCode, vecAccessCode, vecTransformCode, vecQueryCode, vecMutationCode, vecRootCode].join('\n');
const sortMergeRootCode = codeByPath.get('stdlib/alloc/collections/vec/sort/merge.nepl');
const sortMergeApiCode = codeByPath.get('stdlib/alloc/collections/vec/sort/merge/api.nepl');
const sortFamilyCode = relPaths
    .filter((relPath) => relPath.startsWith('stdlib/alloc/collections/vec/sort/'))
    .map((relPath) => codeByPath.get(relPath))
    .join('\n');

function between(code, start, end) {
    const startIdx = code.indexOf(start);
    assert.notEqual(startIdx, -1, `missing section start: ${start}`);
    const endIdx = code.indexOf(end, startIdx + start.length);
    assert.notEqual(endIdx, -1, `missing section end: ${end}`);
    return code.slice(startIdx, endIdx);
}

function publicFunctionSection(code, name, signature = '') {
    const startPattern = new RegExp(`\\bpub\\s+fn\\s+${name}\\b${signature}`);
    const match = startPattern.exec(code);
    assert.notEqual(match, null, `missing public function: ${name}`);
    const startIdx = match.index;
    const rest = code.slice(startIdx + match[0].length);
    const nextMatch = /\n\s*pub\s+fn\s+\w+\b/.exec(rest);
    if (nextMatch === null) {
        return code.slice(startIdx);
    }
    return code.slice(startIdx, startIdx + match[0].length + nextMatch.index);
}

function docTestBlocks(source, marker) {
    const lines = source.split(/\r?\n/);
    const blocks = [];

    for (let i = 0; i < lines.length; i += 1) {
        if (!new RegExp(`//:\\s*neplg2:test\\[${marker}\\]`).test(lines[i])) {
            continue;
        }

        const blockLines = [];
        let sawOpeningFence = false;
        for (let j = i; j < lines.length; j += 1) {
            const line = lines[j];
            blockLines.push(line);

            if (/\/\/:\s*```neplg2/.test(line)) {
                sawOpeningFence = true;
                continue;
            }
            if (sawOpeningFence && /\/\/:\s*```/.test(line)) {
                break;
            }
        }
        blocks.push(blockLines.join('\n'));
    }

    return blocks;
}

function assertVecConstructorRejectsPlainPayload(callee) {
    const callPattern = new RegExp(`%Vec\\s+PlainPayload\\s+unwrap_ok\\s+${callee}\\b`);
    assert.ok(
        vecStorageApiCompileFailBlocks.some((block) =>
            /diag_codes:\s*type\.trait_bound\.unsatisfied/.test(block)
            && /struct\s+PlainPayload:/.test(block)
            && callPattern.test(block),
        ),
        `Vec ${callee} docs must reject PlainPayload with a trait-bound compile_fail block`,
    );
}

const vecStorageViewSource = fs.readFileSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/storage/view.nepl'), 'utf8');
const vecStorageApiSource = fs.readFileSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/storage/api.nepl'), 'utf8');
const vecStorageApiCompileFailBlocks = docTestBlocks(vecStorageApiSource, 'compile_fail');
const popSource = fs.readFileSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/mutation/pop.nepl'), 'utf8');
const vecAccessDataSource = fs.readFileSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/access/data.nepl'), 'utf8');
const vecStdlibTestSource = fs.readFileSync(path.join(repoRoot, 'stdlib/tests/vec.n.md'), 'utf8');
const vecTransformFilterPartitionViewSource = fs.readFileSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/transform/filter/partition/view.nepl'), 'utf8');
const mapSection = mutationSection(vecTransformMapCode, 'pub fn map <.T: Copy,.U: Copy>');
const countSection = publicFunctionSection(vecQueryAggregateCode, 'count');
const foldSection = publicFunctionSection(vecQueryAggregateCode, 'fold');
const reduceSection = publicFunctionSection(vecQueryAggregateCode, 'reduce');
const findSection = publicFunctionSection(vecQueryPredicateCode, 'find');
const anySection = publicFunctionSection(vecQueryPredicateCode, 'any');
const allSection = publicFunctionSection(vecQueryPredicateCode, 'all');
const borrowedPredicate = String.raw`\s+<\.T>\s+%fn &Vec \.T fn fn &\.T bool`;
const countRefSection = publicFunctionSection(vecQueryAggregateCode, 'count', borrowedPredicate);
const findIndexRefSection = publicFunctionSection(vecQueryPredicateCode, 'find_index', borrowedPredicate);
const anyRefSection = publicFunctionSection(vecQueryPredicateCode, 'any', borrowedPredicate);
const allRefSection = publicFunctionSection(vecQueryPredicateCode, 'all', borrowedPredicate);
const ownedBufferSection = between(vecTypesCode, 'pub struct OwnedBuffer<.T>:', 'pub struct Vec<.T>:');
const vecStructSection = between(vecTypesCode, 'pub struct Vec<.T>:', 'pub struct VecPushError<.T>:');
const dataMemPtrUsageExample = between(vecAccessDataSource, '//: ### [使用例/しようれい]', '//: neplg2:test[compile_fail]');
const vecBufferStorageInvariantSection = publicFunctionSection(vecInvariantCode, 'storage_invariant', String.raw`\s+<\.T>\s+%fn\s+&OwnedBuffer\b`);
const vecBufferCopyInvariantSection = publicFunctionSection(vecInvariantCode, 'copy_invariant', String.raw`\s+<\.T:\s*Copy>\s+%fn\s+&OwnedBuffer\b`);

assert.doesNotMatch(vecCode, /\bfield::get\s+\w+\s+"(?:len|cap)"/, 'Vec implementation must read Copy len/cap header fields through field::get_ref so owner-consuming helpers do not move them');
assert.match(vecInvariantCode, /enum\s+VecStorageInvariantInvalid:[\s\S]*NegativeLength[\s\S]*InitializedLengthMismatch[\s\S]*LengthExceedsCapacity[\s\S]*EmptyStorageMetadataMismatch[\s\S]*OwnedStorageCapacityMismatch[\s\S]*OwnedStorageExtentMismatch/, 'Vec payload-independent storage invariant failure reasons must be a typed enum instead of an opaque bool');
assert.match(vecInvariantCode, /enum\s+VecStorageInvariant:[\s\S]*Valid[\s\S]*Invalid\s+%VecStorageInvariantInvalid/, 'Vec payload-independent storage invariant result must be a typed proof enum with explicit invalid reason payload');
assert.match(vecBufferStorageInvariantSection, /fn\s+storage_invariant\s+<\.T>\s+%fn\s+&OwnedBuffer\s+\.T\s+VecStorageInvariant[\s\S]*let\s+len0\s+%i32[\s\S]*let\s+initialized_len0\s+%i32[\s\S]*let\s+cap0\s+%i32[\s\S]*VecStorage::Empty:[\s\S]*VecStorageInvariant::Valid[\s\S]*VecStorageInvariant::Invalid\s+VecStorageInvariantInvalid::EmptyStorageMetadataMismatch[\s\S]*VecStorage::Owned\s+region:[\s\S]*let\s+elem_size\s+%i32\s+size_of\s+%\.T[\s\S]*let\s+max_count\s+%i32\s+div_s\s+max_alloc_payload_bytes\s+elem_size[\s\S]*let\s+expected_bytes\s+%i32\s+mul\s+cap0\s+elem_size[\s\S]*eq\s+region_size\s+region\s+expected_bytes[\s\S]*VecStorageInvariant::Invalid\s+VecStorageInvariantInvalid::OwnedStorageExtentMismatch/, 'Vec storage invariant helper must return typed payload-independent proof/refutation evidence for len/initialized_len/cap/storage/extent correlation');
assert.doesNotMatch(vecBufferStorageInvariantSection, /<\.T:\s*Copy>/, 'Vec payload-independent storage invariant must not require Copy');
assert.match(vecInvariantCode, /fn\s+storage_invariant\s+<\.T>\s+%fn\s+&Vec\s+\.T\s+VecStorageInvariant[\s\S]*storage_invariant/, 'Vec storage invariant helper must expose a non-Copy Vec facade proof observer for lifecycle boundaries');
assert.match(vecInvariantCode, /enum\s+VecCopyInvariantInvalid:[\s\S]*NegativeLength[\s\S]*InitializedLengthMismatch[\s\S]*LengthExceedsCapacity[\s\S]*EmptyStorageMetadataMismatch[\s\S]*OwnedStorageCapacityMismatch[\s\S]*OwnedStorageExtentMismatch/, 'Vec Copy raw-access invariant failure reasons must remain a typed enum instead of an opaque bool');
assert.match(vecInvariantCode, /enum\s+VecCopyInvariant:[\s\S]*Valid[\s\S]*Invalid\s+%VecCopyInvariantInvalid/, 'Vec invariant result must be a typed proof enum with explicit invalid reason payload');
assert.match(vecInvariantCode, /fn\s+vec_storage_invalid_to_copy_invalid\s+%fn\s+VecStorageInvariantInvalid\s+VecCopyInvariantInvalid[\s\S]*VecStorageInvariantInvalid::NegativeLength:[\s\S]*VecCopyInvariantInvalid::NegativeLength[\s\S]*VecStorageInvariantInvalid::OwnedStorageExtentMismatch:[\s\S]*VecCopyInvariantInvalid::OwnedStorageExtentMismatch/, 'Vec storage-to-Copy invariant adapter must map typed failure reasons through an exhaustive match');
assert.match(vecBufferCopyInvariantSection, /fn\s+copy_invariant\s+<\.T:\s*Copy>\s+%fn\s+&OwnedBuffer\s+\.T\s+VecCopyInvariant[\s\S]*match\s+storage_invariant\s+buffer:[\s\S]*VecStorageInvariant::Valid:[\s\S]*VecCopyInvariant::Valid[\s\S]*VecStorageInvariant::Invalid\s+reason:[\s\S]*VecCopyInvariant::Invalid\s+vec_storage_invalid_to_copy_invalid\s+reason/, 'Vec Copy-only raw access invariant must delegate payload-independent metadata/extent proof to VecStorageInvariant');
assert.doesNotMatch(vecBufferCopyInvariantSection, /\blet\s+len0\s+%i32|\blet\s+initialized_len0\s+%i32|\blet\s+cap0\s+%i32/, 'Vec Copy-only raw access invariant must not duplicate storage metadata proof logic after the storage invariant split');
assert.match(vecInvariantCode, /fn\s+copy_invariant\s+<\.T:\s*Copy>\s+%fn\s+&Vec\s+\.T\s+VecCopyInvariant[\s\S]*copy_invariant/, 'Vec invariant helper must expose a Copy-only Vec facade proof observer for raw access boundaries');
assert.doesNotMatch(vecInvariantCode, /fn\s+(?:copy|storage)_invariant\s+<\.T[^>]*>\s+%fn\s+&(?:Vec|OwnedBuffer)\s+\.T\s+bool\b/, 'Vec invariant helpers must not collapse proof evidence to bool');
for (const bound of ['Copy', 'Drop']) {
    const constraint = String.raw`\s+<\.T:\s*${bound}>`;
    const create = publicFunctionSection(vecStorageApiCode, 'new', constraint);
    const reserve = publicFunctionSection(vecStorageApiCode, 'with_capacity', constraint);
    const allocator = publicFunctionSection(vecStorageAllocCode, 'vec_alloc_empty', constraint);
    assert.match(create, /%fn\s+void\s+Result\s+Vec\s+\.T\s+StdErrorKind\s+\\void:\s+alloc::vec_alloc_empty\s+8\s*$/, `Vec.new must use capacity 8 for ${bound}`);
    assert.match(reserve, /\\requested_cap:\s+if:\s+lt\s+requested_cap\s+0\s+then:\s+Result::Err\s+StdErrorKind::InvalidOperation\s+else:\s+(?:%Result\s+Vec\s+\.T\s+StdErrorKind\s+)?alloc::vec_alloc_empty\s+requested_cap\s*$/, `Vec.with_capacity must reject negative capacities before allocation for ${bound}`);
    assert.match(allocator, /%fn\s+i32\s+Result\s+Vec\s+\.T\s+StdErrorKind\s+\\requested_cap:\s+allocate\s+requested_cap\s*$/, `Vec allocation must preserve the ${bound} constraint`);
}
for (const name of ['types', 'storage', 'access', 'mutation', 'query', 'transform', 'sort']) {
    assert.match(vecRootCode, new RegExp(`pub\\s+#import\\s+"\\.\\/vec\\/${name}"\\s+as\\s+@merge`), `Vec root must merge re-export vec/${name}.nepl`);
}
assert.doesNotMatch(vecRootCode, /pub\s+#import\s+"\.\/vec\/raw"\s+as\s+@merge/, 'Vec root must not merge re-export unchecked vec/raw.nepl');
assert.doesNotMatch(vecRootCode, /\b(?:fn|struct|enum|trait)\s+\w+\b/, 'Vec root must be a pure facade without implementation bodies');
assert.doesNotMatch(vecRootCode, /\bas\s+vec_/, 'Vec root must not keep private delegation aliases after becoming a merge facade');
for (const name of ['VecStorage', 'OwnedBuffer', 'Vec', 'VecPushRejected', 'VecPushError', 'VecReplaceRejected', 'VecReplaceError', 'VecTransformError', 'VecSortError', 'VecPop', 'VecPartition']) {
    assert.doesNotMatch(vecRootCode, new RegExp(`(?:enum|struct)\\s+${name}\\b`), `Vec root must not own ${name}; it belongs in vec/types.nepl`);
    assert.match(vecTypesCode, new RegExp(`(?:enum|struct)\\s+${name}\\b`), `vec/types.nepl must own ${name}`);
}
for (const name of ['empty', 'vec_alloc_empty', 'vec_free_storage', 'new', 'with_capacity', 'filled']) {
    assert.match(vecStorageCode, new RegExp(`fn\\s+${name}\\b`), `vec/storage.nepl must own ${name}`);
}
for (const name of ['view', 'api', 'fill']) {
    assert.match(vecStorageRootCode, new RegExp(`pub\\s+#import\\s+"\\.\\/storage\\/${name}"\\s+as\\s+@merge`), `vec/storage.nepl must merge re-export storage/${name}.nepl`);
}
for (const name of ['alloc', 'cleanup', 'lifecycle']) {
    assert.doesNotMatch(vecStorageRootCode, new RegExp(`pub\\s+#import\\s+"\\.\\/storage\\/${name}"\\s+as\\s+@merge`), `vec/storage.nepl must not re-export internal storage/${name}.nepl`);
}
assert.doesNotMatch(vecStorageRootCode, /\b(?:fn|struct|enum|trait)\s+\w+\b/, 'vec/storage.nepl must be a pure facade without implementation bodies');
for (const name of ['empty']) {
    assert.match(vecStorageViewCode, new RegExp(`fn\\s+${name}\\b`), `vec/storage/view.nepl must own ${name}`);
}
assert.match(vecStorageViewCode, /pub\s+fn\s+empty\s+<\.T>\s+%fn\s+void\s+Vec\s+\.T\b/, 'Vec.empty typed constructor may accept non-Copy payloads because it constructs only zero-allocation Empty storage');
assert.match(vecStorageViewCode, /Vec\s+OwnedBuffer\s+0\s+0\s+0\s+VecStorage::Empty/, 'Vec.empty must construct the exact zero-length Empty OwnedBuffer shape');
assert.doesNotMatch(vecStorageViewCode, /\b(?:alloc_region|alloc_region_bytes|dealloc_region|realloc_region|mem_ptr_wrap|field::get|field::get_ref|load|store)\b|VecStorage(?:<\.T>)?::Owned/, 'Vec.empty must not allocate, project, or touch runtime storage when non-Copy payloads are permitted');
assert.doesNotMatch(vecStorageViewCode, /pub\s+fn\s+vec_empty_region\b/, 'Vec empty RegionToken sentinel helper must remain private to storage/view.nepl');
assert.doesNotMatch(vecStorageViewCode, /\bfn\s+vec_storage_mem_ptr\b/, 'Vec storage MemPtr projection must not be exposed as a lower-level storage-state helper');
assert.match(vecStorageAllocCode, /\bfn\s+vec_alloc_empty\b/, 'vec/storage/alloc.nepl must own vec_alloc_empty');
for (const name of ['new', 'with_capacity']) {
    assert.doesNotMatch(vecStorageAllocCode, new RegExp(`fn\\s+${name}\\b`), `vec/storage/alloc.nepl must not own public ${name}`);
    assert.match(vecStorageApiCode, new RegExp(`fn\\s+${name}\\b`), `vec/storage/api.nepl must own public ${name}`);
}
assert.match(vecStorageCleanupCode, /\bfn\s+vec_free_storage\b/, 'vec/storage/cleanup.nepl must own vec_free_storage');
assert.match(vecStorageCleanupCode, /fn\s+vec_free_storage\s+<\.T:\s*Copy>\s+%fn\s+VecStorage\s+\.T\s+unit\b/, 'vec/storage/cleanup.nepl storage-only cleanup must take the owner-carrying storage enum and remain Copy-only until element drop traversal exists');
assert.match(vecStorageFillCode, /\bfn\s+filled\b/, 'vec/storage/fill.nepl must own filled');
for (const name of ['len', 'cap', 'data_mem_view', 'is_empty']) {
    assert.match(vecAccessCode, new RegExp(`fn\\s+${name}\\b`), `vec/access.nepl must own ${name}`);
}
for (const name of ['header', 'data']) {
    assert.match(vecAccessRootCode, new RegExp(`pub\\s+#import\\s+"\\.\\/access\\/${name}"\\s+as\\s+@merge`), `vec/access.nepl must merge re-export access/${name}.nepl`);
}
assert.doesNotMatch(vecAccessRootCode, /\b(?:fn|struct|enum|trait)\s+\w+\b/, 'vec/access.nepl must be a pure facade without implementation bodies');
for (const name of ['len', 'cap', 'is_empty']) {
    assert.match(vecAccessHeaderCode, new RegExp(`fn\\s+${name}\\b`), `vec/access/header.nepl must own ${name}`);
}
for (const name of ['data_mem_view']) {
    assert.match(vecAccessDataCode, new RegExp(`fn\\s+${name}\\b`), `vec/access/data.nepl must own ${name}`);
}
assert.doesNotMatch(vecAccessDataCode, /\bfn\s+data_ptr\b/, 'Vec.data_ptr must not reappear as a public raw i32 storage observer');
assert.doesNotMatch(vecAccessDataCode, /\bfn\s+data_mem_ptr\b/, 'Vec.data_mem_ptr must not remain as a compatibility alias that collapses data view evidence to MemPtr');
assert.match(vecAccessDataCode, /enum\s+VecDataView<\.T>:[\s\S]*Empty[\s\S]*Data\s+%MemPtr \.T[\s\S]*Invalid\s+%VecCopyInvariantInvalid/, 'Vec data view must preserve Empty/Data/Invalid evidence as a typed enum');
assert.match(vecAccessDataCode, /fn data_mem_view <\.T: Copy> %fn &Vec \.T VecDataView \.T/, 'Vec.data_mem_view must remain Copy-only because the Data branch exposes storage identity');
assert.match(vecAccessDataCode, /match\s+copy_invariant\s+v_buffer:[\s\S]*VecCopyInvariant::Invalid\s+reason:[\s\S]*VecDataView::Invalid\s+reason[\s\S]*VecCopyInvariant::Valid:[\s\S]*match\s+v_storage:/, 'Vec.data_mem_view must preserve typed invariant refutation evidence before deriving a raw storage view');
assert(vecAccessDataCode.search(/copy_invariant\s+v_buffer/) < vecAccessDataCode.search(/region_ptr\s+region/), 'Vec.data_mem_view must not project RegionToken before the invariant guard');
assert.match(vecAccessDataCode, /match\s+v_storage:[\s\S]*VecStorage::Empty:[\s\S]*VecDataView::Empty[\s\S]*VecStorage::Owned\s+region:[\s\S]*VecDataView::Data\s+region_ptr\s+region/, 'Vec.data_mem_view must observe the owner-carrying storage enum without using a null MemPtr sentinel');
assert.match(vecAccessDataSource, /diag_codes:\s*type\.trait_bound\.unsatisfied[\s\S]*data_mem_view\s+&v/, 'Vec raw data observer must reject non-Copy payloads in doctests');
assert.doesNotMatch(dataMemPtrUsageExample, /\bcore\/mem\/internal\b|\bmem_ptr_addr\b/, 'Vec.data_mem_view usage example must not teach raw address observation through core/mem/internal');
assert.match(dataMemPtrUsageExample, /\bmatch\s+data_mem_view\s+&v:[\s\S]*VecDataView::Empty:[\s\S]*VecDataView::Data\s+_p:[\s\S]*VecDataView::Invalid\s+_reason:[\s\S]*\bfree\s+v/, 'Vec.data_mem_view usage example must show exhaustive typed observer use while retaining the Vec owner for cleanup');
assert.doesNotMatch(vecStdlibTestSource, /\bcore\/mem\/internal\b|\bmem_ptr_addr\b|data pointer positive/, 'stdlib/tests/vec.n.md must validate public Vec behavior without observing raw backing addresses');
assert.match(vecStdlibTestSource, /with_capacity starts empty/, 'stdlib/tests/vec.n.md must cover allocation behavior through public Vec observers');
assert.equal(fs.existsSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/raw.nepl')), false, 'vec/raw.nepl must not remain as an explicitly importable unchecked Vec facade');
assert.equal(fs.existsSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/raw.n.md')), false, 'vec/raw.n.md must not replace the removed unchecked Vec facade');
assert.equal(fs.existsSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/raw/element.nepl')), false, 'vec/raw/element.nepl must not remain as an explicitly importable unchecked Vec element helper');
assert.equal(fs.existsSync(path.join(repoRoot, 'stdlib/alloc/collections/vec/raw/element.n.md')), false, 'vec/raw/element.n.md must not replace the removed unchecked Vec element helper');
for (const relPath of [
    'stdlib/alloc/collections/vec/sort/raw.nepl',
    'stdlib/alloc/collections/vec/sort/raw.n.md',
    'stdlib/alloc/collections/vec/sort/raw/access.nepl',
    'stdlib/alloc/collections/vec/sort/raw/access.n.md',
    'stdlib/alloc/collections/vec/sort/raw/quick.nepl',
    'stdlib/alloc/collections/vec/sort/raw/quick.n.md',
    'stdlib/alloc/collections/vec/sort/raw/heap.nepl',
    'stdlib/alloc/collections/vec/sort/raw/heap.n.md',
]) {
    assert.equal(fs.existsSync(path.join(repoRoot, relPath)), false, `${relPath} must not remain as an explicitly importable unchecked Vec sort helper`);
}
assert.doesNotMatch(vecCode, /#import\s+"(?:\.\.\/raw|\.\/raw|alloc\/collections\/vec\/raw)"/, 'Vec implementation must not depend on an explicitly importable vec/raw unchecked helper facade');
assert.doesNotMatch(sortFamilyCode, /#import\s+"(?:\.\.\/raw|\.\/raw|alloc\/collections\/vec\/sort\/raw)(?:\/[^"]*)?"/, 'Vec sort implementation must not depend on an explicitly importable vec/sort/raw unchecked helper facade');
for (const name of ['vec_read_at', 'vec_write_at']) {
    assert.doesNotMatch(vecCode, new RegExp(`\\b(?:pub\\s+)?fn\\s+${name}\\b`), `${name} must not reappear as a shared Vec raw helper`);
    assert.doesNotMatch(vecRootCode, new RegExp(`\\b${name}\\b`), `Vec root facade must not expose ${name}`);
}
assert.doesNotMatch(vecTransformPrefixCode, /\bpub\s+fn\s+(?:prefix_len|write_range|copy_range|keep_range)\b/, 'Vec prefix raw/boundary helpers must remain private implementation details');
assert.doesNotMatch(vecCode, /\b(?:pub\s+)?fn\s+vec_(?:get_read_at|push_write_at|replace_write_at|pop_read_at|map_write_at|filter_write_at|prefix_write_at)\b/, 'Vec must not add shared raw element helper declarations just to replace the removed vec/raw facade');
for (const name of ['map', 'filter', 'partition', 'try_clone', 'take_while', 'drop_while']) {
    assert.match(vecTransformCode, new RegExp(`fn\\s+${name}\\b`), `vec/transform facade closure must expose ${name}`);
}
for (const name of ['map', 'filter', 'prefix']) {
    assert.match(vecTransformRootCode, new RegExp(`pub\\s+#import\\s+"\\.\\/transform\\/${name}"\\s+as\\s+@merge`), `vec/transform.nepl must merge re-export transform/${name}.nepl`);
}
assert.doesNotMatch(vecTransformRootCode, /\b(?:fn|struct|enum|trait)\s+\w+\b/, 'vec/transform.nepl must be a pure facade without implementation bodies');
assert.match(vecTransformMapCode, /\bfn\s+map\b/, 'vec/transform/map.nepl must own map');
assert.match(vecTransformFilterRootCode, /pub\s+#import\s+"\.\/filter\/select"\s+as\s+@merge/, 'vec/transform/filter.nepl must merge re-export filter/select.nepl');
assert.match(vecTransformFilterRootCode, /pub\s+#import\s+"\.\/filter\/partition"\s+as\s+@merge/, 'vec/transform/filter.nepl must merge re-export filter/partition.nepl');
assert.doesNotMatch(vecTransformFilterRootCode, /\b(?:fn|struct|enum|trait)\s+\w+\b/, 'vec/transform/filter.nepl must be a pure facade without implementation bodies');
assert.match(vecTransformFilterSelectCode, /\bfn\s+filter\b/, 'vec/transform/filter/select.nepl must own filter');
assert.doesNotMatch(vecTransformFilterSelectCode, /\bfn\s+partition\b|\bvec_partition_/, 'vec/transform/filter/select.nepl must not own partition APIs');
assert.match(vecTransformFilterPartitionRootCode, /pub\s+#import\s+"\.\/partition\/build"\s+as\s+@merge/, 'vec/transform/filter/partition.nepl must merge re-export partition/build.nepl');
assert.match(vecTransformFilterPartitionRootCode, /pub\s+#import\s+"\.\/partition\/view"\s+as\s+@merge/, 'vec/transform/filter/partition.nepl must merge re-export partition/view.nepl');
assert.doesNotMatch(vecTransformFilterPartitionRootCode, /\b(?:fn|struct|enum|trait)\s+\w+\b/, 'vec/transform/filter/partition.nepl must be a pure facade without implementation bodies');
assert.match(vecTransformFilterPartitionBuildCode, /\bfn\s+partition\b/, 'vec/transform/filter/partition/build.nepl must own partition');
assert.doesNotMatch(vecTransformFilterPartitionBuildCode, /\bpub\s+fn\s+(?:matched|rest|from_parts|with_parts|free|write_partition|fill_partition)\b/);
assert.doesNotMatch(vecTransformCode, /\b[A-Za-z_]\w*<\.[TU]>/, 'Vec transform calls must use inferred arguments or a result annotation');
assert.doesNotMatch(vecTransformCode, /\bvec_partition_(?:matched|rest|free)\w*\b/);
for (const name of ['matched', 'rest', 'from_parts', 'with_parts', 'free']) {
    assert.match(vecTransformFilterPartitionViewCode, new RegExp(`fn\\s+${name}\\b`), `vec/transform/filter/partition/view.nepl must own ${name}`);
}
assert.doesNotMatch(vecTransformFilterPartitionViewCode, /\bfn\s+partition\b/, 'vec/transform/filter/partition/view.nepl must not own partition construction');
assert.doesNotMatch(vecTransformFilterPartitionCode, /\bfn\s+filter\b/, 'vec/transform/filter/partition family must not own filter');
for (const name of ['try_clone', 'take_while', 'drop_while']) {
    assert.match(vecTransformPrefixCode, new RegExp(`fn\\s+${name}\\b`), `vec/transform/prefix.nepl must own ${name}`);
}
for (const name of ['get', 'count', 'fold', 'reduce', 'find', 'any', 'all']) {
    assert.match(vecQueryCode, new RegExp(`fn\\s+${name}\\b`), `vec/query facade closure must expose ${name}`);
}
for (const name of ['get', 'aggregate', 'predicate']) {
    assert.match(vecQueryRootCode, new RegExp(`pub\\s+#import\\s+"\\.\\/query\\/${name}"\\s+as\\s+@merge`), `vec/query.nepl must merge re-export query/${name}.nepl`);
}
assert.doesNotMatch(vecQueryRootCode, /\b(?:fn|struct|enum|trait)\s+\w+\b/, 'vec/query.nepl must be a pure facade without implementation bodies');
assert.match(vecQueryGetCode, /\bfn\s+get\b/, 'vec/query/get.nepl must own get');
for (const name of ['count', 'fold', 'reduce']) {
    assert.match(vecQueryAggregateCode, new RegExp(`fn\\s+${name}\\b`), `vec/query/aggregate.nepl must own ${name}`);
}
for (const name of ['find', 'any', 'all']) {
    assert.match(vecQueryPredicateCode, new RegExp(`fn\\s+${name}\\b`), `vec/query/predicate.nepl must own ${name}`);
}
for (const name of ['push', 'replace', 'pop', 'clear', 'free']) {
    assert.match(vecMutationCode, new RegExp(`fn\\s+${name}\\b`), `vec/mutation.nepl must own ${name}`);
}
for (const name of ['push', 'replace', 'pop', 'cleanup']) {
    assert.match(vecMutationRootCode, new RegExp(`pub\\s+#import\\s+"\\.\\/mutation\\/${name}"\\s+as\\s+@merge`), `vec/mutation.nepl must merge re-export mutation/${name}.nepl`);
}
assert.doesNotMatch(vecMutationRootCode, /\b(?:fn|struct|enum|trait)\s+\w+\b/, 'vec/mutation.nepl must be a pure facade without implementation bodies');
assert.match(vecMutationPushCode, /\bfn\s+push\b/, 'vec/mutation/push.nepl must own push');
assert.match(vecMutationReplaceCode, /\bfn\s+replace\b/, 'vec/mutation/replace.nepl must own replace');
assert.doesNotMatch(vecMutationReplaceCode, /\bfn\s+replace_drop_old\b/, 'owned replacement must use the replace overload');
assert.match(vecMutationPopCode, /\bfn\s+pop\b/, 'vec/mutation/pop.nepl must own pop');
for (const name of ['clear', 'free']) {
    assert.match(vecMutationCleanupCode, new RegExp(`fn\\s+${name}\\b`), `vec/mutation/cleanup.nepl must own ${name}`);
}
assert.match(vecCode, /enum\s+VecStorage<\.T>:[\s\S]*Empty[\s\S]*Owned\s+<RegionToken<\.T>>/, 'Vec storage owner state must bind the owned RegionToken to the Owned enum variant');
const rawBoundaryEvidencePattern = /\b(?:mem_ptr_wrap|mem_ptr_addr|mem_ptr_add|region_ptr|alloc_ptr|realloc_ptr|dealloc_ptr|alloc_region|alloc_region_bytes|dealloc_region|(?:load|store)(?:_i32|_u8)?|mem_copy|mem_move|alloc_raw|dealloc_raw|realloc_raw|mem_size|mem_grow|memset_u8|fill_u8|fill_i32|mem_fill)\b|#intrinsic\s+"(?:load|store|str_addr|str_from_addr_unchecked)"/;
for (const relPath of [
    'stdlib/alloc/collections/vec.nepl',
    'stdlib/alloc/collections/vec/access.nepl',
    'stdlib/alloc/collections/vec/access/header.nepl',
    'stdlib/alloc/collections/vec/storage.nepl',
    'stdlib/alloc/collections/vec/storage/api.nepl',
    'stdlib/alloc/collections/vec/mutation.nepl',
    'stdlib/alloc/collections/vec/query.nepl',
    'stdlib/alloc/collections/vec/query/get.nepl',
    'stdlib/alloc/collections/vec/query/aggregate.nepl',
    'stdlib/alloc/collections/vec/query/predicate.nepl',
    'stdlib/alloc/collections/vec/transform.nepl',
    'stdlib/alloc/collections/vec/transform/filter.nepl',
    'stdlib/alloc/collections/vec/transform/filter/partition.nepl',
    'stdlib/alloc/collections/vec/transform/filter/partition/view.nepl',
    'stdlib/alloc/collections/vec/types.nepl',
    'stdlib/alloc/collections/vec/sort.nepl',
    'stdlib/alloc/collections/vec/sort/common.nepl',
    'stdlib/alloc/collections/vec/sort/merge.nepl',
]) {
    assert.doesNotMatch(readImplementation(relPath), rawBoundaryEvidencePattern, `${relPath} must not carry direct raw memory boundary evidence`);
}
for (const relPath of [
    'stdlib/alloc/collections/vec/access/data.nepl',
    'stdlib/alloc/collections/vec/mutation/cleanup.nepl',
    'stdlib/alloc/collections/vec/mutation/push.nepl',
    'stdlib/alloc/collections/vec/mutation/pop.nepl',
    'stdlib/alloc/collections/vec/mutation/replace.nepl',
    'stdlib/alloc/collections/vec/storage/alloc.nepl',
    'stdlib/alloc/collections/vec/storage/cleanup.nepl',
    'stdlib/alloc/collections/vec/storage/fill.nepl',
    'stdlib/alloc/collections/vec/transform/filter/select.nepl',
    'stdlib/alloc/collections/vec/transform/filter/partition/build.nepl',
    'stdlib/alloc/collections/vec/transform/map.nepl',
    'stdlib/alloc/collections/vec/transform/prefix.nepl',
    'stdlib/alloc/collections/vec/sort/quick.nepl',
    'stdlib/alloc/collections/vec/sort/heap.nepl',
    'stdlib/alloc/collections/vec/sort/simple/insertion.nepl',
    'stdlib/alloc/collections/vec/sort/simple/selection.nepl',
    'stdlib/alloc/collections/vec/sort/simple/exchange.nepl',
    'stdlib/alloc/collections/vec/sort/simple/gap.nepl',
    'stdlib/alloc/collections/vec/sort/merge/api.nepl',
]) {
    assert.match(readImplementation(relPath), rawBoundaryEvidencePattern, `${relPath} must carry source-level raw memory boundary evidence`);
}
assert.match(ownedBufferSection, /len\s+<i32>[\s\S]*initialized_len\s+<i32>[\s\S]*cap\s+<i32>[\s\S]*storage\s+<VecStorage<\.T>>/, 'OwnedBuffer must own len/initialized_len/cap/storage so live length, initialized prefix, and free obligation state are separated from the Vec facade');
assert.match(vecStructSection, /buffer\s+<OwnedBuffer<\.T>>/, 'Vec must be a facade over OwnedBuffer instead of storing backing storage directly');
assert.doesNotMatch(vecStructSection, /\b(?:len|initialized_len|cap|storage)\s+</, 'Vec facade must not reintroduce direct len/initialized_len/cap/storage fields');
assert.match(vecCode, /pub\s+fn\s+empty\s+<\.T>\s+%fn\s+void\s+Vec\s+\.T\s+\\void:\s+Vec\s+OwnedBuffer\s+0\s+0\s+0\s+VecStorage::Empty/, 'Vec.empty must construct typed Empty storage through OwnedBuffer without a zero-length RegionToken sentinel');
assert.doesNotMatch(vecCode, /OwnedBuffer(?:<\.[TU]>)?\s+(?:v_len\s+v_cap|next_len\s+v_cap|src_len\s+out_cap|keep_len\s+out_cap|left_len\s+left_cap|right_len\s+right_cap|0\s+0\s+VecStorage(?:<\.[TU]>)?::Empty|0\s+requested_cap|n\s+n\s+\(VecStorage)/, 'Vec implementation must not regress to the old three-field OwnedBuffer constructor shape');
assert.match(vecStorageViewSource, /non-Copy[\s\S]*Empty[\s\S]*Resource IR の検査[\s\S]*破棄と領域の解放/, 'Vec.empty documentation must explain the non-Copy Empty metadata boundary and keep payload lifecycle on Resource IR proof');
assert.match(vecStorageAllocCode, /^fn\s+allocate\s+<\.T>\s+%fn\s+i32\s+Result\s+Vec\s+\.T\s+StdErrorKind\s+\\requested_cap:\s+if:\s+le\s+requested_cap\s+0\s+then:\s+Result::Ok\s+view::empty\s+else:\s+match\s+%Result\s+RegionToken\s+\.T\s+str\s+alloc_region\s+requested_cap:\s+Result::Ok\s+region:\s+Result::Ok\s+Vec\s+OwnedBuffer\s+0\s+0\s+requested_cap\s+VecStorage::Owned\s+region\s+Result::Err\s+_\w*:\s+Result::Err\s+StdErrorKind::OutOfMemory/m, 'Vec allocation must keep the payload uninitialized and preserve the RegionToken');
assert.match(vecStorageApiSource, /struct\s+DropPayload:[\s\S]*impl\s+Drop\s+for\s+DropPayload:[\s\S]*\bnew\b[\s\S]*\bwith_capacity\b/, 'Vec allocation constructor docs must cover Drop payload storage allocation through public API');
assertVecConstructorRejectsPlainPayload('new');
assertVecConstructorRejectsPlainPayload('with_capacity');
assert.match(vecCode, /fn\s+vec_free_storage\s+<\.T:\s*Copy>[\s\S]*\\storage:\s+match\s+storage:\s+VecStorage::Empty:\s+unit\s+VecStorage::Owned\s+region:\s+match\s+dealloc_region\s+region:/, 'Vec.free must consume the RegionToken owner only through the Owned storage variant');
assert.match(vecStorageCleanupSource, /VecStorage::Owned[\s\S]*Empty[\s\S]*RegionToken/, 'Vec.storage cleanup docs must explain that the owner token is structurally tied to the Owned variant');
assert.doesNotMatch(vecCode, /(?:->|Result<)\.Pair\b|Tuple:/, 'Vec must not return owner-carrying Vec pairs through anonymous .Pair/Tuple values');
assert.doesNotMatch(vecCode, /\bVec<\.[TU]>\s+(?:[A-Za-z_]\w*|\d+)\s+(?:[A-Za-z_]\w*|\d+)\s+(?:VecStorage|[A-Za-z_]\w*)/, 'Vec constructors must pass a single OwnedBuffer payload instead of direct len/cap/storage fields');
assert.match(vecCode, /struct\s+VecPop<\.T>:[\s\S]*vec\s+<Vec<\.T>>[\s\S]*item\s+<Option<\.T>>/, 'Vec.pop result must be a named struct with an owned Vec field');
assert.match(vecCode, /struct\s+VecPartition<\.T>:[\s\S]*matched\s+<Vec<\.T>>[\s\S]*rest\s+<Vec<\.T>>/, 'Vec.partition result must be a named struct with both owned Vec fields');
for (const field of ['matched', 'rest']) {
    assert.equal(mutationSection(vecTransformFilterPartitionViewCode, 'pub fn ' + field + ' <.T>'),
        'pub fn ' + field + ' <.T> %fn &VecPartition .T &Vec .T \\parts: field::get_ref parts "' + field + '"');
}
assertMutationOrder(mutationSection(vecTransformFilterPartitionViewCode, 'pub fn from_parts <.T>'),
    '%fn Vec .T fn Vec .T VecPartition .T', 'VecPartition left right');
const partitionFields = ['let left %Vec .T field::get parts "matched"', 'let right %Vec .T field::get parts "rest"'];
assertMutationOrder(mutationSection(vecTransformFilterPartitionViewCode, 'pub fn with_parts <.T,.R>'),
    '%impure fn VecPartition .T impure fn impure fn Vec .T impure fn Vec .T .R .R', ...partitionFields,
    'callback left right');
for (const bound of ['Copy', 'Drop']) {
    const free = mutationSection(vecTransformFilterPartitionViewCode, 'pub fn free <.T: ' + bound + '>');
    assertMutationOrder(free, '%impure fn VecPartition .T unit', ...partitionFields,
        'vec_cleanup::free left', 'vec_cleanup::free right');
    assert.equal((free.match(/vec_cleanup::free\b/g) ?? []).length, 2);
}
assert.match(vecTransformFilterPartitionViewSource, /neplg2:test\[compile_fail\][\s\S]*diag_code:\s*type\.owner_aggregate\.constructor_restricted[\s\S]*let\s+parts\s+%VecPartition\s+i32\s+VecPartition\s+left\s+right/, 'Vec.partition docs must keep user-source direct VecPartition construction as a compile_fail safety fixture');
for (const relPath of walkNeplFiles(path.join(repoRoot, 'stdlib'))) {
    assert.doesNotMatch(readImplementation(relPath), /\b(?:[a-zA-Z_][\w]*::)?Vec<[^>\n]+>\s+0\s+0\s+mem_ptr_wrap\s+0/, `${relPath} must use Vec.empty typed storage instead of raw null owner sentinel`);
}
function mutationSection(code, head) {
    const sections = code.split(/\n(?=(?:pub\s+)?fn\s+\w+\b)/)
        .map((item) => item.trim().replace(/\s+/g, ' '))
        .filter((item) => item.startsWith(head + ' '));
    assert.equal(sections.length, 1, 'expected one definition of ' + head);
    return sections[0];
}

function assertMutationOrder(section, ...operations) {
    let cursor = 0;
    for (const operation of operations) {
        const index = section.indexOf(operation, cursor);
        assert.notEqual(index, -1, 'missing ' + operation + ' in ' + section.split(': ')[0]);
        cursor = index + operation.length;
    }
}

const rawAccess = /\b(?:region_ptr|mem_ptr_addr|mem_ptr_add|load|store)\b|#intrinsic\s+"collection_slot_/;
const copyOnlyProof = /\b(?:VecCopyInvariant|copy_invariant|VecDataView|data_mem_view)\b/;
const ownedHeader = [
    'let v_initialized_len %i32 *field::get_ref v_buffer_ref "initialized_len"',
    'let v_buffer %OwnedBuffer .T field::get v "buffer"',
    'let v_storage %VecStorage .T field::get v_buffer "storage"',
];
const checkedHeader = [
    ownedHeader[0], 'let v_invariant %VecStorageInvariant storage_invariant v_buffer_ref',
    ...ownedHeader.slice(1), 'match v_invariant:', 'VecStorageInvariant::Invalid _reason:',
];
const rejectedPush = 'VecPushError VecPushRejected Vec OwnedBuffer v_len v_initialized_len v_cap v_storage element';
const privatePushSection = mutationSection(vecMutationPushCode, 'fn vec_push_storage_checked <.T>');
assertMutationOrder(privatePushSection, ...checkedHeader, rejectedPush + ' StdErrorKind::InvalidOperation',
    'VecStorageInvariant::Valid:', 'let next_len %i32 add v_len 1', 'le next_len 0',
    rejectedPush + ' StdErrorKind::CapacityExceeded', 'let byte_off %i32 mul v_len size_of %.T',
    'match next_capacity v_cap size_of %.T:', 'Result::Err grow_error:', rejectedPush + ' grow_error',
    'Result::Ok grown_cap:', 'match v_storage:', 'VecStorage::Empty:', 'alloc_region grown_cap',
    'vec_push_slot_store_initialized &grown_region byte_off element',
    'OwnedBuffer next_len next_len grown_cap VecStorage::Owned grown_region',
    'Result::Err VecPushError VecPushRejected Vec OwnedBuffer v_len v_initialized_len v_cap VecStorage::Empty element StdErrorKind::OutOfMemory',
    'VecStorage::Owned v_region:', 'vec_realloc_region_or_keep v_region grown_cap',
    'vec_push_slot_store_initialized &grown_region byte_off element',
    'OwnedBuffer next_len next_len grown_cap VecStorage::Owned grown_region',
    'let old_region %RegionToken .T field::get e "region"',
    'VecPushRejected Vec OwnedBuffer v_len v_initialized_len v_cap VecStorage::Owned old_region element',
    'vec_push_slot_store_initialized &v_region byte_off element',
    'OwnedBuffer next_len next_len v_cap VecStorage::Owned v_region');
assert.doesNotMatch(privatePushSection, rawAccess);
assert.doesNotMatch(privatePushSection, copyOnlyProof);
assert.equal(privatePushSection.match(/\badd v_len 1\b/g)?.length, 1);
assert.equal(privatePushSection.match(/\bmul v_len size_of %\.T\b/g)?.length, 1);
assertMutationOrder(mutationSection(vecMutationPushCode, 'fn next_capacity %fn i32 fn i32 Result i32 StdErrorKind'),
    'or lt cap0 0 le elem_size 0', 'div_s max_alloc_payload_bytes elem_size', 'ge cap0 max_count',
    'StdErrorKind::CapacityExceeded', 'gt cap0 half_limit', 'Result::Ok max_count', 'Result::Ok mul cap0 2');
assertMutationOrder(mutationSection(vecMutationPushCode, 'fn vec_push_slot_store_initialized <.T>'),
    '%impure fn &RegionToken .T impure fn i32 impure fn .T unit', 'store raw element',
    '#intrinsic "collection_slot_initialize_empty" <.T> storage byte_off');
const checkedPop = mutationSection(vecMutationPopCode, 'fn vec_pop_storage_checked <.T>');
assertMutationOrder(checkedPop, ...checkedHeader, 'VecPop Vec OwnedBuffer v_len v_initialized_len v_cap v_storage none',
    'VecStorageInvariant::Valid:', 'let byte_off %i32 mul next_len size_of %.T',
    'vec_pop_move_out_initialized_slot &v_region byte_off', 'OwnedBuffer next_len next_len v_cap');
assert.doesNotMatch(checkedPop, copyOnlyProof);
assert.doesNotMatch(checkedPop, rawAccess);
assertMutationOrder(mutationSection(vecMutationPopCode, 'fn vec_pop_move_out_initialized_slot <.T>'),
    '%impure fn &RegionToken .T impure fn i32 .T', 'load raw',
    '#intrinsic "collection_slot_move_out" <.T> storage byte_off', 'loaded');
const copyPop = mutationSection(vecMutationPopCode, 'fn vec_pop_move_out_initialized_slot <.T: Copy>');
assertMutationOrder(copyPop, '%impure fn Vec .T impure fn i32 VecPop .T',
    'match query::get &v next_len:', 'Option::None: VecPop v none', 'Option::Some element:',
    'field::get v "buffer"', 'field::get buffer "storage"', 'VecStorage::Owned region:',
    'let storage &region', 'let byte_off mul next_len size_of %.T',
    '#intrinsic "collection_slot_move_out" <.T> storage byte_off',
    'OwnedBuffer next_len next_len capacity VecStorage::Owned region some element');
assert.doesNotMatch(copyPop, /\b(?:load|store|region_ptr|mem_ptr_addr|mem_ptr_add|Drop::drop)\b/);
assert.equal(copyPop.match(/#intrinsic "collection_slot_/g)?.length, 1);
for (const bound of ['Copy', 'Drop']) {
    const constraint = '<.T: ' + bound + '>';
    for (const [code, name, signature, body] of [
        [vecMutationPushCode, 'push', '%impure fn Vec .T impure fn .T Result Vec .T VecPushError .T', 'vec_push_storage_checked v element'],
        [vecMutationPopCode, 'pop', '%impure fn Vec .T VecPop .T',
            bound === 'Copy'
                ? 'let current_len header::len &v if le current_len 0: then: VecPop v none else: vec_pop_move_out_initialized_slot v sub current_len 1'
                : 'vec_pop_storage_checked v'],
        [vecMutationPopCode, 'drop_last', '%impure fn Vec .T Vec .T', 'drop_last_checked v'],
    ]) {
        const section = mutationSection(code, 'pub fn ' + name + ' ' + constraint);
        assertMutationOrder(section, signature, body);
        assert.doesNotMatch(section, rawAccess);
        assert.doesNotMatch(section, copyOnlyProof);
    }
    const tail = mutationSection(vecMutationPopCode, 'fn drop_last_checked ' + constraint);
    assertMutationOrder(tail, ...checkedHeader, 'VecStorageInvariant::Valid:',
        'let next_len %i32 sub v_len 1', 'let byte_off %i32 mul next_len size_of %.T',
        'drop_initialized &v_region byte_off', 'OwnedBuffer next_len next_len v_cap');
    assert.doesNotMatch(tail, copyOnlyProof);
    assert.doesNotMatch(tail, rawAccess);
    const drop = mutationSection(vecMutationPopCode, 'fn drop_initialized ' + constraint);
    const replace = mutationSection(vecMutationReplaceCode, 'fn replace_initialized ' + constraint);
    const address = ['let data %MemPtr .T region_ptr storage', 'let slot %MemPtr .T mem_ptr_add data byte_off',
        'let raw %i32 mem_ptr_addr slot'];
    const drops = bound === 'Drop';
    assertMutationOrder(drop, '%impure fn &RegionToken .T impure fn i32 unit',
        ...(drops ? [...address, 'let loaded %.T load raw', 'Drop::drop &loaded'] : []),
        '#intrinsic "collection_slot_drop_initialized" <.T> storage byte_off');
    assertMutationOrder(replace, '%impure fn &RegionToken .T impure fn i32 impure fn .T unit',
        ...address, ...(drops ? ['let old %.T load raw', 'Drop::drop &old'] : []), 'store raw element',
        '#intrinsic "collection_slot_replace_drop_old" <.T, .T> storage byte_off');
    assert.equal(replace.match(/\bstore\b/g)?.length, 1);
    assert.doesNotMatch(drop, /\bstore\b/);
    if (!drops) assert.doesNotMatch(drop, rawBoundaryEvidencePattern);
    for (const section of [drop, replace]) {
        assert.equal(section.match(/\bload\b/g)?.length ?? 0, Number(drops));
        assert.equal(section.match(/\bDrop::drop\b/g)?.length ?? 0, Number(drops));
        assert.equal(section.match(/#intrinsic "collection_slot_/g)?.length, 1);
        assert.doesNotMatch(section, /\b(?:mem_copy|mem_move|load_\w+)\b/);
    }
    for (const [name, result, empty, last] of [
        ['clear', 'Vec .T', 'Vec OwnedBuffer 0 0 v_cap VecStorage::Empty', 'Vec OwnedBuffer 0 0 v_cap VecStorage::Owned region'],
        ['free', 'unit', 'unit', 'vec_cleanup_release_storage region'],
    ]) {
        const section = mutationSection(vecMutationCleanupCode, 'pub fn ' + name + ' ' + constraint);
        assertMutationOrder(section, '%impure fn Vec .T ' + result,
            ...(drops ? [ownedHeader[0]] : []),
            ...(name === 'clear' ? ['let v_cap %i32 *field::get_ref v_buffer_ref "cap"'] : []),
            ...ownedHeader.slice(1), 'match v_storage:', 'VecStorage::Empty: ' + empty, 'VecStorage::Owned region:',
            ...(drops ? ['release_prefix &region v_initialized_len'] : []), last);
        assert.doesNotMatch(section, rawAccess);
        assert.doesNotMatch(section, /\b(?:while|Drop::drop|mem_copy|mem_move)\b/);
        assert.equal(section.match(/\brelease_prefix\b/g)?.length ?? 0, Number(drops));
        assert.equal(section.match(/\bvec_cleanup_release_storage\b/g)?.length ?? 0, Number(name === 'free'));
    }
}
const releasePrefix = mutationSection(vecMutationCleanupCode, 'fn release_prefix <.T: Drop>');
assert.equal(vecMutationCleanupCode.match(/\bfn\s+release_prefix\b/g)?.length, 1);
assertMutationOrder(releasePrefix, '%impure fn &RegionToken .T impure fn i32 unit',
    'let data %MemPtr .T region_ptr storage', 'let mut i %i32 0', 'while lt i initialized_len:',
    'let byte_off %i32 mul i size_of %.T', 'let slot %MemPtr .T mem_ptr_add data byte_off',
    'let raw %i32 mem_ptr_addr slot', 'let loaded %.T load raw', 'Drop::drop &loaded', 'set i add i 1',
    '#intrinsic "collection_slot_drop_traversal" <.T> storage initialized_len');
assert.equal(releasePrefix.match(/\bload\b/g)?.length, 1);
assert.equal(releasePrefix.match(/\bDrop::drop\b/g)?.length, 1);
assert.equal(releasePrefix.match(/#intrinsic "collection_slot_/g)?.length, 1);
assert.doesNotMatch(vecMutationCode, /\bpub\s+fn\s+(?:release_prefix|drop_initialized|drop_last_checked|replace_initialized|vec_pop_move_out_initialized_slot|vec_push_slot_store_initialized|vec_cleanup_release_storage)\b/);
assert.doesNotMatch(vecMutationCode, /\b\w+<\.T>(?!:)/, 'Vec mutation calls must infer the element type');
assertMutationOrder(mutationSection(vecMutationCleanupCode, 'fn vec_cleanup_release_storage <.T>'),
    '%impure fn RegionToken .T unit', 'field::get region "raw"', 'field::get region "size"',
    'allocator::dealloc_raw raw total_size', '#intrinsic "collection_slot_storage_dealloc" <.T> &region');
assert.match(vecCode, /fn\s+into_owner\s+<\.T:\s*Copy>\s+<\(VecPop<\.T>\)->Vec<\.T>>/, 'Vec.pop Vec accessor must remain Copy-only because it discards the popped Option<T> payload');
assert.match(vecCode, /fn\s+with_item\s+<\.T,\.R>\s+<\(VecPop<\.T>,\(Vec<\.T>,Option<\.T>\)\*>\.R\)\*>\.R>[\s\S]*let\s+vec\s+<Vec<\.T>>\s+field::get\s+p\s+"vec"[\s\S]*let\s+(\w+)\s+<Option<\.T>>\s+field::get\s+p\s+"item"[\s\S]*callback\s+vec\s+\1\b/, 'Vec.pop must expose a generic owner-preserving eliminator that returns the Vec and popped Option<T> owners together');
assert.match(popSource, /struct\s+DropPayload:[\s\S]*impl\s+Drop\s+for\s+DropPayload:[\s\S]*\bpop\s+v1\b[\s\S]*\bwith_item\s+p\s+@finish\b/, 'Vec.pop docs must cover Drop payload move-out through the owner-preserving eliminator');
assert.match(popSource, /diag_codes:\s*type\.trait_bound\.unsatisfied[\s\S]*struct\s+NonCopyPayload:[\s\S]*%Vec\s+NonCopyPayload\s+empty\b[\s\S]*\bpop\s+v0\b/, 'Vec.pop must reject payloads with neither Copy nor Drop capability');
assertMutationOrder(mapSection,
    'match data_mem_view &out0:', 'VecDataView::Empty:', 'VecDataView::Invalid _reason:', 'VecDataView::Data out_data:',
    'let out_buffer %OwnedBuffer .U field::get out0 "buffer"', 'let out_storage %VecStorage .U field::get out_buffer "storage"');
assert.match(vecCode, /struct\s+VecPushRejected<\.T>:[\s\S]*vec\s+<Vec<\.T>>[\s\S]*item\s+<\.T>[\s\S]*struct\s+VecPushError<\.T>:[\s\S]*rejected\s+<VecPushRejected<\.T>>[\s\S]*error\s+<StdErrorKind>/, 'Vec.push failure payload must carry the consumed Vec owner, rejected item owner, and a copyable error kind');
for (const [code, type] of [[vecMutationPushCode, 'VecPush'], [vecMutationReplaceCode, 'VecReplace']]) {
    assertMutationOrder(mutationSection(code, 'pub fn error_kind <.T>'),
        '%fn &' + type + 'Error .T StdErrorKind', '*field::get_ref e "error"');
    assertMutationOrder(mutationSection(code, 'pub fn into_rejected <.T>'),
        '%fn ' + type + 'Error .T ' + type + 'Rejected .T', 'field::get e "rejected"');
    assertMutationOrder(mutationSection(code, 'pub fn with_rejected <.T,.R>'),
        '%impure fn ' + type + 'Rejected .T impure fn impure fn Vec .T impure fn .T .R .R',
        'let vec %Vec .T field::get rejected "vec"', 'let element %.T field::get rejected "item"', 'callback vec element');
    assertMutationOrder(mutationSection(code, 'pub fn into_owner <.T: Copy>'),
        '%fn ' + type + 'Error .T Vec .T', 'into_rejected e', 'field::get rejected "vec"');
}
assert.match(vecCode, /struct\s+VecReplaceRejected<\.T>:[\s\S]*vec\s+<Vec<\.T>>[\s\S]*item\s+<\.T>[\s\S]*struct\s+VecReplaceError<\.T>:[\s\S]*rejected\s+<VecReplaceRejected<\.T>>[\s\S]*error\s+<StdErrorKind>/, 'Vec.replace failure payload must carry the consumed Vec owner, rejected item owner, and a copyable error kind');
assert.match(vecMutationPushCode, /(?:^|\n)\s*struct\s+VecReallocRegionError<\.T>:\s+region\s+%RegionToken\s+\.T\s+error\s+%StdErrorKind/);
assert.doesNotMatch(vecMutationPushCode, /\bpub\s+(?:struct\s+VecReallocRegionError|fn\s+vec_realloc_region_(?:or_keep|error_kind|error_region))\b/, 'Vec grow RegionToken recovery helpers must not become public collection owner recovery surface');
assert.doesNotMatch(vecMutationPushCode, /\bfn\s+vec_realloc_region_error_region\b/, 'Vec grow must not expose a standalone owner-moving error-region accessor; recovery stays inside the private grow/push boundary');
assert.match(vecCode, /struct\s+VecTransformError<\.T>:[\s\S]*vec\s+<Vec<\.T>>[\s\S]*error\s+<StdErrorKind>[\s\S]*fn\s+with_error\s+<\.T,\.R>\s+<\(VecTransformError<\.T>,\(Vec<\.T>,StdErrorKind\)\*>\.R\)\*>\.R>[\s\S]*let\s+vec\s+<Vec<\.T>>\s+field::get\s+e\s+"vec"[\s\S]*let\s+error\s+<StdErrorKind>\s+field::get\s+e\s+"error"[\s\S]*callback\s+vec\s+error[\s\S]*fn\s+into_owner\s+<\.T:\s*Copy>\s+<\(VecTransformError<\.T>\)->Vec<\.T>>/, 'Vec transform failure payload must carry the consumed input Vec owner, provide an owner-preserving callback eliminator, and keep the Vec-only accessor Copy-only');
assert.match(vecCode, /struct\s+VecSortError<\.T>:[\s\S]*vec\s+<Vec<\.T>>[\s\S]*error\s+<StdErrorKind>[\s\S]*fn\s+with_error\s+<\.T,\.R>\s+<\(VecSortError<\.T>,\(Vec<\.T>,StdErrorKind\)\*>\.R\)\*>\.R>[\s\S]*let\s+vec\s+<Vec<\.T>>\s+field::get\s+e\s+"vec"[\s\S]*let\s+error\s+<StdErrorKind>\s+field::get\s+e\s+"error"[\s\S]*callback\s+vec\s+error[\s\S]*fn\s+into_owner\s+<\.T:\s*Copy>\s+<\(VecSortError<\.T>\)->Vec<\.T>>/, 'Vec sort failure payload must carry the consumed input Vec owner, provide an owner-preserving callback eliminator, and keep the Vec-only accessor Copy-only');
assertMutationOrder(mutationSection(vecMutationPushCode, 'fn vec_realloc_region_or_keep <.T>'),
    '%impure fn RegionToken .T impure fn i32 Result RegionToken .T VecReallocRegionError .T',
    'le new_cap 0', 'max_alloc_payload_bytes', 'gt new_cap max_count',
    'match realloc_region_bytes_keep region new_bytes:', 'Result::Ok grown_region:', 'Result::Ok grown_region',
    'Result::Err e:', 'VecReallocRegionError region_realloc_error_region e StdErrorKind::OutOfMemory');
assert.doesNotMatch(vecMutationPushCode, /fn\s+vec_realloc_region_or_keep\s+<\.T:\s*Copy>/, 'Vec storage-only grow helper must not require Copy because it never reads payload slots');
const get = mutationSection(vecQueryGetCode, 'pub fn get <.T: Copy>');
assertMutationOrder(get, '%fn &Vec .T fn i32 Option .T', 'if lt idx 0: then none',
    'else if ge idx header::len v: then none', 'else:', 'let buffer %&OwnedBuffer .T field::get_ref v "buffer"',
    'match storage_invariant buffer:', 'VecStorageInvariant::Invalid _: none', 'VecStorageInvariant::Valid:',
    'let storage %&VecStorage .T field::get_ref buffer "storage"', 'match storage:', 'VecStorage::Empty: none',
    'VecStorage::Owned region: some copy_slot region mul idx size_of %.T');
assert.equal(get.match(/\bstorage_invariant\b/g)?.length, 1);
assert.equal(get.match(/\bcopy_slot\b/g)?.length, 1);
assert.doesNotMatch(get, rawAccess);
assert.doesNotMatch(vecQueryGetCode, copyOnlyProof);
assert.doesNotMatch(vecQueryGetCode, /\bpub\s+fn\s+copy_slot\b|#import\s+"core\/mem\/(?:raw|internal)"/);
const copySlot = mutationSection(vecQueryGetCode, 'fn copy_slot <.T: Copy>');
assertMutationOrder(copySlot, '%fn &RegionToken .T fn i32 .T', 'let element_ref %&.T:',
    '#intrinsic "collection_slot_borrow_ref" <.T> storage offset', '*element_ref');
assert.equal(copySlot.match(/\*element_ref\b/g)?.length, 1);
assert.equal(vecQueryGetCode.match(/#intrinsic\s+"collection_slot_/g)?.length, 1);
const writeIfPresent = mutationSection(vecMutationReplaceCode, 'fn write_if_present <.T: Copy>');
const validIndex = ['VecStorageInvariant::Valid:', '*field::get_ref buffer "len"', 'if or lt idx 0 le n idx:'];
assertMutationOrder(writeIfPresent, 'match storage_invariant buffer:', 'VecStorageInvariant::Invalid _: false',
    ...validIndex, 'then false', 'VecStorage::Empty: false', 'VecStorage::Owned region:',
    'replace_initialized region byte_off element', 'true');
const borrowedReplace = mutationSection(vecMutationReplaceCode, 'pub fn replace <.T: Copy> %impure fn &Vec');
assertMutationOrder(borrowedReplace, 'let _ write_if_present v idx element', 'unit');
const replaceCopy = mutationSection(vecMutationReplaceCode, 'pub fn replace <.T: Copy> %impure fn Vec');
const replaceDrop = mutationSection(vecMutationReplaceCode, 'pub fn replace <.T: Drop> %impure fn Vec');
const replacementFailure = 'Result::Err VecReplaceError VecReplaceRejected v element StdErrorKind::InvalidOperation';
const ownedResult = 'impure fn i32 impure fn .T Result Vec .T VecReplaceError .T';
assertMutationOrder(replaceCopy, ownedResult, 'if write_if_present &v idx element:', 'then Result::Ok v', replacementFailure);
assertMutationOrder(replaceDrop, ownedResult, 'match storage_invariant buffer:', 'VecStorageInvariant::Invalid _:',
    replacementFailure, ...validIndex, replacementFailure, 'VecStorage::Empty:', replacementFailure,
    'VecStorage::Owned region:', 'replace_initialized region byte_off element', 'Result::Ok v');
for (const section of [writeIfPresent, borrowedReplace, replaceCopy, replaceDrop]) {
    assert.doesNotMatch(section, rawAccess);
}
const copyFilter = mutationSection(vecTransformFilterSelectCode, 'pub fn filter <.T: Copy>');
const partition = mutationSection(vecTransformFilterPartitionBuildCode, 'pub fn partition <.T: Copy>');
const copyProof = [
    'match copy_invariant v_buffer_ref:',
    'VecCopyInvariant::Invalid _reason: Result::Err VecTransformError v StdErrorKind::InvalidOperation',
    'VecCopyInvariant::Valid:',
];
const recoverInput = 'Result::Err e: Result::Err VecTransformError v e';
assertMutationOrder(mapSection, '%impure fn Vec .T impure fn fn .T .U Result Vec .U VecTransformError .T',
    ...copyProof, 'match %Result Vec .U StdErrorKind vec_storage::with_capacity src_len:', recoverInput,
    'let mut valid %bool le src_len out_cap', 'while and valid lt i src_len:', 'match vec_get::get &v i:',
    'let mapped %.U f element', 'store add mem_ptr_addr out_data mul i size_of %.U mapped',
    'Option::None: set valid false', 'if: valid then: vec_cleanup::free v', 'Result::Ok Vec OwnedBuffer src_len src_len out_cap out_storage',
    'else: vec_cleanup::free out0 Result::Err VecTransformError v StdErrorKind::InvalidOperation');
assertMutationOrder(copyFilter, '%impure fn Vec .T impure fn fn .T bool Result Vec .T VecTransformError .T',
    ...copyProof, 'let keep_len %i32 vec_query::count &v p',
    'match %Result Vec .T StdErrorKind vec_storage::with_capacity keep_len:', recoverInput,
    'let mut valid %bool le keep_len out_cap', 'while and valid lt read_i src_len:', 'match vec_get::get &v read_i:',
    'lt write_i keep_len then: store add mem_ptr_addr out_data mul write_i size_of %.T element',
    'Option::None: set valid false', 'if: and valid eq write_i keep_len then: vec_cleanup::free v',
    'Result::Ok Vec OwnedBuffer keep_len keep_len out_cap out_storage',
    'else: vec_cleanup::free out0 Result::Err VecTransformError v StdErrorKind::InvalidOperation');
assertMutationOrder(partition, '%impure fn Vec .T impure fn fn .T bool Result VecPartition .T VecTransformError .T',
    ...copyProof, 'let left_len %i32 vec_query::count &v p', 'let right_len %i32 sub src_len left_len',
    'or eq left_len 0 eq right_len 0', 'match vec_prefix::try_clone &v:', recoverInput,
    'Result::Ok copied: vec_cleanup::free v', 'Result::Ok VecPartition empty_side copied', 'Result::Ok VecPartition copied empty_side',
    'match %Result Vec .T StdErrorKind vec_storage::with_capacity left_len:', recoverInput,
    'match %Result Vec .T StdErrorKind vec_storage::with_capacity right_len:',
    'Result::Err e: vec_cleanup::free left0 Result::Err VecTransformError v e',
    'and le left_len left_cap le right_len right_cap', 'fill_partition &v p &left0 left_len &right0 right_len',
    'if: valid then: vec_cleanup::free v', 'Result::Ok VecPartition',
    'else: vec_cleanup::free left0 vec_cleanup::free right0 Result::Err VecTransformError v StdErrorKind::InvalidOperation');
assert.doesNotMatch(partition, rawAccess);
assertMutationOrder(mutationSection(vecTransformFilterPartitionBuildCode, 'fn fill_partition <.T: Copy>'),
    'match data_mem_view left:', 'VecDataView::Data left_data:', 'match data_mem_view right:',
    'VecDataView::Data right_data:', 'write_partition v p left_data left_len right_data right_len', '_: false', '_: false');
assertMutationOrder(mutationSection(vecTransformFilterPartitionBuildCode, 'fn write_partition <.T: Copy>'),
    'match vec_get::get v read_i:', 'lt left_i left_len then: store add mem_ptr_addr left_data', 'else: set valid false',
    'lt right_i right_len then: store add mem_ptr_addr right_data', 'else: set valid false', 'Option::None: set valid false',
    'and valid and eq left_i left_len eq right_i right_len');
const borrowedCopy = mutationSection(vecTransformPrefixCode, 'fn copy_range <.T: Copy>');
assertMutationOrder(borrowedCopy,
    'match %Result Vec .T StdErrorKind vec_storage::with_capacity keep_len:',
    'Result::Err e: Result::Err e', 'Result::Ok out0:', 'match data_mem_view &out0:',
    'VecDataView::Empty:', 'eq keep_len 0', 'Result::Ok out0',
    'VecDataView::Invalid _reason: vec_cleanup::free out0 Result::Err StdErrorKind::InvalidOperation',
    'VecDataView::Data out_data:', 'write_range v out_data src_from keep_len',
    'Result::Ok Vec OwnedBuffer keep_len keep_len out_cap out_storage',
    'else: vec_cleanup::free out0 Result::Err StdErrorKind::InvalidOperation');
assert.equal((borrowedCopy.match(/\bwith_capacity\b/g) ?? []).length, 1);
assert.doesNotMatch(borrowedCopy, /\bfree v\b/);
const rawCopy = mutationSection(vecTransformPrefixCode, 'fn write_range <.T: Copy>');
assertMutationOrder(rawCopy, 'while and valid lt i item_count:', 'match vec_get::get src add src_from i:',
    'Option::Some element: store add mem_ptr_addr out_data mul i size_of %.T element', 'Option::None: set valid false');
const keepRange = mutationSection(vecTransformPrefixCode, 'fn keep_range <.T: Copy>');
assertMutationOrder(keepRange, 'match copy_range &v src_from keep_len:',
    'Result::Ok out: vec_cleanup::free v Result::Ok out',
    'Result::Err e: Result::Err VecTransformError v e');
const tryClone = mutationSection(vecTransformPrefixCode, 'pub fn try_clone <.T: Copy>');
assertMutationOrder(tryClone, '%impure fn &Vec .T Result Vec .T StdErrorKind',
    'match copy_invariant v_buffer_ref:', 'VecCopyInvariant::Invalid _reason: Result::Err StdErrorKind::InvalidOperation',
    'VecCopyInvariant::Valid:', 'copy_range v 0 src_len');
assert.doesNotMatch(tryClone, /\bfree\b|\bpush\b|\bnew\b/);
for (const [name, sourceStart] of [['take_while', '0'], ['drop_while', 'drop_len']]) {
    const section = mutationSection(vecTransformPrefixCode, 'pub fn ' + name + ' <.T: Copy>');
    assertMutationOrder(section, '%impure fn Vec .T impure fn fn .T bool Result Vec .T VecTransformError .T',
        'match copy_invariant v_buffer_ref:',
        'VecCopyInvariant::Invalid _reason: Result::Err VecTransformError v StdErrorKind::InvalidOperation',
        'VecCopyInvariant::Valid:', 'prefix_len &v src_len p', 'keep_range v ' + sourceStart + ' keep_len');
    assert.doesNotMatch(section, rawAccess);
}
for (const [name, section, neutral] of [
    ['count', countSection, /VecCopyInvariant::Invalid\s+_reason:\s+0/],
    ['fold', foldSection, /VecCopyInvariant::Invalid\s+_reason:\s+acc/],
    ['reduce', reduceSection, /VecCopyInvariant::Invalid\s+_reason:\s+none(?:<\.T>)?/],
    ['find', findSection, /VecCopyInvariant::Invalid\s+_reason:\s+none(?:<\.T>)?/],
    ['any', anySection, /VecCopyInvariant::Invalid\s+_reason:\s+false/],
    ['all', allSection, /VecCopyInvariant::Invalid\s+_reason:\s+false/],
]) {
    assert.match(section, /copy_invariant\s+v_buffer/, `Vec.${name} must prove OwnedBuffer invariant before using len as a scan bound`);
    assert.match(section, neutral, `Vec.${name} must return a neutral non-success result for malformed OwnedBuffer metadata`);
    assert(
        section.search(/copy_invariant\s+v_buffer/) < section.search(/let\s+src_len\s+%i32/),
        `Vec.${name} must not read len as a scan bound before proving the Vec invariant`,
    );
}
for (const [name, code] of [
    ['sort_quick', codeByPath.get('stdlib/alloc/collections/vec/sort/quick.nepl')],
    ['sort_heap', codeByPath.get('stdlib/alloc/collections/vec/sort/heap.nepl')],
    ['sort_merge', sortMergeApiCode],
    ['sort_insertion', codeByPath.get('stdlib/alloc/collections/vec/sort/simple/insertion.nepl')],
    ['sort_gnome', codeByPath.get('stdlib/alloc/collections/vec/sort/simple/insertion.nepl')],
    ['sort_selection', codeByPath.get('stdlib/alloc/collections/vec/sort/simple/selection.nepl')],
    ['sort_bubble', codeByPath.get('stdlib/alloc/collections/vec/sort/simple/exchange.nepl')],
    ['sort_cocktail', codeByPath.get('stdlib/alloc/collections/vec/sort/simple/exchange.nepl')],
    ['sort_shell', codeByPath.get('stdlib/alloc/collections/vec/sort/simple/gap.nepl')],
    ['sort_comb', codeByPath.get('stdlib/alloc/collections/vec/sort/simple/gap.nepl')],
]) {
    const section = publicFunctionSection(code, name);
    const invariantIdx = section.search(/\bcopy_invariant\s+v\b/);
    const rawIdx = section.search(/\b(?:data_mem_view|load|store|alloc_region|sort_\w+_range_data)\b/);
    assert.notEqual(invariantIdx, -1, `${name} must prove Vec invariant before raw sort traversal`);
    assert.notEqual(rawIdx, -1, `${name} source-policy test must identify its raw traversal boundary`);
    assert(
        invariantIdx < rawIdx,
        `${name} must prove Vec invariant before deriving a raw data view, loading/storing elements, or allocating sort scratch space`,
    );
}
assert.doesNotMatch(privatePushSection, /\b(?:let\s+grown_cap\s+%i32\s+if\s+eq\s+v_cap\s+0\s+1\s+mul\s+v_cap\s+2|\bmul\s+v_cap\s+2\b)/, 'Vec.push must not compute unchecked cap*2 in the hot path');
assert.doesNotMatch(vecCode, /fn\s+vec_realloc_region_or_keep\s+<\.T[^>]*>[\s\S]*\brealloc_ptr\b/, 'Vec grow helper must not reimplement raw MemPtr realloc outside core/mem');
assert.doesNotMatch(privatePushSection, /\bdealloc_region\s+v_region\b|\bvec_realloc_region_or_free\b/, 'Vec.push must not consume and free the input Vec owner on grow failure');
assert.doesNotMatch(vecTransformFilterCode, /\bleft0_(?:cap|storage|data|region)\b/, 'Vec.partition must not reintroduce left0 storage field splitting for cleanup');
assert.match(countSection, /fn count <\.T: Copy> %fn &Vec \.T fn fn \.T bool i32/);
assert.match(foldSection, /fn fold <\.T: Copy,\.U> %fn &Vec \.T fn \.U fn fn \.U fn \.T \.U \.U/);
assert.match(reduceSection, /fn reduce <\.T: Copy> %fn &Vec \.T fn fn \.T fn \.T \.T Option \.T/);
assert.match(findSection, /fn find <\.T: Copy> %fn &Vec \.T fn fn \.T bool Option \.T/);
assert.match(anySection, /fn any <\.T: Copy> %fn &Vec \.T fn fn \.T bool bool/);
assert.match(allSection, /fn all <\.T: Copy> %fn &Vec \.T fn fn \.T bool bool/);
for (const [name, section, result] of [
    ['count', countRefSection, 'i32'],
    ['find_index', findIndexRefSection, 'Option i32'],
    ['any', anyRefSection, 'bool'],
    ['all', allRefSection, 'bool'],
]) {
    assert.ok(section.includes(`fn ${name} <.T> %fn &Vec .T fn fn &.T bool ${result}`));
    assert.match(section, /storage_invariant\s+v:[\s\S]*VecStorageInvariant::Invalid\s+_reason:[\s\S]*(?:false|0|none)[\s\S]*VecStorageInvariant::Valid:/, `Vec.${name} must check the storage before scanning`);
    assert.match(section, /borrow_at_predicate_or\s+v\s+i\s+p\s+false/, `Vec.${name} must borrow each element within its callback`);
    assert.doesNotMatch(section, /\b(?:VecCopyInvariant|copy_invariant|vec_get::get|load|data_mem_view)\b/, `Vec.${name} must not copy an element for a borrowed predicate`);
}
assert.match(mapSection, /fn\s+map\s+<\.T:\s*Copy,\s*\.U:\s*Copy>/, 'Vec.map must require Copy input and output elements until non-Copy element drop traversal exists');
assert.match(vecTransformFilterCode, /fn\s+filter\s+<\.T:\s*Copy>/, 'Vec.filter must require Copy elements for predicate scans and output copy');
assert.doesNotMatch(vecQueryAggregateCode + '\n' + vecQueryPredicateCode + '\n' + vecTransformCode, /\b(?:load|vec_\w+_read_at)\b[\s\S]{0,80}\b(?:p|f)\b|\b(?:p|f)\s+(?:load|vec_\w+_read_at)\b/, 'Vec callback-facing query/transform helpers must not pass raw-loaded elements directly to callbacks');
assert.doesNotMatch(vecTransformCode, /\bvec_\w+_write_at<\.[TU]>[\s\S]{0,80}\bvec_\w+_read_at<\.T>/, 'Vec transform helpers must not pipe raw-loaded elements directly into output storage');
for (const [name, section] of [
    ['count', countSection],
    ['fold', foldSection],
    ['reduce', reduceSection],
    ['find', findSection],
    ['any', anySection],
    ['all', allSection],
]) {
    assert.doesNotMatch(section, /field::get_ref\s+&v\s+"data"/, `Vec.${name} must not consume Vec just to read backing storage`);
}
assert.match(sortMergeRootCode, /pub\s+#import\s+"\.\/merge\/api"\s+as\s+\*/, 'sort/merge.nepl must re-export the public merge API');
assert.doesNotMatch(sortMergeRootCode, /pub\s+#import\s+"\.\/merge\/(?:buffer|range)"\s+as\s+\*/, 'sort/merge.nepl must not re-export raw merge buffer/range helpers');
assert.doesNotMatch(sortMergeRootCode, /\b(?:fn|struct|enum|trait)\s+\w+\b/, 'sort/merge.nepl must be a pure facade without implementation bodies');
assert.doesNotMatch(codeByPath.get('stdlib/alloc/collections/vec/sort.nepl'), /\bMemPtr\b|sort_i32|sort_slice_quick|sort_quick_range_data|sort_heap_sift_down_data|sort_merge_range_data|sort_buf_/, 'canonical sort facade must not expose raw MemPtr helper names');
for (const relPath of [
    'stdlib/alloc/collections/vec/sort/merge/buffer.nepl',
    'stdlib/alloc/collections/vec/sort/merge/buffer.n.md',
    'stdlib/alloc/collections/vec/sort/merge/range.nepl',
    'stdlib/alloc/collections/vec/sort/merge/range.n.md',
]) {
    assert.equal(fs.existsSync(path.join(repoRoot, relPath)), false, `${relPath} must not remain as a directly importable raw merge helper`);
}
assert.match(sortMergeApiCode, /fn\s+sort_merge_buffer_get\s+<\.T:\s*Copy>/, 'sort/merge/api.nepl must own private Copy-only scratch buffer loads');
assert.match(sortMergeApiCode, /fn\s+sort_merge_buffer_set\s+<\.T:\s*Copy>\s+%impure fn MemPtr \.T impure fn i32 impure fn \.T unit/, 'sort/merge/api.nepl must own private Copy-only scratch buffer stores as an impure write');
for (const name of ['sort_merge_buffer_get', 'sort_merge_buffer_set', 'sort_merge_range_data']) {
    assert.doesNotMatch(sortMergeApiCode, new RegExp(`\\bpub\\s+fn\\s+${name}\\b`), `${name} must remain private to merge/api.nepl`);
}
assert.doesNotMatch(sortFamilyCode, /fn\s+sort_\w+\s+<\.T>\s+%/, 'Vec sort raw load/store helpers must not be unconstrained over T');
assert.doesNotMatch(sortFamilyCode, /fn\s+sort_\w+\s+<\.T:\s*Ord>\s+%/, 'Vec sort algorithms must require Ord&Copy until non-Copy move/drop-aware sorting exists');
assert.doesNotMatch(sortFamilyCode, /\bfn\s+sort_i32\b/, 'Vec sort must not expose the raw sort_i32 adapter through any sort module');
for (const name of ['sort_get_unchecked', 'sort_set_unchecked', 'sort_get_unchecked_data', 'sort_set_unchecked_data', 'sort_swap_data', 'sort_swap', 'sort_slice_quick']) {
    assert.doesNotMatch(sortFamilyCode, new RegExp(`\\b(?:pub\\s+)?fn\\s+${name}\\b`), `${name} must not reappear as a shared/direct-importable raw sort helper`);
}
for (const name of ['sort_quick_get_data', 'sort_quick_set_data', 'sort_quick_swap_data', 'sort_quick_partition_data', 'sort_quick_range_data', 'sort_heap_get_data', 'sort_heap_set_data', 'sort_heap_swap_data', 'sort_heap_sift_down_data']) {
    assert.doesNotMatch(sortFamilyCode, new RegExp(`\\bpub\\s+fn\\s+${name}\\b`), `${name} must remain private to the owning sort implementation file`);
}
const ptr = 'MemPtr .T';
for (const [name, params, result] of [
    ['sort_quick_set_data', [ptr, 'i32', '.T'], 'unit'],
    ['sort_quick_swap_data', [ptr, 'i32', 'i32'], 'unit'],
    ['sort_quick_range_data', [ptr, 'i32', 'i32'], 'unit'],
    ['sort_heap_set_data', [ptr, 'i32', '.T'], 'unit'],
    ['sort_heap_swap_data', [ptr, 'i32', 'i32'], 'unit'],
    ['sort_heap_sift_down_data', [ptr, 'i32', 'i32'], 'unit'],
    ['sort_merge_buffer_set', [ptr, 'i32', '.T'], 'unit'],
    ['sort_merge_range_data', [ptr, ptr, 'i32', 'i32'], 'unit'],
    ...['sort', 'sort_quick', 'sort_heap', 'sort_merge', 'sort_bubble', 'sort_cocktail', 'sort_shell',
        'sort_comb', 'sort_insertion', 'sort_gnome', 'sort_selection']
        .map(name => [name, ['&Vec .T'], 'Result unit StdErrorKind']),
]) {
    const signature = fnTypePattern(params, result, { effect: 'impure' });
    assert.match(sortFamilyCode, new RegExp(`fn\\s+${name}\\s+[^\\n]*${signature}`), `${name} must carry an impure effect signature`);
}
for (const name of ['sort_quick', 'sort_heap', 'sort_merge']) {
    const sections = sortFamilyCode.split(/(?=^(?:pub )?fn )/m).filter(section => section.startsWith(`pub fn ${name} `));
    const borrowed = sections.find(section => section.includes('%impure fn &Vec .T Result unit StdErrorKind'));
    const owned = sections.find(section => section.includes('%impure fn Vec .T Result Vec .T VecSortError .T'));
    assert.ok(borrowed && owned, `${name} must provide both overloads`);
    for (const invalid of ['VecCopyInvariant', 'VecDataView']) {
        assert.match(borrowed, new RegExp(`${invalid}::Invalid\\s+_reason:\\s+Result::Err\\s+StdErrorKind::InvalidOperation`));
    }
    assert.match(owned, new RegExp(`match\\s+${name}\\s+&v:\\s+Result::Ok _:\\s+Result::Ok v\\s+Result::Err kind:\\s+Result::Err VecSortError v kind`),
        `${name} must return the original Vec and preserve the cause of failure`);
}
assert.match(sortMergeApiCode, /fn\s+sort_merge_range_data\s+<\.T:\s+Ord&Copy>[\s\S]*sort_merge_buffer_set\b[\s\S]*sort_merge_buffer_get\b/, 'merge must use private scratch accessors');
assert.match(sortMergeApiCode, /match %Result RegionToken \.T str alloc_region n:\s+Result::Err _e:\s+Result::Err StdErrorKind::OutOfMemory[\s\S]*let buf %MemPtr \.T region_ptr &buf_region[\s\S]*match dealloc_region buf_region:\s+Result::Ok _:\s+Result::Ok unit\s+Result::Err _:\s+Result::Err StdErrorKind::InvalidOperation/, 'sort_merge must report allocation and cleanup failure without losing the owner');
assert.doesNotMatch(sortMergeApiCode, /#intrinsic\s+"unreachable"/, 'sort/merge/api.nepl must not use unreachable for scratch cleanup');

console.log('vec unsafe unwrap regression passed');

function unexpectedUnreachableLines(code) {
    const lines = code.split(/\r?\n/);
    const unexpected = [];
    for (let i = 0; i < lines.length; i += 1) {
        if (!/#intrinsic\s+"unreachable"/.test(lines[i])) continue;
        const window = lines.slice(Math.max(0, i - 5), i + 1).join('\n');
        if (/\bmatch\s+dealloc_(?:ptr|region)<[^>]+>\s+[^\n]+:[\s\S]*\bResult::Err\s+_\w*:/.test(window)) continue;
        unexpected.push(`${i + 1}: ${lines[i].trim()}`);
    }
    return unexpected;
}
