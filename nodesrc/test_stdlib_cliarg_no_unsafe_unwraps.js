#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { legacyTypeSyntaxView, stripNeplComments } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const relPath = 'stdlib/std/env/cliarg.nepl';
const rawRelPath = 'stdlib/std/env/cliarg/raw.nepl';
const cstrRelPath = 'stdlib/std/env/cliarg/cstr.nepl';
const src = fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
const rawSrc = fs.readFileSync(path.join(repoRoot, rawRelPath), 'utf8');
const cstrSrc = fs.readFileSync(path.join(repoRoot, cstrRelPath), 'utf8');

const code = legacyTypeSyntaxView(src);
const rawCode = legacyTypeSyntaxView(rawSrc);
const rawImplementation = stripNeplComments(rawSrc);
const cstrCode = legacyTypeSyntaxView(cstrSrc);
const cstrDoc = cstrSrc
    .split(/\r?\n/)
    .filter((line) => /^\s*\/\/:/.test(line))
    .join('\n');
const allCode = `${code}\n${rawCode}\n${cstrCode}`;

const forbidden = [
    /\bunwrap\b/,
    /\bunwrap_ok\b/,
    /\bunwrap_err\b/,
    /\buwok\b/,
    /\buwerr\b/,
    /#intrinsic\s+"unreachable"/,
];

for (const pattern of forbidden) {
    assert.doesNotMatch(allCode, pattern, `${relPath} must not use unsafe unwrap helpers in implementation code`);
}

assert.match(code, /#import\s+"std\/env\/cliarg\/raw"\s+as\s+cli_raw\b/, 'cliarg root must import the raw argv boundary only through a qualified namespace');
assert.doesNotMatch(code, /#import\s+"std\/env\/cliarg\/cstr"/, 'cliarg root facade must not import or re-export the C string conversion boundary directly');
assert.match(rawCode, /#import\s+"std\/env\/cliarg\/cstr"\s+as\s+cstr\b/, 'cliarg raw boundary must explicitly own the C string conversion dependency');
assert.doesNotMatch(code, /#import\s+"core\/mem\/(?:raw|internal)"/, 'cliarg root facade must not import raw memory or raw address conversion modules directly');
for (const pattern of [
    /\bmem_ptr_addr\b/,
    /\bmem_ptr_wrap\b/,
    /\bstore(?:_i32)?\b/,
    /\bload(?:_i32)?\b/,
    /\bargs_get\b/,
    /\bcli_zero_i32_slots_result\b/,
    /\bcli_zero_u8_buffer_result\b/,
]) {
    assert.doesNotMatch(code, pattern, 'cliarg root facade must not perform argv raw scratch operations directly');
}
for (const pattern of [
    /\bfn\s+cli_load_u8_result\b/,
    /\bfn\s+cli_args_sizes_result\b/,
    /\bfn\s+cliarg_count_result\b/,
    /\bfn\s+cliarg_get_checked\b/,
    /\bfn\s+args_get\b/,
]) {
    assert.doesNotMatch(code, pattern, 'cliarg root must not keep raw argv boundary implementation bodies');
    assert.match(rawCode, pattern, 'cliarg raw module must own raw argv boundary implementation bodies');
}
for (const pattern of [
    /\bfn\s+cstr_len_bounded_result\b/,
    /\bfn\s+cstr_to_str_bounded_result\b/,
]) {
    assert.doesNotMatch(code, pattern, 'cliarg root must not keep C string implementation bodies');
    assert.match(cstrCode, pattern, 'cliarg cstr module must own C string implementation bodies');
}

assert.match(rawCode, /fn\s+cli_load_u8_result\s+<\(MemPtr<u8>,i32\)->Result<i32,i32>>\s+\(base,\s*off\):[\s\S]*Option::None:[\s\S]*Result::Err\s+1/, 'cliarg must map invalid byte loads to shim errno 1');
assert.doesNotMatch(cstrCode, /\bpub\s+fn\s+(?:cstr_len_result|cstr_len|cstr_to_str)\s+</, 'cliarg cstr module must not expose unbounded C string readers');
assert.match(cstrCode, new RegExp(String.raw`fn\s+cstr_len_bounded_result\s+<\(MemPtr<u8>,i32\)\*>Result<i32,str>>\s+\(p,\s*max_len\):[\s\S]*le\s+max_len\s+0[\s\S]*let\s+mut\s+([A-Za-z_][A-Za-z0-9_]*)\s+<i32>\s+1[\s\S]*while\s+and\s+and\s+and\s+eq\s+done\s+0\s+eq\s+\1\s+1\s+ge\s+i\s+0\s+lt\s+i\s+max_len[\s\S]*Option::None:[\s\S]*set\s+\1\s+0[\s\S]*eq\s+\1\s+0[\s\S]*Result::Err\s+"cliarg\.cstr_len invalid pointer"[\s\S]*Result::Err\s+"cliarg\.cstr_len missing nul terminator"`), 'bounded cstr length must prove 0 <= i < max_len and reject invalid pointers or missing NUL before reading beyond the caller extent');
assert.match(cstrCode, new RegExp(String.raw`fn\s+cstr_to_str_bounded_result\s+<\(MemPtr<u8>,i32\)\*>Result<str,str>>\s+\(p,\s*max_len\):[\s\S]*cstr_len_bounded_result\s+p\s+max_len[\s\S]*Result::Ok\s+([A-Za-z_][A-Za-z0-9_]*):[\s\S]*string_from_utf8_mem_result\s+p\s+\1`), 'bounded cstr conversion must preserve the caller extent and validate UTF-8 before str construction');
assert.doesNotMatch(cstrCode, /\bstring_from_mem_unchecked_result\b/, 'cliarg cstr conversion must not construct str from external bytes without UTF-8 validation');
assert.match(cstrDoc, /string_data_ptr\s+"nep\\0"/, 'cstr doctests must use safe string literal data pointers for NUL-terminated examples');
assert.doesNotMatch(cstrDoc, /\b(?:alloc_region|dealloc_region|store(?:_u8)?|mem_ptr_add|unwrap_ok)\b/, 'cstr doctests must not write raw memory from ordinary doctest source');
assert.doesNotMatch(allCode, /\bfn\s+cli_i32_ptr\b/, 'cliarg must not reintroduce MemPtr<i32> out-pointer projections across WASI boundaries');
assert.match(rawCode, /\b(?:store_i32|load_i32|store_u8|load_u8|mem_ptr_addr)\b/, 'cliarg raw argv implementation must carry source-level raw memory evidence');
assert.match(cstrCode, /\bmatch\s+load\s+mem_ptr_add\s+p\s+i:/, 'cliarg cstr conversion must carry source-level checked byte-load evidence');
assert.doesNotMatch(rawCode, /\bpub\s+struct\s+CliArgSizes\b/, 'cliarg raw argv metadata struct must remain private to the raw boundary');
for (const pattern of [
    /\bpub\s+fn\s+cli_args_sizes_result\b/,
    /\bpub\s+fn\s+cli_zero_u8_buffer_result\b/,
    /\bpub\s+fn\s+cli_zero_i32_slots_result\b/,
    /\bpub\s+fn\s+cli_load_u8_result\b/,
    /\bpub\s+fn\s+__cli_copy_to_cstr\b/,
    /\bpub\s+fn\s+__cli_open_cmdline\b/,
    /\bpub\s+fn\s+__cli_read_cmdline\b/,
    /\bpub\s+fn\s+args_sizes_get\b/,
    /\bpub\s+fn\s+args_get\b/,
]) {
    assert.doesNotMatch(rawCode, pattern, 'cliarg raw module must not expose implementation-only raw MemPtr or LLVM shim helpers');
}
assert.match(rawCode, /fn\s+cli_args_sizes_result\s+<\(MemPtr<u8>\)\*>Result<CliArgSizes,i32>>\s+\(meta\):[\s\S]*store_i32\s+meta_raw\s+0[\s\S]*store_i32\s+add\s+meta_raw\s+4\s+0[\s\S]*args_sizes_get\s+meta_raw\s+add\s+meta_raw\s+4[\s\S]*load_i32\s+meta_raw[\s\S]*load_i32\s+add\s+meta_raw\s+4/, 'cliarg sizes must initialize and read WASI out pointers in one raw-address boundary');
assert.match(rawCode, /fn\s+cliarg_get_checked\s+<\(i32\)\*>Option<str>>\s+\(idx\):[\s\S]*cli_args_sizes_result\s+meta[\s\S]*cli_zero_i32_slots_result\s+argv\s+argv_size[\s\S]*cli_zero_u8_buffer_result\s+argv_buf\s+buf_size[\s\S]*store_i32\s+arg_slot_raw\s+0[\s\S]*args_get\s+argv_raw\s+argv_buf_raw[\s\S]*load_i32\s+arg_slot_raw/, 'cliarg_get_checked must initialize argv scratch and read arg slots in one raw-address boundary');
assert.match(rawCode, /let\s+arg_offset\s+<i32>\s+sub\s+arg_ptr\s+argv_buf_raw[\s\S]*or\s+lt\s+arg_offset\s+0\s+ge\s+arg_offset\s+buf_size[\s\S]*let\s+arg_max_len\s+<i32>\s+sub\s+buf_size\s+arg_offset[\s\S]*cstr::cstr_to_str_bounded_result\s+mem_ptr_wrap\s+arg_ptr\s+arg_max_len/, 'cliarg_get_checked must pass the remaining argv byte-buffer extent to C string conversion');
assert.match(rawImplementation, /fn\s+cliarg_count_result\b[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+8[\s\S]*\blet\s+meta\s+%MemPtr\s+u8\s+region_ptr\s+&meta_region[\s\S]*\bmatch\s+dealloc_region\s+meta_region/, 'cliarg_count_result must own argc metadata scratch through RegionToken');
assert.match(rawImplementation, /fn\s+cliarg_get_checked\b[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+8[\s\S]*\blet\s+meta\s+%MemPtr\s+u8\s+region_ptr\s+&meta_region[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+argv_size[\s\S]*\blet\s+argv\s+%MemPtr\s+u8\s+region_ptr\s+&argv_region[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+buf_size[\s\S]*\blet\s+argv_buf\s+%MemPtr\s+u8\s+region_ptr\s+&argv_buf_region[\s\S]*\bmatch\s+dealloc_region\s+argv_buf_region[\s\S]*\bmatch\s+dealloc_region\s+argv_region[\s\S]*\bmatch\s+dealloc_region\s+meta_region/, 'cliarg_get_checked must own argv metadata and byte buffers through RegionToken');
assert.match(rawImplementation, /fn\s+__cli_copy_to_cstr\s+%impure\s+fn\s+str\s+Result\s+RegionToken\s+u8\s+i32\b[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+size[\s\S]*\blet\s+dst\s+%MemPtr\s+u8\s+region_ptr\s+&dst_region[\s\S]*Result::Ok\s+dst_region[\s\S]*\blet\s+cpath\s+%MemPtr\s+u8\s+region_ptr\s+&cpath_region[\s\S]*\bmatch\s+dealloc_region\s+cpath_region/, 'LLVM cliarg cmdline C string scratch must be owned through RegionToken');
assert.match(rawImplementation, /fn\s+args_sizes_get\b[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+cap[\s\S]*\blet\s+tmp\s+%MemPtr\s+u8\s+region_ptr\s+&tmp_region[\s\S]*\bmatch\s+dealloc_region\s+tmp_region/, 'LLVM args_sizes_get temporary cmdline buffer must be owned through RegionToken');
assert.match(rawImplementation, /fn\s+args_get\b[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+cap[\s\S]*\blet\s+tmp\s+%MemPtr\s+u8\s+region_ptr\s+&tmp_region[\s\S]*\bmatch\s+dealloc_region\s+tmp_region/, 'LLVM args_get temporary cmdline buffer must be owned through RegionToken');
assert.doesNotMatch(rawCode, /#import\s+"core\/mem\/pointer\/alloc"\s+as\s+\*/, 'cliarg raw boundary must not import low-level MemPtr owner allocation wrappers');
assert.doesNotMatch(rawCode, /\b(?:alloc_ptr|realloc_ptr|dealloc_ptr)\b/, 'cliarg raw boundary must not use MemPtr as an argv scratch free-obligation owner');
assert.match(code, /fn\s+cliarg_count\s+<\(\)\*>i32>\s+\(\):[\s\S]*cli_raw::cliarg_count_result/, 'cliarg_count must delegate to the raw argv boundary helper');
assert.match(code, /fn\s+cliarg_get\s+<\(i32\)\*>Option<str>>\s+\(idx\):[\s\S]*cli_raw::cliarg_get_checked\s+idx/, 'cliarg_get must delegate argv scratch handling to the raw boundary helper');

console.log('stdlib cliarg unsafe unwrap regression passed');
