#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { fnSignaturePattern, legacyTypeSyntaxView, stripNeplComments } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const relPath = 'stdlib/std/streamio.nepl';
const writerRelPath = 'stdlib/std/streamio/writer.nepl';
const writerStateRelPath = 'stdlib/std/streamio/writer/state.nepl';
const writerAppendRelPath = 'stdlib/std/streamio/writer/append.nepl';
const writerAppendTextRelPath = 'stdlib/std/streamio/writer/append/text.nepl';
const writerAppendByteBufRelPath = 'stdlib/std/streamio/writer/append/bytebuf.nepl';
const writerAppendIntegerRelPath = 'stdlib/std/streamio/writer/append/integer.nepl';
const writerAppendFloatRelPath = 'stdlib/std/streamio/writer/append/float.nepl';
const inputRelPath = 'stdlib/std/streamio/input.nepl';
const outputRelPath = 'stdlib/std/streamio/output.nepl';
const outputTypesRelPath = 'stdlib/std/streamio/output/types.nepl';
const outputStdoutRelPath = 'stdlib/std/streamio/output/stdout.nepl';
const outputStderrRelPath = 'stdlib/std/streamio/output/stderr.nepl';
const scannerRelPath = 'stdlib/std/streamio/scanner.nepl';
const scannerCursorRelPath = 'stdlib/std/streamio/scanner/cursor.nepl';
const scannerErrorRelPath = 'stdlib/std/streamio/scanner/error.nepl';
const scannerNumberRelPath = 'stdlib/std/streamio/scanner/number.nepl';
const scannerNumberIntRelPath = 'stdlib/std/streamio/scanner/number/int.nepl';
const scannerNumberFloatRelPath = 'stdlib/std/streamio/scanner/number/float.nepl';
const scannerStateRelPath = 'stdlib/std/streamio/scanner/state.nepl';
const src = fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
const writerSrc = fs.readFileSync(path.join(repoRoot, writerRelPath), 'utf8');
const writerStateSrc = fs.readFileSync(path.join(repoRoot, writerStateRelPath), 'utf8');
const writerAppendSrc = fs.readFileSync(path.join(repoRoot, writerAppendRelPath), 'utf8');
const writerAppendTextSrc = fs.readFileSync(path.join(repoRoot, writerAppendTextRelPath), 'utf8');
const writerAppendByteBufSrc = fs.readFileSync(path.join(repoRoot, writerAppendByteBufRelPath), 'utf8');
const writerAppendIntegerSrc = fs.readFileSync(path.join(repoRoot, writerAppendIntegerRelPath), 'utf8');
const writerAppendFloatSrc = fs.readFileSync(path.join(repoRoot, writerAppendFloatRelPath), 'utf8');
const inputSrc = fs.readFileSync(path.join(repoRoot, inputRelPath), 'utf8');
const outputSrc = fs.readFileSync(path.join(repoRoot, outputRelPath), 'utf8');
const outputTypesSrc = fs.readFileSync(path.join(repoRoot, outputTypesRelPath), 'utf8');
const outputStdoutSrc = fs.readFileSync(path.join(repoRoot, outputStdoutRelPath), 'utf8');
const outputStderrSrc = fs.readFileSync(path.join(repoRoot, outputStderrRelPath), 'utf8');
const scannerSrc = fs.readFileSync(path.join(repoRoot, scannerRelPath), 'utf8');
const scannerCursorSrc = fs.readFileSync(path.join(repoRoot, scannerCursorRelPath), 'utf8');
const scannerErrorSrc = fs.readFileSync(path.join(repoRoot, scannerErrorRelPath), 'utf8');
const scannerNumberSrc = fs.readFileSync(path.join(repoRoot, scannerNumberRelPath), 'utf8');
const scannerNumberIntSrc = fs.readFileSync(path.join(repoRoot, scannerNumberIntRelPath), 'utf8');
const scannerNumberFloatSrc = fs.readFileSync(path.join(repoRoot, scannerNumberFloatRelPath), 'utf8');
const scannerStateSrc = fs.readFileSync(path.join(repoRoot, scannerStateRelPath), 'utf8');

const facadeCode = legacyTypeSyntaxView(src);
const writerCode = legacyTypeSyntaxView(writerSrc);
const writerStateCode = legacyTypeSyntaxView(writerStateSrc);
const writerAppendCode = legacyTypeSyntaxView(writerAppendSrc);
const writerAppendTextCode = legacyTypeSyntaxView(writerAppendTextSrc);
const writerAppendByteBufCode = legacyTypeSyntaxView(writerAppendByteBufSrc);
const writerAppendIntegerCode = legacyTypeSyntaxView(writerAppendIntegerSrc);
const writerAppendFloatCode = legacyTypeSyntaxView(writerAppendFloatSrc);
const inputCode = legacyTypeSyntaxView(inputSrc);
const outputCode = legacyTypeSyntaxView(outputSrc);
const outputTypesCode = legacyTypeSyntaxView(outputTypesSrc);
const outputStdoutCode = legacyTypeSyntaxView(outputStdoutSrc);
const outputStderrCode = legacyTypeSyntaxView(outputStderrSrc);
const scannerCode = legacyTypeSyntaxView(scannerSrc);
const scannerStateCode = legacyTypeSyntaxView(scannerStateSrc);
const scannerCursorCode = legacyTypeSyntaxView(scannerCursorSrc);
const scannerErrorCode = legacyTypeSyntaxView(scannerErrorSrc);
const scannerNumberCode = legacyTypeSyntaxView(scannerNumberSrc);
const scannerNumberIntCode = legacyTypeSyntaxView(scannerNumberIntSrc);
const scannerNumberFloatCode = legacyTypeSyntaxView(scannerNumberFloatSrc);
const code = `${facadeCode}\n${inputCode}\n${outputCode}\n${outputTypesCode}\n${outputStdoutCode}\n${outputStderrCode}\n${writerCode}\n${writerStateCode}\n${writerAppendCode}\n${writerAppendTextCode}\n${writerAppendByteBufCode}\n${writerAppendIntegerCode}\n${writerAppendFloatCode}\n${scannerCode}\n${scannerCursorCode}\n${scannerErrorCode}\n${scannerNumberCode}\n${scannerNumberIntCode}\n${scannerNumberFloatCode}\n${scannerStateCode}`;

assert.match(
    facadeCode,
    /pub\s+#import\s+"\.\/streamio\/input"\s+as\s+\*/,
    `${relPath} must re-export the input stream module`,
);
assert.match(
    facadeCode,
    /pub\s+#import\s+"\.\/streamio\/output"\s+as\s+\*/,
    `${relPath} must re-export the output stream module`,
);
assert.match(
    outputCode,
    /pub\s+#import\s+"std\/streamio\/output\/types"\s+as\s+\*/,
    `${outputRelPath} must re-export the output stream types module`,
);
assert.match(
    outputCode,
    /pub\s+#import\s+"std\/streamio\/output\/stdout"\s+as\s+\*/,
    `${outputRelPath} must re-export the stdout stream module`,
);
assert.match(
    outputCode,
    /pub\s+#import\s+"std\/streamio\/output\/stderr"\s+as\s+\*/,
    `${outputRelPath} must re-export the stderr stream module`,
);
assert.doesNotMatch(
    outputCode,
    /^\s*(struct|trait|impl|fn)\s/m,
    `${outputRelPath} must stay a facade without output implementation bodies`,
);
assert.match(
    outputTypesCode,
    /struct\s+StdoutStream:[\s\S]*impl\s+Copy\s+for\s+StdoutStream[\s\S]*struct\s+StderrStream:[\s\S]*impl\s+Copy\s+for\s+StderrStream/,
    `${outputTypesRelPath} must own lightweight output handle types`,
);
assert.doesNotMatch(
    outputTypesCode,
    /\b(?:write_stdout|write_stderr|stdio_write_\w+)\b/,
    `${outputTypesRelPath} must not own stdout/stderr write behavior`,
);
for (const [target, streamCode, writer] of [
    ["StdoutStream", outputStdoutCode, "write_stdout"],
    ["StderrStream", outputStderrCode, "write_stderr"],
]) {
    for (const [trait, name] of [["ByteWriter", "bytes"], ["TextWriter", "text"]]) {
        const body = streamCode.split(`impl ${trait} for ${target}:`)[1]?.split(/\nimpl /)[0];
        assert.ok(body?.includes(`match ${writer} ${name}:`), `${target} must forward ${trait} errors`);
    }
    for (const trait of ["Flush", "Close"]) assert.ok(streamCode.includes(`impl ${trait} for ${target}:`));
    assert.doesNotMatch(streamCode, /trait\s+(?:Stdout|Stderr)Writable\b/);
}
assert.doesNotMatch(outputStdoutCode, /\bStderrStream\b/);
assert.doesNotMatch(outputStderrCode, /\bStdoutStream\b/);
assert.doesNotMatch(inputCode, /\bStreamReadableResult\b/);

assert.match(
    facadeCode,
    /pub\s+#import\s+"\.\/streamio\/writer"\s+as\s+\*/,
    `${relPath} must re-export the writer module`,
);
assert.match(
    writerCode,
    /#import\s+"std\/streamio\/writer\/state"\s+as\s+\*/,
    `${writerRelPath} must import the writer state module`,
);
assert.match(
    writerCode,
    /#import\s+"std\/streamio\/writer\/append"\s+as\s+(?:\*|[A-Za-z_]\w*)/,
    `${writerRelPath} must import the writer append module`,
);
// 宣言ごとに検査し、隣接する別のオーバーロードの本体との誤一致を防ぐ。
function writerOperation(source, signature) {
    const matches = source.split(/\r?\n(?=\S)/).filter(block => signature.test(block));
    assert.equal(matches.length, 1, `expected one writer operation matching ${signature}`);
    return matches[0];
}

const close = writerOperation(writerCode, /^pub\s+fn\s+close\s+<\(StreamWriter\)\*>Result<unit,StreamWriterError>>/);
assert.match(close, /match\s+flush\s+w:\s+Result::Ok\s+flushed:\s+discard\s+flushed\s+Result::Ok\s+unit\s+Result::Err\s+e:\s+Result::Err\s+e/,
    'close must release a writer only after a successful flush and return the original error');
const stateCleanup = writerOperation(writerStateCode, /^pub\s+fn\s+discard\s+<\(StreamWriter\)\*>unit>/);
assert.match(stateCleanup, /\bw\s+\|>\s+into_buffer\s+\|>\s+free\b/, 'discarding a writer must free its builder');
assert.match(
    writerOperation(writerStateCode, /^pub\s+fn\s+discard\s+<\(StreamWriterError\)\*>unit>/),
    /match\s+recover\s+e:\s+Option::Some\s+w:\s+discard\s+w\s+Option::None:\s+unit/,
    'discard must free exactly the recovered writer, when present',
);
assert.doesNotMatch(writerStateCode, /\bfn\s+close\b/, 'only the public writer module may close a writer');
assert.doesNotMatch(writerStateCode, /byte_builder_empty|recover_or_empty/, 'recovery must not create a fresh target');
for (const operation of ['write', 'flush', 'close']) {
    const result = operation === 'close' ? 'unit' : 'StreamWriter';
    const input = operation === 'write' ? ',\\.T' : '';
    const forward = writerOperation(writerCode, new RegExp(
        `^pub\\s+fn\\s+${operation}\\s+(?:<\\.T: StreamWritable&Copy>\\s+)?<\\(Result<StreamWriter,StreamWriterError>${input}\\)\\*>Result<${result},StreamWriterError>>`,
    ));
    assert.match(forward, /match\s+previous:\s+Result::Ok\s+w:[\s\S]*Result::Err\s+e:\s+Result::Err\s+e/,
        `${operation} must preserve an earlier failure without another write`);
}
const pendingBytes = writerOperation(stripNeplComments(writerSrc), /^pub\s+fn\s+write\s+%impure\s+fn\s+Result\s+StreamWriter\s+StreamWriterError\s+impure\s+fn\s+ByteBuf\s+Result\s+StreamWriter\s+StreamWriterError\b/);
assert.match(pendingBytes, /Result::Ok\s+w:\s+buffer_ops::append\s+w\s+bytes\s+Result::Err\s+e:\s+free\s+bytes\s+Result::Err\s+e/,
    'an already evaluated input buffer must be released on an earlier failure');
assert.match(
    writerAppendCode,
    /pub\s+#import\s+"std\/streamio\/writer\/append\/text"\s+as\s+(?:\*|@merge)/,
    `${writerAppendRelPath} must re-export text append helpers`,
);
assert.match(
    writerAppendCode,
    /pub\s+#import\s+"std\/streamio\/writer\/append\/bytebuf"\s+as\s+(?:\*|@merge)/,
    `${writerAppendRelPath} must re-export ByteBuf append helpers`,
);
assert.match(
    writerAppendCode,
    /pub\s+#import\s+"std\/streamio\/writer\/append\/integer"\s+as\s+(?:\*|@merge)/,
    `${writerAppendRelPath} must re-export integer append helpers`,
);
assert.match(
    writerAppendCode,
    /pub\s+#import\s+"std\/streamio\/writer\/append\/float"\s+as\s+(?:\*|@merge)/,
    `${writerAppendRelPath} must re-export float append helpers`,
);
assert.doesNotMatch(
    writerAppendCode,
    /^\s*(struct|trait|impl|fn)\s/m,
    `${writerAppendRelPath} must stay a facade without append implementation bodies`,
);
assert.match(
    facadeCode,
    /pub\s+#import\s+"alloc\/io\/bytebuf"\s+as\s+\{\s*from_utf8,\s*from_str\s*\}/,
    `${relPath} must re-export the checked ByteBuf conversions`,
);
assert.match(
    facadeCode,
    /pub\s+#import\s+"\.\/streamio\/scanner"\s+as\s+\*/,
    `${relPath} must re-export the scanner module`,
);

const forbidden = [
    /\bunwrap\b/,
    /\bunwrap_ok\b/,
    /\bunwrap_err\b/,
    /\buwok\b/,
    /\buwerr\b/,
    /#intrinsic\s+"unreachable"/,
];

for (const pattern of forbidden) {
    assert.doesNotMatch(code, pattern, `${relPath} must not use unsafe unwrap helpers in implementation code`);
}

assert.doesNotMatch(code, /trait\s+ScannerReadable/, 'StreamScanner read must use concrete overloads, not an unreachable generic trait default');
assert.doesNotMatch(scannerStateCode, /impl\s+(?:Copy|Clone)\s+for\s+StreamScanner/, 'StreamScanner owns scanner storage and must not be Copy or Clone');
for (const [source, types] of [
    [scannerSrc, ['str']],
    [scannerNumberIntSrc, ['i32', 'u32', 'i64', 'u64']],
    [scannerNumberFloatSrc, ['f32', 'f64']],
]) {
    const reads = stripNeplComments(source);
    for (const type of types) {
        const signature = fnSignaturePattern('read', ['&StreamScanner'], type, { public: true, effect: 'impure' });
        const checked = new RegExp(`${signature}\\s+\\\\sc:\\s+match\\s+%Result\\s+${type}\\s+StreamScannerError\\s+read_result\\s+sc:`
            + '\\s+Result::Ok\\s+(\\w+):\\s+\\1\\s+Result::Err\\s+\\w+:');
        assert.match(reads, checked, `read for ${type} must handle both outcomes of the corresponding read_result`);
    }
}
assert.match(code, /fn\s+close\s+<\(StreamScanner\)\*>/, 'StreamScanner close must remain owner-consuming');

assert.match(
    code,
    /enum\s+StreamScannerError:[\s\S]*CursorMissing[\s\S]*CursorStoreFailed[\s\S]*InvalidUtf8[\s\S]*Eof[\s\S]*MalformedToken/,
    'stream scanner failures must be represented by StreamScannerError enum variants',
);
assert.match(
    code,
    /fn\s+stream_scanner_load_pos_result\s+<\(&StreamScanner\)->Result<i32,StreamScannerError>>\s+\(sc\):[\s\S]*let\s+cursor\s+<&Vec<i32>>\s+get_ref\s+sc\s+"cursor"[\s\S]*match\s+vec::get\s+cursor\s+0:[\s\S]*Option::Some\s+pos:[\s\S]*Result::Ok\s+pos[\s\S]*Result::Err\s+StreamScannerError::CursorMissing/,
    'stream scanner cursor loads must return Result through typed cursor storage instead of trapping',
);

assert.match(
    code,
    /fn\s+stream_scanner_store_pos_result\s+<\(&StreamScanner,i32\)\*>Result<unit,StreamScannerError>>\s+\(sc,\s*pos\):[\s\S]*let\s+cursor\s+<&Vec<i32>>\s+get_ref\s+sc\s+"cursor"[\s\S]*match\s+vec::get\s+cursor\s+0:[\s\S]*Option::Some\s+_old:[\s\S]*vec::replace\s+cursor\s+0\s+pos[\s\S]*Result::Ok\s+unit[\s\S]*Result::Err\s+StreamScannerError::CursorStoreFailed/,
    'stream scanner cursor stores must return Result through typed cursor storage instead of trapping',
);

assert.match(
    stripNeplComments(scannerStateSrc),
    /pub\s+fn\s+scanner_from_bytes\s+%impure\s+fn\s+ByteBuf\s+Result\s+StreamScanner\s+StreamScannerError\s+\\bytes:\s+let\s+(\w+)\s+%i32\s+len\s+&bytes;?\s+match\s+ptr\s+&bytes:\s+Option::None:[\s\S]*?eq\s+\1\s+0[\s\S]*?stream_scanner_cursor_new[\s\S]*?Result::Ok\s+StreamScanner\s+bytes\s+cursor[\s\S]*?Option::Some\s+_buf:[\s\S]*?stream_scanner_cursor_new/,
    'scanner_from_bytes must keep the ByteBuf owner in StreamScanner and allocate only cursor storage separately',
);

const pushByte = writerOperation(writerStateCode, /^pub\s+fn\s+push_byte\s+<\(StreamWriter,i32\)\*>Result<StreamWriter,StreamWriterError>>/);
assert.match(
    pushByte,
    /match\s+push\s+builder\s+b:[\s\S]*Result::Ok\s+next_builder:\s+Result::Ok\s+from_buffer\s+next_builder\s+destination\s+Result::Err\s+e:[\s\S]*byte_builder_error_builder\s+e[\s\S]*StreamWriterError::AppendFailed\s+failed/,
    'byte append must keep the destination and recover the builder on failure',
);
const builderAppend = fs.readFileSync(path.join(repoRoot, 'stdlib/alloc/io/bytebuilder/append.nepl'), 'utf8');
assert.match(
    writerOperation(builderAppend, /^pub\s+fn\s+push\s+%fn\s+ByteBuilder\s+fn\s+i32\b/),
    /match\s+reserve\s+builder\s+1:[\s\S]*Result::Ok\s+reserved:[\s\S]*\bmatch\s+store\s+mem_ptr_add\s+ptr\s+len0\s+byte:/,
    'the byte builder must reserve space before storing a byte',
);
for (const [source, input, transfer] of [
    [writerAppendTextSrc, 'str', /match\s+push\s+builder\s+s:[\s\S]*Result::Err\s+e:[\s\S]*byte_builder_error_builder\s+e/],
    [writerAppendByteBufSrc, 'ByteBuf', /match\s+push\s+builder\s+bytes:[\s\S]*Result::Err\s+e:[\s\S]*get\s+e\s+"builder"[\s\S]*let\s+returned_bytes\s+%ByteBuf\s+get\s+e\s+"bytes";?\s+free\s+returned_bytes\b/],
]) {
    const checked = writerOperation(stripNeplComments(source), new RegExp(`^pub\\s+fn\\s+append\\s+%impure\\s+fn\\s+StreamWriter\\s+impure\\s+fn\\s+${input}\\s+Result\\s+StreamWriter\\s+StreamWriterError\\b`));
    assert.match(checked, transfer, `append must transfer ${input} and recover rejected input`);
    assert.match(checked, /from_buffer\s+returned\s+destination\s+Result::Err\s+StreamWriterError::AppendFailed\s+failed/,
        'append failure must preserve the writer and its original destination');
}

assert.doesNotMatch(code, /store(?:_u8)?\s+mem_ptr_add\s+buf\s+off/, 'numeric writers must use the checked byte builder');
for (const type of ['i32', 'i64']) {
    const digits = writerOperation(writerAppendIntegerCode, new RegExp(`^fn\\s+digits\\s+<\\(StreamWriter,${type}\\)\\*>Result<StreamWriter,StreamWriterError>>`));
    assert.match(digits, /match\s+digits\s+w\s+div_u[\s\S]*Result::Err\s+e:\s+Result::Err\s+e[\s\S]*push_byte/,
        'integer formatting must propagate errors and use checked byte appends');
}
assert.match(writerOperation(writerAppendFloatCode, /^fn\s+fraction\b/), /push_byte/, 'fractional digits must use checked byte appends');

console.log('stdlib streamio unsafe unwrap regression passed');
