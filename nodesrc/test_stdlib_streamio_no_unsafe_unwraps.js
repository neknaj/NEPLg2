#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { legacyTypeSyntaxView } = require('./source_policy/nepl_source_view');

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
const bytesRelPath = 'stdlib/std/streamio/bytes.nepl';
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
const bytesSrc = fs.readFileSync(path.join(repoRoot, bytesRelPath), 'utf8');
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
const bytesCode = legacyTypeSyntaxView(bytesSrc);
const scannerCode = legacyTypeSyntaxView(scannerSrc);
const scannerStateCode = legacyTypeSyntaxView(scannerStateSrc);
const scannerCursorCode = legacyTypeSyntaxView(scannerCursorSrc);
const scannerErrorCode = legacyTypeSyntaxView(scannerErrorSrc);
const scannerNumberCode = legacyTypeSyntaxView(scannerNumberSrc);
const scannerNumberIntCode = legacyTypeSyntaxView(scannerNumberIntSrc);
const scannerNumberFloatCode = legacyTypeSyntaxView(scannerNumberFloatSrc);
const code = `${facadeCode}\n${inputCode}\n${outputCode}\n${outputTypesCode}\n${outputStdoutCode}\n${outputStderrCode}\n${writerCode}\n${writerStateCode}\n${writerAppendCode}\n${writerAppendTextCode}\n${writerAppendByteBufCode}\n${writerAppendIntegerCode}\n${writerAppendFloatCode}\n${bytesCode}\n${scannerCode}\n${scannerCursorCode}\n${scannerErrorCode}\n${scannerNumberCode}\n${scannerNumberIntCode}\n${scannerNumberFloatCode}\n${scannerStateCode}`;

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
    /\b(?:stdio_write_bytes_result|stdio_write_stderr_bytes_result|stdio_write_str_result)\b/,
    `${outputTypesRelPath} must not own stdout/stderr write behavior`,
);
for (const [target, streamCode, writer] of [
    ["StdoutStream", outputStdoutCode, "stdio_write_"],
    ["StderrStream", outputStderrCode, "stdio_write_stderr_"],
]) {
    for (const [trait, name] of [["ByteWriter", "bytes"], ["TextWriter", "str"]]) {
        const body = streamCode.split(`impl ${trait} for ${target}:`)[1]?.split(/\nimpl /)[0];
        assert.ok(body?.includes(`match ${writer}${name}_result `), `${target} must forward ${trait} errors`);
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

const closeResult = writerOperation(writerCode, /^(?:pub\s+)?fn\s+close_result\s+<\(StreamWriter\)\*>Result<unit,StreamWriterError>>/);
const release = closeResult.match(/match\s+drain_result\s+w:[\s\S]*Result::Ok\s+flushed:\s+(\w+)\s+flushed/);
assert.ok(release, 'close_result must release a writer only after a successful drain');
const stateCleanup = writerOperation(writerStateCode, new RegExp(`^(?:pub\\s+)?fn\\s+${release[1]}\\s+<\\(StreamWriter\\)\\*>unit>`));
assert.match(stateCleanup, /\bbyte_builder_free\b/, 'discarding a writer must free its builder');
assert.match(
    writerOperation(writerCode, /^(?:pub\s+)?fn\s+close\s+<\(StreamWriter\)\*>unit>/),
    /match\s+close_result\s+w:/,
    'closing a writer must delegate to close_result',
);
assert.doesNotMatch(
    writerStateCode,
    /\bfn\s+close\s+<\(StreamWriter\)\*>unit>/,
    `${writerStateRelPath} must not expose the public common-name close overload`,
);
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
    /pub\s+#import\s+"\.\/streamio\/bytes"\s+as\s+\*/,
    `${relPath} must re-export the bytes module`,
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
assert.match(code, /fn\s+read\s+<\(&StreamScanner\)\*>str>\s+\(sc\):[\s\S]*scan_token_impl\s+sc/, 'StreamScanner must keep a borrowed str read overload');
assert.match(code, /fn\s+read\s+<\(&StreamScanner\)\*>i32>\s+\(sc\):[\s\S]*scan_i32_impl\s+sc/, 'StreamScanner must keep a borrowed i32 read overload');
assert.match(code, /fn\s+read\s+<\(&StreamScanner\)\*>f64>\s+\(sc\):[\s\S]*scan_f64_impl\s+sc/, 'StreamScanner must keep a borrowed f64 read overload');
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
    code,
    /fn\s+scanner_from_bytes\s+<\(ByteBuf\)\*>Result<StreamScanner,StreamScannerError>>\s+\(bytes\):[\s\S]*match\s+io_bytebuf_ptr_ref\s+&bytes:[\s\S]*Option::None:[\s\S]*eq\s+len\s+0[\s\S]*stream_scanner_cursor_new[\s\S]*Result::Ok\s+StreamScanner\s+bytes\s+cursor[\s\S]*Option::Some\s+_buf:[\s\S]*stream_scanner_cursor_new/,
    'scanner_from_bytes must keep the ByteBuf owner in StreamScanner and allocate only cursor storage separately',
);

const pushByte = writerOperation(writerStateCode, /^(?:pub\s+)?fn\s+push_u8_result\s+<\(StreamWriter,i32\)\*>Result<StreamWriter,StreamWriterError>>/);
assert.match(
    pushByte,
    /reserve_result\s+w\s+1[\s\S]*match\s+byte_builder_push_u8\s+builder\s+b:[\s\S]*Result::Ok\s+next_builder:\s+Result::Ok\s+\w+\s+next_builder\s+\w+\s+Result::Err\s+e:[\s\S]*byte_builder_error_builder\s+e[\s\S]*stream_writer_error_with_writer\s+failed\s+StreamWriterErrorKind::AppendFailed/,
    'push_u8_result must reserve one byte, advance the builder, and return the writer on failure',
);
assert.match(
    writerOperation(writerStateCode, /^(?:pub\s+)?fn\s+push_u8_impl\s+<\(StreamWriter,i32\)\*>StreamWriter>/),
    /match\s+push_u8_result\s+w\s+b:/,
    'byte append must delegate to the checked operation',
);
for (const [source, input, transfer] of [
    [writerAppendTextCode, 'str', /match\s+byte_builder_push_str\s+builder\s+s:[\s\S]*Result::Err\s+e:[\s\S]*byte_builder_error_builder\s+e/],
    [writerAppendByteBufCode, 'ByteBuf', /match\s+byte_builder_push_bytebuf\s+builder\s+bytes:[\s\S]*Result::Err\s+e:[\s\S]*get\s+e\s+"builder"[\s\S]*get\s+e\s+"bytes"[\s\S]*io_bytebuf_free\s+returned_bytes/],
]) {
    const checked = writerOperation(source, new RegExp(`^(?:pub\\s+)?fn\\s+\\w+\\s+<\\(StreamWriter,${input}\\)\\*>Result<StreamWriter,StreamWriterError>>[^\\n]*\\n[\\s\\S]*?\\bmatch\\s+byte_builder_push_`));
    assert.match(checked, transfer, `append must transfer ${input} and recover rejected input`);
    assert.match(checked, /stream_writer_error_with_writer\s+failed\s+StreamWriterErrorKind::AppendFailed/, 'append failure must preserve the writer');
    const checkedName = checked.match(/\bfn\s+(\w+)/)[1];
    const wrapper = writerOperation(source, new RegExp(`^(?:pub\\s+)?fn\\s+\\w+\\s+<\\(StreamWriter,${input}\\)\\*>StreamWriter>[^\\n]*\\n\\s*match\\s+${checkedName}\\s+w\\s+\\w+:`));
    assert.match(wrapper, /Result::Ok\s+\w+:[\s\S]*Result::Err\s+\w+:/, `${input} append must handle both results`);
}

assert.doesNotMatch(code, /store_u8\s+mem_ptr_add\s+buf\s+off/, 'numeric writer helpers must not bypass push_u8_impl with direct buffer stores');
assert.match(code, /fn\s+append_u64_digits_result\s+<\(StreamWriter,i64\)\*>Result<StreamWriter,StreamWriterError>>[\s\S]*push_u8_result/, 'numeric writer helpers must funnel digits through push_u8_result');

console.log('stdlib streamio unsafe unwrap regression passed');
