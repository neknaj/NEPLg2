#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {
    stripNeplComments,
    fnSignaturePattern,
    structFieldPattern,
} = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const facadeRelPath = 'stdlib/std/streamio.nepl';
const scannerRelPath = 'stdlib/std/streamio/scanner.nepl';
const scannerCursorRelPath = 'stdlib/std/streamio/scanner/cursor.nepl';
const scannerErrorRelPath = 'stdlib/std/streamio/scanner/error.nepl';
const scannerNumberRelPath = 'stdlib/std/streamio/scanner/number.nepl';
const scannerNumberIntRelPath = 'stdlib/std/streamio/scanner/number/int.nepl';
const scannerNumberFloatRelPath = 'stdlib/std/streamio/scanner/number/float.nepl';
const scannerStateRelPath = 'stdlib/std/streamio/scanner/state.nepl';
const facade = fs.readFileSync(path.join(repoRoot, facadeRelPath), 'utf8');
const src = fs.readFileSync(path.join(repoRoot, scannerRelPath), 'utf8');
const cursorSrc = fs.readFileSync(path.join(repoRoot, scannerCursorRelPath), 'utf8');
const errorSrc = fs.readFileSync(path.join(repoRoot, scannerErrorRelPath), 'utf8');
const numberSrc = fs.readFileSync(path.join(repoRoot, scannerNumberRelPath), 'utf8');
const numberIntSrc = fs.readFileSync(path.join(repoRoot, scannerNumberIntRelPath), 'utf8');
const numberFloatSrc = fs.readFileSync(path.join(repoRoot, scannerNumberFloatRelPath), 'utf8');
const stateSrc = fs.readFileSync(path.join(repoRoot, scannerStateRelPath), 'utf8');

const code = stripNeplComments(src);
const stateCode = stripNeplComments(stateSrc);
const cursorCode = stripNeplComments(cursorSrc);
const errorCode = stripNeplComments(errorSrc);
const numberCode = stripNeplComments(numberSrc);
const numberIntCode = stripNeplComments(numberIntSrc);
const numberFloatCode = stripNeplComments(numberFloatSrc);
const facadeCode = stripNeplComments(facade);
const scannerImplementationCode = `${cursorCode}\n${errorCode}\n${code}\n${numberCode}\n${numberIntCode}\n${numberFloatCode}`;

assert.match(
    facadeCode,
    /pub\s+#import\s+"\.\/streamio\/scanner"\s+as\s+\*/,
    'std/streamio.nepl must re-export the scanner submodule',
);

assert.match(
    code,
    /#import\s+"std\/streamio\/scanner\/state"\s+as\s+\*/,
    'std/streamio/scanner.nepl must import the scanner state boundary module',
);
assert.match(
    code,
    /#import\s+"std\/streamio\/scanner\/cursor"\s+as\s+\*/,
    'std/streamio/scanner.nepl must import the scanner cursor boundary module',
);
assert.match(
    code,
    /pub\s+#import\s+"std\/streamio\/scanner\/number"\s+as\s+@merge/,
    'std/streamio/scanner.nepl must re-export the numeric read overloads',
);

for (const pattern of [
    /\bstruct\s+StreamScanner\b/,
    /\bfn\s+stream_scanner_load_pos_result\b/,
    /\bfn\s+stream_scanner_slice_to_str_result\b/,
    /\bfn\s+scanner_from_bytes\b/,
    /\bfn\s+read(?:_result)?\s+%impure\s+fn\s+&StreamScanner\b/,
]) {
    assert.doesNotMatch(
        facadeCode,
        pattern,
        'std/streamio.nepl facade must not keep scanner implementation bodies',
    );
}

for (const pattern of [
    /\bstruct\s+StreamScanner\b/,
    /\bfn\s+stream_scanner_load_pos_result\b/,
    /\bfn\s+stream_scanner_byte_at\b/,
    /\bfn\s+stream_scanner_slice_to_str_result\b/,
    /\bfn\s+scanner_from_bytes\b/,
]) {
    assert.doesNotMatch(
        code,
        pattern,
        'std/streamio/scanner.nepl must not keep scanner state implementation bodies',
    );
    assert.match(
        stateCode,
        pattern,
        'std/streamio/scanner/state.nepl must own scanner state implementation bodies',
    );
}

for (const pattern of [
    /\bfn\s+stream_scanner_is_leading_skip_byte\b/,
    /\bfn\s+stream_scanner_is_token_separator\b/,
    /\bfn\s+stream_scanner_is_ascii_digit\b/,
    /\bfn\s+stream_scanner_skip_ws_result\b/,
    /\bfn\s+stream_scanner_skip_ws_state\b/,
]) {
    assert.doesNotMatch(
        code,
        pattern,
        'std/streamio/scanner.nepl must not keep scanner cursor implementation bodies',
    );
    assert.match(
        cursorCode,
        pattern,
        'std/streamio/scanner/cursor.nepl must own scanner cursor implementation bodies',
    );
}

assert.doesNotMatch(
    scannerImplementationCode,
    /\bscan_(?:token|[iuf](?:32|64))_(?:impl|result)\b/,
    'StreamScanner must define the public read operations without duplicate names',
);

const scannerSources = `${facadeCode}\n${scannerImplementationCode}`;
function readOperation(owner, name, result) {
    const signature = fnSignaturePattern(name, ['&StreamScanner'], result, { public: true, effect: 'impure' });
    const declaration = new RegExp(`^${signature}\\b`);
    const bodies = owner.split(/\n(?=\S)/).filter(body => declaration.test(body));
    assert.equal(bodies.length, 1, `expected one borrowed ${name} returning ${result} in its module`);
    assert.equal(scannerSources.match(new RegExp(`${signature}\\b`, 'g'))?.length, 1,
        `duplicate StreamScanner ${name} returning ${result}`);
    return bodies[0];
}

for (const [owner, types] of [
    [code, ['str']],
    [numberIntCode, ['i32', 'u32', 'i64', 'u64']],
    [numberFloatCode, ['f32', 'f64']],
]) {
    for (const type of types) {
        readOperation(owner, 'read', type);
        const body = readOperation(owner, 'read_result', `Result ${type} StreamScannerError`);
        if (type === 'f32') {
            assert.match(body, /match\s+%Result\s+f64\s+StreamScannerError\s+read_result\s+sc:/);
            assert.match(body, /Result::Ok\s+demote\s+value\b/);
        } else {
            assert.match(body, /\bstream_scanner_byte_at_result\b/,
                `reading ${type} must use checked byte access`);
        }
    }
}

assert.match(
    numberCode,
    /pub\s+#import\s+"\.\/number\/int"\s+as\s+@merge/,
    'std/streamio/scanner/number.nepl must re-export integer parser implementation',
);
assert.match(
    numberCode,
    /pub\s+#import\s+"\.\/number\/float"\s+as\s+@merge/,
    'std/streamio/scanner/number.nepl must re-export float parser implementation',
);

assert.match(
    stateCode,
    new RegExp(`struct\\s+StreamScanner:[\\s\\S]*${structFieldPattern('bytes', 'ByteBuf')}[\\s\\S]*${structFieldPattern('cursor', 'Vec i32')}`),
    'StreamScanner state must expose the input ByteBuf owner and typed cursor storage as fields',
);

assert.doesNotMatch(
    stateCode,
    /^\s+header\s+%MemPtr\s+u8/m,
    'StreamScanner must not keep a direct raw MemPtr header owner field',
);

assert.match(
    stateCode,
    new RegExp(fnSignaturePattern('stream_scanner_byte_at', ['&ByteBuf', 'i32'], 'i32')),
    'StreamScanner byte access must go through a borrowed ByteBuf boundary',
);

assert.doesNotMatch(
    stateCode,
    /\bimpl\s+(?:Copy|Clone)\s+for\s+StreamScanner\b/,
    'StreamScanner owns raw-backed header/buffer storage and must not be Copy or Clone',
);

assert.match(
    stateCode,
    /\bstring_from_utf8_mem_result\s+mem_ptr_add\s+ptr\s+start\s+tlen\b/,
    'StreamScanner token slice construction must validate UTF-8 before constructing str',
);
assert.doesNotMatch(
    stateCode,
    /\bstring_from_mem_unchecked_result\s+mem_ptr_add\s+ptr\s+start\s+tlen\b/,
    'StreamScanner token slice construction must not use unchecked string construction for external bytes',
);

for (const fnName of ['skip_ws', 'skip_ws_result', 'is_eof', 'is_eof_result', 'skip', 'skip_result']) {
    assert.match(
        code,
        new RegExp(`\\bfn\\s+${fnName}\\s+%impure\\s+fn\\s+&StreamScanner\\b`),
        `StreamScanner ${fnName} must borrow the owning handle`,
    );
}

assert.match(
    code,
    new RegExp(fnSignaturePattern('close', ['StreamScanner'], 'unit', { effect: 'impure' })),
    'StreamScanner close must remain the owner-consuming cleanup API',
);

assert.doesNotMatch(
    code,
    /\bfn\s+stream_scanner_header_ptr\b/,
    'StreamScanner must not reintroduce a RegionToken header pointer helper',
);
const scannerHeaderMatch = stateCode.match(
    /(?:pub\s+)?fn\s+stream_scanner_load_pos_result\b([\s\S]*?)\n(?:pub\s+)?fn\s+scanner_from_bytes\b/,
);
assert.ok(scannerHeaderMatch, 'StreamScanner cursor helper section must be found');
assert.doesNotMatch(
    scannerHeaderMatch[1],
    /\b(?:(?:load|store)(?:_i32)?)\b/,
    'StreamScanner cursor state must not use raw i32 memory load/store',
);
assert.match(
    scannerHeaderMatch[1],
    /\bvec::get\s+cursor\s+0[\s\S]*\bvec::replace\s+cursor\s+0\s+pos/,
    'StreamScanner cursor stores must use typed Vec cursor storage instead of a raw header owner field',
);

for (const pattern of [
    /\bload(?:_u8)?\s+add\s+buf\b/,
    /\bload(?:_u8)?\s+buf\b/,
    /\bstore(?:_u8)?\s+add\s+s\b/,
    /\bstring_from_addr_unchecked\s+s\b/,
]) {
    assert.doesNotMatch(
        scannerImplementationCode,
        pattern,
        'StreamScanner scanner code must not directly load raw buffer bytes or rebuild string layout',
    );
}

for (const fnName of [
    'stream_scanner_skip_ws_result',
    'skip_result',
]) {
    const re = new RegExp(`(?:pub\\s+)?fn\\s+${fnName}\\b[\\s\\S]*?(?=\\n(?:pub\\s+)?fn\\s+|$)`);
    const match = scannerImplementationCode.match(re);
    assert.ok(match, `${fnName} body must be found`);
    assert.match(
        match[0],
        /\bstream_scanner_byte_at_result\b/,
        `${fnName} must use stream_scanner_byte_at_result for typed buffer reads`,
    );
}

assert.match(
    code,
    /\bstream_scanner_slice_to_str_result\s+sc\s+start\s+tlen\b/,
    'read_result for str must validate the scanner input through the ByteBuf slice boundary',
);

console.log('stdlib streamio scanner boundary regression passed');
