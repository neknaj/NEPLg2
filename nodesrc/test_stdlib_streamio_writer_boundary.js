#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {
    stripNeplComments,
    fnSignaturePattern,
} = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const facadeRelPath = 'stdlib/std/streamio.nepl';
const writerRelPath = 'stdlib/std/streamio/writer.nepl';
const stateRelPath = 'stdlib/std/streamio/writer/state.nepl';
const appendRelPath = 'stdlib/std/streamio/writer/append.nepl';
const appendTextRelPath = 'stdlib/std/streamio/writer/append/text.nepl';
const appendByteBufRelPath = 'stdlib/std/streamio/writer/append/bytebuf.nepl';
const appendIntegerRelPath = 'stdlib/std/streamio/writer/append/integer.nepl';
const appendFloatRelPath = 'stdlib/std/streamio/writer/append/float.nepl';
const facade = fs.readFileSync(path.join(repoRoot, facadeRelPath), 'utf8');
const rootSrc = fs.readFileSync(path.join(repoRoot, writerRelPath), 'utf8');
const stateSrc = fs.readFileSync(path.join(repoRoot, stateRelPath), 'utf8');
const appendSrc = fs.readFileSync(path.join(repoRoot, appendRelPath), 'utf8');
const appendTextSrc = fs.readFileSync(path.join(repoRoot, appendTextRelPath), 'utf8');
const appendByteBufSrc = fs.readFileSync(path.join(repoRoot, appendByteBufRelPath), 'utf8');
const appendIntegerSrc = fs.readFileSync(path.join(repoRoot, appendIntegerRelPath), 'utf8');
const appendFloatSrc = fs.readFileSync(path.join(repoRoot, appendFloatRelPath), 'utf8');

const rootCode = stripNeplComments(rootSrc);
const stateCode = stripNeplComments(stateSrc);
const appendCode = stripNeplComments(appendSrc);
const appendTextCode = stripNeplComments(appendTextSrc);
const appendByteBufCode = stripNeplComments(appendByteBufSrc);
const appendIntegerCode = stripNeplComments(appendIntegerSrc);
const appendFloatCode = stripNeplComments(appendFloatSrc);
const code = [rootCode, stateCode, appendCode, appendTextCode, appendByteBufCode, appendIntegerCode, appendFloatCode].join('\n');
const facadeCode = stripNeplComments(facade);


assert.match(
    facadeCode,
    /pub\s+#import\s+"\.\/streamio\/writer"\s+as\s+\*/,
    'std/streamio.nepl must re-export the writer submodule',
);

assert.doesNotMatch(facadeCode, /^\s*(?:pub\s+)?(?:linear\s+)?(?:struct|enum|trait|impl|fn)\s/m,
    'std/streamio must keep writer implementation bodies inside its submodules');
assert.match(rootCode, /pub\s+#import\s+"std\/streamio\/writer\/state"\s+as\s+\*/,
    'writer must expose the state and recovery API');
assert.match(rootCode, /#import\s+"std\/streamio\/writer\/append"\s+as\s+buffer_ops\b/,
    'writer must use a qualified append module');
for (const moduleName of ['text', 'bytebuf', 'integer', 'float']) {
    assert.match(appendCode, new RegExp(`pub\\s+#import\\s+"std/streamio/writer/append/${moduleName}"\\s+as\\s+@merge\\b`),
        `append must merge the ${moduleName} overloads`);
}
assert.doesNotMatch(appendCode, /^\s*(?:pub\s+)?(?:linear\s+)?(?:struct|enum|trait|impl|fn)\s/m,
    'append must remain a facade');
assert.doesNotMatch(rootCode, /^(?:pub\s+)?(?:linear\s+)?(?:(?:struct|enum)\s+StreamWriter|fn\s+(?:new|drain|append|push_byte|reserve)\b)/m,
    'the root must delegate state and formatting to their own modules');

for (const pattern of [
    /\bfn\s+stream_writer_\w+/,
    /\bfn\s+(?:append|write|writeln|flush|close|drain|reserve|push_byte)_\w+/,
    /\bfn\s+\w+_(?:result|impl)\b/,
    /\b(?:MemPtr|RegionToken|data_ptr|ptr|string_data_ptr|mem_ptr_add|(?:load|store)(?:_u8)?)\b/,
    /\bstdio_write_(?:stderr_)?mem(?:_result)?\b/,
    /\b(?:eq|ne)\s+(?:target(?:_kind)?|destination)\s+[01]\b/,
    /\bimpl\s+(?:Copy|Clone)\s+for\s+StreamWriter(?:Error)?\b/,
]) {
    assert.doesNotMatch(code, pattern,
        'writer must use owned buffers, typed destinations, and overloaded operations');
}
assert.match(stateCode, /pub\s+linear\s+enum\s+StreamWriter:\s+Stdout\s+%ByteBuilder\s+Stderr\s+%ByteBuilder\b/,
    'each destination must carry its own ByteBuilder');
assert.match(stateCode, /pub\s+linear\s+enum\s+StreamWriterError:\s+UnsupportedTarget\s+BufferAllocFailed\s+WriteFailed\s+%StreamWriter\s+AppendFailed\s+%StreamWriter\s+InvalidInput\s+%StreamWriter\b/,
    'all failures after opening must carry the original writer');
assert.doesNotMatch(stateCode, /^\s+(?:buf|cap|write_len)\s+[<%]/m,
    'the writer must not duplicate ByteBuilder fields');

// 宣言単位で切り分け、同名の別のオーバーロードによる誤一致を防ぐ。
function operation(source, name, params, result, effect = 'impure') {
    const signature = new RegExp(`^${fnSignaturePattern(name, params, result, { effect, public: true })}\\s`);
    const matches = source.split(/\r?\n(?=\S)/).filter(body => signature.test(body));
    assert.equal(matches.length, 1, `expected one public ${name}(${params.join(', ')})`);
    return matches[0];
}

const writerResult = 'Result StreamWriter StreamWriterError';
const open = operation(rootCode, 'open', ['WriteStream'], writerResult);
assert.doesNotMatch(open, /\blet\s+raw_res\b/, 'open must not retain an intermediate owner');
assert.match(open, /WriteStream::Stdio:\s+new\s+StreamWriterTargetKind::Stdout\s+WriteStream::Stderr:\s+new\s+StreamWriterTargetKind::Stderr\s+WriteStream::Fs:\s+Result::Err\s+StreamWriterError::UnsupportedTarget/);
assert.match(operation(stateCode, 'new', ['StreamWriterTargetKind'], writerResult),
    /match\s+byte_builder_with_capacity\s+4096:\s+Result::Ok\s+builder:\s+Result::Ok\s+from_buffer\s+builder\s+destination\s+Result::Err\s+_:\s+Result::Err\s+StreamWriterError::BufferAllocFailed/,
    'allocation errors must propagate without constructing an empty writer');
assert.match(operation(stateCode, 'discard', ['StreamWriter'], 'unit'), /\bw\s+\|>\s+into_buffer\s+\|>\s+free\b/);
assert.doesNotMatch(stateCode, /\bfn\s+close\b/, 'only the root closes writers');
assert.match(operation(rootCode, 'close', ['StreamWriter'], 'Result unit StreamWriterError'),
    /match\s+flush\s+w:\s+Result::Ok\s+flushed:\s+discard\s+flushed\s+Result::Ok\s+unit\s+Result::Err\s+e:\s+Result::Err\s+e/,
    'close must release only a successfully drained writer');
const flush = operation(stateCode, 'flush', ['StreamWriter'], writerResult);
assert.match(flush, /let\s+destination\s+target\s+&w\s+let\s+builder\s+into_buffer\s+w/);
assert.match(flush, /match\s+destination:\s+StreamWriterTargetKind::Stdout:\s+1\s+StreamWriterTargetKind::Stderr:\s+2/);
assert.match(flush, /match\s+drain\s+builder\s+fd:\s+Result::Ok\s+empty:\s+Result::Ok\s+from_buffer\s+empty\s+destination\s+Result::Err\s+e:\s+let\s+pending\s+from_buffer\s+byte_builder_error_builder\s+e\s+destination\s+Result::Err\s+StreamWriterError::WriteFailed\s+pending/,
    'drain must return only the unwritten bytes on the original destination');
const recover = operation(stateCode, 'recover', ['StreamWriterError'], 'Option StreamWriter', 'pure');
for (const reason of ['UnsupportedTarget', 'BufferAllocFailed']) {
    assert.match(recover, new RegExp(`StreamWriterError::${reason}:\\s+Option::None`));
}
for (const reason of ['WriteFailed', 'AppendFailed', 'InvalidInput']) {
    assert.match(recover, new RegExp(`StreamWriterError::${reason}\\s+w:\\s+Option::Some\\s+w\\b`));
}
assert.doesNotMatch(recover, /\b(?:new|from_buffer|byte_builder_empty)\b/);

for (const name of ['write', 'writeln']) {
    const signatures = rootCode.split(/\r?\n/).filter(line => line.startsWith(`pub fn ${name} `));
    assert.equal(signatures.length, 3, 'a writer, a previous result with Copy input, and one with an owned ByteBuf');
    for (const line of signatures) {
        assert.match(line, /%impure\s+fn\s+(?:Result\s+StreamWriter\s+StreamWriterError|StreamWriter)\s+impure\s+fn\s+(?:\.T|ByteBuf)\s+Result\s+StreamWriter\s+StreamWriterError\b/,
            'the first argument must be the writer or its result');
    }
}
assert.match(operation(appendTextCode, 'append', ['StreamWriter', 'str'], writerResult),
    /\bpush\s+builder\s+s\b/);
const appendBytes = operation(appendByteBufCode, 'append', ['StreamWriter', 'ByteBuf'], writerResult);
assert.match(appendBytes, /\bmatch\s+push\s+builder\s+bytes:[\s\S]*?\bResult::Err\s+e:\s+let\s+returned\s+%ByteBuilder\s+get\s+e\s+"builder";?\s+let\s+returned_bytes\s+%ByteBuf\s+get\s+e\s+"bytes";?\s+free\s+returned_bytes\b/,
    'the ByteBuf append failure must free the input returned in the error');
assert.equal(appendBytes.match(/\bfree\s+returned_bytes\b/g)?.length, 1,
    'the rejected ByteBuf must be freed exactly once');
assert.doesNotMatch(appendTextCode, /\bByteBuf\b/);
assert.doesNotMatch(appendByteBufCode, /\b(?:i32|i64|u32|u64|f32|f64)\b/);
assert.doesNotMatch(appendIntegerCode, /\b(?:f32|f64)\b/);
for (const type of ['i32', 'i64', 'u32', 'u64']) {
    assert.match(operation(appendIntegerCode, 'append', ['StreamWriter', type], writerResult), /\bdigits\b/);
}
for (const type of ['f32', 'f64']) {
    assert.match(operation(appendFloatCode, 'append', ['StreamWriter', type], writerResult), /\bfixed\s+w\s+v\s+6\b/);
}
assert.match(appendFloatCode, /#import\s+"std\/streamio\/writer\/append\/integer"\s+as\s+integer\b/);
assert.match(operation(appendFloatCode, 'fixed', ['StreamWriter', 'f64', 'i32'], writerResult),
    /\bmatch\s+integer::append\s+first_writer\s+whole:/,
    'float formatting must reuse checked integer append for the integral part');

console.log('stdlib streamio writer boundary regression passed');
