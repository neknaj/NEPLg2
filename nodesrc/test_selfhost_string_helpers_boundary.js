#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { readTokenSource } = require('./selfhost_token_sources');

const repoRoot = path.resolve(__dirname, '..');

function read(rel) {
    return fs.readFileSync(path.join(repoRoot, rel), 'utf8');
}

const stringSrc = read('stdlib/alloc/string.nepl');
const stringSearchSrc = fs.readFileSync(path.join(repoRoot, 'stdlib/core/str.nepl'), 'utf8');
assert.match(stringSearchSrc, /\bpub\s+fn\s+starts_with_at\s+%fn\s+str\s+fn\s+i32\s+fn\s+str\s+bool\b/);
const tokenSrc = readTokenSource(repoRoot);
const keywordSrc = read('stdlib/neplg2/core/syntax/lexer/keyword.nepl');
const lexerSrc = [
    'stdlib/neplg2/core/syntax/lexer.nepl',
    'stdlib/neplg2/core/syntax/lexer/indent.nepl',
    'stdlib/neplg2/core/syntax/lexer/directive.nepl',
    'stdlib/neplg2/core/syntax/lexer/tokenize.nepl',
].map(read).join('\n');
const importSpecSrc = read('stdlib/neplg2/core/module/import_spec.nepl');
const moduleGraphSrc = read('stdlib/neplg2/core/module/graph.nepl');
const stdlibMapSrc = read('stdlib/neplg2/core/module/stdlib_map.nepl');

assert.match(
    stringSrc,
    /pub\s+#import\s+"core\/str"\s+as\s+\*/,
    'alloc/string.nepl must re-export core/str for offset-based scanners',
);

assert.doesNotMatch(
    lexerSrc,
    /\blet\s+ok_hash\b|\blet\s+ok_i\b|\blet\s+ok_n2\b/,
    'lexer must not hand-roll #indent byte comparisons',
);

assert.match(
    lexerSrc,
    /starts_with_at\s+source\s+start\s+directive/,
    'lex_starts_with_indent_directive must use starts_with_at',
);

assert.match(
    lexerSrc,
    /fn\s+lex_directive_kind_if_prefix[\s\S]*starts_with_at\s+source\s+start\s+word/,
    'lexer directive prefix helper must use starts_with_at',
);

assert.match(
    lexerSrc,
    /fn\s+lex_directive_kind_if_bucket[\s\S]*lex_directive_kind_if_prefix\s+source\s+start\s+"#if\[target="/,
    'lexer must classify #if[target= through the directive prefix helper',
);

assert.match(
    lexerSrc,
    /fn\s+lex_directive_kind_if_bucket[\s\S]*lex_directive_kind_if_prefix\s+source\s+start\s+"#if\[profile="/,
    'lexer must classify #if[profile= through the directive prefix helper',
);

assert.doesNotMatch(
    lexerSrc,
    /string::str_eq_at/,
    'self-host lexer must not call internal-style str_eq_at directly',
);

assert.match(
    tokenSrc,
    /struct\s+SelfhostToken:[\s\S]*kind\s+%TokenKind\b[\s\S]*span\s+%SelfhostSourceSpan\b/,
    'SelfhostToken must keep only copyable token identity and source span',
);

assert.doesNotMatch(
    tokenSrc,
    /struct\s+SelfhostToken:[\s\S]*\n\s+lexeme\s+%str\b/,
    'SelfhostToken must not store owned lexeme strings in Vec<SelfhostToken>',
);

assert.match(
    tokenSrc,
    /fn\s+selfhost_token_lexeme\s+%fn\s+str\s+fn\s+SelfhostToken\s+str\b[\s\S]*string_slice::str_slice\s+source\s+field::get\s+span\s+"start"\s+field::get\s+span\s+"end"/,
    'token lexeme extraction must slice from source text at the owner boundary',
);

assert.match(
    keywordSrc,
    /\bstring::range_eq\s+source\s+start\s+end\s+word\b/,
    'keyword recognition must compare the complete source range',
);

assert.doesNotMatch(
    keywordSrc,
    /\b(?:str_slice|lex_consume_temp_str)\b|#import\s+"alloc\/string/,
    'keyword recognition must not allocate temporary lexemes',
);

assert.match(
    keywordSrc,
    /\bselfhost_token_new\s+kind\s+file_id\s+start\s+end\b/,
    'identifier tokens must store only their kind and source range',
);

assert.match(
    lexerSrc,
    /\bdrop_last\s+stack\b/,
    'dedentation must use the public Vec owner API',
);

assert.doesNotMatch(
    lexerSrc,
    /\b(?:field::get|get)\s+stack\s+"data"/,
    'dedentation must not depend on the transitional Vec.data storage field',
);

assert.doesNotMatch(
    lexerSrc,
    /Vec(?:<i32>|\s+i32)?\s+sub\s+stack_len\s+1\s+stack_cap\s+stack_data/,
    'dedentation must not use the obsolete four-field Vec constructor',
);

assert.match(
    importSpecSrc,
    /starts_with_at\s+s\s+idx\s+"as"/,
    'import spec parser must use starts_with_at for the as keyword',
);

assert.match(
    importSpecSrc,
    /struct\s+SelfhostImportSpec:[\s\S]*item_index\s+%i32\b[\s\S]*path_start\s+%i32\b[\s\S]*path_end\s+%i32\b[\s\S]*alias_start\s+%i32\b[\s\S]*alias_end\s+%i32\b/,
    'SelfhostImportSpec must store copy-only lexeme ranges instead of owned path/alias strings',
);

assert.doesNotMatch(
    importSpecSrc,
    /struct\s+SelfhostImportSpec:[\s\S]*\n\s+(path|alias)\s+%str\b/,
    'SelfhostImportSpec must not store owned str fields in Vec<SelfhostImportSpec>',
);

assert.match(
    importSpecSrc,
    /fn\s+selfhost_import_spec_path\s+%fn\s+str\s+fn\s+SelfhostImportSpec\s+Result str SelfhostDiagnostic\b[\s\S]*selfhost_import_text\s+lexeme\s+spec\.path_start\s+spec\.path_end/,
    'import spec path extraction must slice from the source lexeme at the owner boundary',
);

assert.match(
    importSpecSrc,
    /fn\s+selfhost_import_spec_alias\s+%fn\s+str\s+fn\s+SelfhostImportSpec\s+Result str SelfhostDiagnostic\b[\s\S]*selfhost_import_text\s+lexeme\s+spec\.alias_start\s+spec\.alias_end/,
    'import spec alias extraction must slice from the source lexeme at the owner boundary',
);

assert.match(
    moduleGraphSrc,
    /#import\s+"neplg2\/core\/module\/import_scan"\s+as\s+\*/,
    'module graph must consume the lightweight source import scanner',
);

assert.match(
    moduleGraphSrc,
    /selfhost_scan_module_imports_with_file_id\s+file\.source\s+file\.file_id/,
    'module graph must scan source imports directly instead of parsing a full module AST',
);

assert.match(
    moduleGraphSrc,
    /fn\s+selfhost_module_graph_visit_import_records\s+%impure\s+fn\s+&SelfhostVirtualFileSystem\s+impure\s+fn\s+str\s+impure\s+fn\s+&Vec\s+SelfhostImportRecord\b/,
    'module graph import traversal must use source-scanned import records',
);

assert.doesNotMatch(
    moduleGraphSrc,
    /SelfhostModuleAst|SelfhostImportSpec|selfhost_module_graph_visit_imports|selfhost_module_graph_extract_imports|selfhost_module_graph_import_item/,
    'module graph must not retain the obsolete AST/import-spec traversal path',
);

assert.match(
    stdlibMapSrc,
    /fn\s+selfhost_module_path_resolve_import\s+%impure\s+fn\s+&SelfhostModulePathMap\s+impure\s+fn\s+str\s+impure\s+fn\s+str\s+impure\s+fn\s+SelfhostImportSpec\b/,
    'stdlib path map import-spec resolver must receive the source lexeme for range-only specs',
);

console.log('selfhost string helper boundary regression passed');
