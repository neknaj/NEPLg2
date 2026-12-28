#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');

function functionBlock(file, name, signature = '') {
    const src = fs.readFileSync(path.join(repoRoot, file), 'utf8');
    const lines = src.split(/\r?\n/);
    const header = `fn ${name} ${signature}`;
    const start = lines.findIndex((line) =>
        line.startsWith(header) || line.startsWith(`pub ${header}`)
    );
    assert.notEqual(start, -1, `${header} not found in ${file}`);

    const topLevelDef = /^(?:pub\s+)?(?:fn|struct|enum)\s+/;
    let end = lines.length;
    for (let i = start + 1; i < lines.length; i += 1) {
        if (topLevelDef.test(lines[i])) {
            end = i;
            break;
        }
    }
    return lines.slice(start, end).join('\n');
}

function assertLiteralMatch({ file, name, scrutinee, literals }) {
    const block = functionBlock(file, name);
    assert.match(block, new RegExp(`\\bmatch\\s+${scrutinee}:`), `${name} must dispatch with match`);
    assert.doesNotMatch(block, /^\s+if:\s*$/m, `${name} must not regress to an if decision tree`);
    for (const literal of literals) {
        const escaped = String(literal).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
        assert.match(block, new RegExp(`^\\s*${escaped}:\\s*$`, 'm'), `${name} is missing literal arm ${literal}`);
    }
    assert.match(block, /^\s*_:\s*$/m, `${name} must keep an explicit wildcard/default arm`);
}

function assertHasLiteralMatch({ file, name, scrutinee, literals }) {
    const block = functionBlock(file, name);
    assert.match(block, new RegExp(`\\bmatch\\s+${scrutinee}:`), `${name} must dispatch with match`);
    for (const literal of literals) {
        const escaped = String(literal).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
        assert.match(block, new RegExp(`^\\s*${escaped}:\\s*$`, 'm'), `${name} is missing literal arm ${literal}`);
    }
    assert.match(block, /^\s*_:\s*$/m, `${name} must keep an explicit wildcard/default arm`);
}

function assertScalarKeyMatch({ file, name, signature, scrutinee, literals }) {
    const block = functionBlock(file, name, signature);
    assert.match(block, scrutinee, `${name} must dispatch through a scalar match key`);
    assert.doesNotMatch(block, /^\s+if:\s*$/m, `${name} must not regress to an if decision tree`);
    for (const literal of literals) {
        assert.match(block, new RegExp(`^\\s*${literal}:\\s*$`, 'm'), `${name} is missing key arm ${literal}`);
    }
    assert.match(block, /^\s*_:\s*$/m, `${name} must keep an explicit wildcard/default arm`);
}

assertLiteralMatch({
    file: 'stdlib/alloc/encoding/json/escape.nepl',
    name: 'replacement',
    scrutinee: 'ch',
    literals: ["'\\\\'", "'\"'", "'\\n'", "'\\r'", "'\\t'", "'\\b'", "'\\f'"],
});

assertLiteralMatch({
    file: 'stdlib/nm/html_escape.nepl',
    name: 'replacement',
    scrutinee: 'ch',
    literals: ["'&'", "'<'", "'>'", "'\"'", "'\\''"],
});

assertLiteralMatch({
    file: 'stdlib/nm/html_heading.nepl',
    name: 'html_heading_kind',
    scrutinee: 'level',
    literals: [1, 2, 3, 4, 5],
});

assertLiteralMatch({
    file: 'stdlib/core/str.nepl',
    name: 'is_ascii_space',
    scrutinee: 'byte',
    literals: ["' '", "'\\t'", "'\\n'", "'\\r'"],
});

assertLiteralMatch({
    file: 'stdlib/std/streamio/scanner/cursor.nepl',
    name: 'stream_scanner_is_leading_skip_byte',
    scrutinee: 'byte',
    literals: ["'\\0'", "' '", "'\\n'", "'\\r'", "'\\t'"],
});

assertLiteralMatch({
    file: 'stdlib/std/streamio/scanner/cursor.nepl',
    name: 'stream_scanner_is_token_separator',
    scrutinee: 'byte',
    literals: ["' '", "'\\n'", "'\\r'", "'\\t'"],
});

assertLiteralMatch({
    file: 'stdlib/std/streamio/scanner/cursor.nepl',
    name: 'stream_scanner_is_exponent_marker',
    scrutinee: 'byte',
    literals: ["'e'", "'E'"],
});

assertHasLiteralMatch({
    file: 'stdlib/neplg2/core/infra/text.nepl',
    name: 'source_text_trim_line_end',
    scrutinee: 'last',
    literals: ["'\\n'", "'\\r'"],
});

assertLiteralMatch({
    file: 'stdlib/neplg2/core/syntax/lexer/keyword.nepl',
    name: 'lex_keyword_kind',
    scrutinee: 'sub end start',
    literals: [2, 3, 4, 5, 6, 8],
});

assertLiteralMatch({
    file: 'stdlib/neplg2/core/syntax/lexer/keyword.nepl',
    name: 'lex_keyword_kind',
    scrutinee: 'lex_byte_or_end source start',
    literals: ["'d'", "'f'", "'i'", "'l'", "'m'", "'p'", "'s'", "'c'", "'e'", "'t'", "'u'", "'v'", "'T'", "'b'", "'w'"],
});

assertLiteralMatch({
    file: 'stdlib/neplg2/core/syntax/lexer/keyword.nepl',
    name: 'lex_keyword_kind',
    scrutinee: 'lex_byte_or_end source add start 1',
    literals: ["'l'", "'n'", "'h'", "'r'", "'a'"],
});

assertScalarKeyMatch({
    file: 'stdlib/neplg2/cli/args/classify.nepl',
    name: 'selfhost_cli_arg_kind',
    scrutinee: /\bmatch\s+selfhost_cli_string_match_key\s+arg:/,
    literals: [
        1105069866, 236190827, 1825648204, 1059669684, 829133248,
        1018434800, 1600605192, 559754234, 1262805978, 1216879227,
        1726806915, 296239959, 390736299, 163286432, 1353831004,
    ],
});

assertScalarKeyMatch({
    file: 'stdlib/neplg2/cli/args/classify.nepl',
    name: 'parse',
    signature: '%fn str Result SelfhostCliTarget SelfhostCliErrorKind ',
    scrutinee: /\bmatch\s+selfhost_cli_string_match_key\s+value:/,
    literals: [1210069335, 495192238, 53171433, 1580422520, 37322532, 343592226],
});

assertScalarKeyMatch({
    file: 'stdlib/neplg2/cli/args/classify.nepl',
    name: 'parse',
    signature: '%fn str Result SelfhostCliEmit SelfhostCliErrorKind ',
    scrutinee: /\bmatch\s+selfhost_cli_string_match_key\s+value:/,
    literals: [1210069335, 139754043, 149843404, 343592226, 1495051790, 688645933],
});

assertScalarKeyMatch({
    file: 'stdlib/neplg2/cli/args/classify.nepl',
    name: 'parse',
    signature: '%fn str Result SelfhostCliProfile SelfhostCliErrorKind ',
    scrutinee: /\bmatch\s+selfhost_cli_string_match_key\s+value:/,
    literals: [97528863, 322158401],
});

console.log('stdlib match decision tree regression passed');
