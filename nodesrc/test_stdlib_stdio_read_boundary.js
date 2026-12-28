#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {
    stripNeplComments,
    fnSignaturePattern,
} = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const relPath = 'stdlib/std/stdio.nepl';
const src = fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
const rawRelPath = 'stdlib/std/stdio/raw.nepl';
const rawSrc = fs.readFileSync(path.join(repoRoot, rawRelPath), 'utf8');
const writeRelPath = 'stdlib/std/stdio/write.nepl';
const writeSrc = fs.readFileSync(path.join(repoRoot, writeRelPath), 'utf8');
const writeFdRelPath = 'stdlib/std/stdio/write/fd.nepl';
const writeFdSrc = fs.readFileSync(path.join(repoRoot, writeFdRelPath), 'utf8');
const writeTextRelPath = 'stdlib/std/stdio/write/text.nepl';
const writeTextSrc = fs.readFileSync(path.join(repoRoot, writeTextRelPath), 'utf8');
const writeBytesRelPath = 'stdlib/std/stdio/write/bytes.nepl';
const writeBytesSrc = fs.readFileSync(path.join(repoRoot, writeBytesRelPath), 'utf8');
const writeByteRelPath = 'stdlib/std/stdio/write/byte.nepl';
const writeByteSrc = fs.readFileSync(path.join(repoRoot, writeByteRelPath), 'utf8');
const readRelPath = 'stdlib/std/stdio/read.nepl';
const readSrc = fs.readFileSync(path.join(repoRoot, readRelPath), 'utf8');
const readBytesRelPath = 'stdlib/std/stdio/read/bytes.nepl';
const readBytesSrc = fs.readFileSync(path.join(repoRoot, readBytesRelPath), 'utf8');
const readTextRelPath = 'stdlib/std/stdio/read/text.nepl';
const readTextSrc = fs.readFileSync(path.join(repoRoot, readTextRelPath), 'utf8');
const readBufferRelPath = 'stdlib/std/stdio/read/buffer.nepl';
const readBufferSrc = fs.readFileSync(path.join(repoRoot, readBufferRelPath), 'utf8');

const code = stripNeplComments(src);
const rawCode = stripNeplComments(rawSrc);
const writeCode = stripNeplComments(writeSrc);
const writeFdCode = stripNeplComments(writeFdSrc);
const outputCode = stripNeplComments(fs.readFileSync(path.join(repoRoot, 'stdlib/std/io/write.nepl'), 'utf8'));
const platformCode = stripNeplComments(fs.readFileSync(path.join(repoRoot, 'stdlib/platforms/stdio.nepl'), 'utf8'));
const writeTextCode = stripNeplComments(writeTextSrc);
const writeBytesCode = stripNeplComments(writeBytesSrc);
const writeByteCode = stripNeplComments(writeByteSrc);
const readCode = stripNeplComments(readSrc);
const readBytesCode = stripNeplComments(readBytesSrc);
const readTextCode = stripNeplComments(readTextSrc);
const readBufferCode = stripNeplComments(readBufferSrc);

assert.doesNotMatch(
    code,
    /pub\s+#import\s+"\.\/stdio\/raw"\s+as\s+\*/,
    'std/stdio safe facade must not re-export raw stdio ABI submodule',
);
assert.match(
    code,
    /pub\s+#import\s+"\.\/stdio\/write"\s+as\s+\*/,
    'std/stdio facade must re-export stdio write submodule',
);
assert.match(
    code,
    /pub\s+#import\s+"\.\/stdio\/read"\s+as\s+\*/,
    'std/stdio facade must re-export stdio read submodule',
);

assert.doesNotMatch(
    code,
    /\bfn\s+std_(?:store|load)_i32_at\b/,
    'stdio must not reintroduce generic i32 raw-memory load/store helpers',
);

for (const helper of [
    'std_alloc',
    'std_free',
    'stdio_fd_read_mem',
    'stdio_fd_write_mem',
    'stdio_fd_write_from_result',
    '__linux_syscall_rw',
    'fd_read',
    'fd_write',
]) {
    assert.doesNotMatch(code, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must stay in stdio/raw`);
    assert.doesNotMatch(code, new RegExp(`\\b${helper}\\b`), `std/stdio safe facade must not expose raw helper ${helper}`);
}

for (const helper of [
    'stdio_fd_read_mem',
    'stdio_fd_write_mem',
    'stdio_fd_write_from_result',
]) {
    assert.doesNotMatch(
        rawCode,
        new RegExp(`\\b(?:pub\\s+)?fn\\s+${helper}\\b`),
        `${helper} must not be public or private API in stdio/raw; MemPtr fd helpers must stay inside owner-boundary modules`,
    );
}
for (const helper of [
    'stdio_fd_read_raw',
    'stdio_fd_write_raw',
]) {
    assert.match(
        rawCode,
        new RegExp(fnSignaturePattern(helper, ['i32', 'i32', 'i32', 'i32'], 'i32', { public: true, effect: 'impure' })),
        `${helper} must be the only public stdio/raw ABI wrapper shape`,
    );
}
for (const helper of ['std_alloc', 'std_free']) {
    assert.doesNotMatch(
        rawCode,
        new RegExp(`\\bfn\\s+${helper}\\b`),
        `${helper} must not be reintroduced as a unit wrapper that hides dealloc ownership`,
    );
}

for (const facade of [code, writeCode, writeFdCode]) {
    assert.doesNotMatch(
        facade,
        /\b(?:MemPtr|mem_ptr_addr|write_span|write_count|write_once|stdio_write_fd_mem_result|fd_write)\b/,
        'stdio facades must provide typed writes and keep pointer arithmetic in std/io/write',
    );
}
assert.doesNotMatch(
    outputCode,
    /\bpub\s+fn\s+\w+\b[^\n]*\bMemPtr\b/,
    'callers must not select the address and length of an output buffer separately',
);
assert.match(outputCode, /#import\s+"platforms\/stdio"\s+as\s+platform/);
assert.match(outputCode, /\bplatform::fd_write\b/);
assert.match(platformCode, /#extern\s+"wasi_snapshot_preview1"\s+"fd_write"/);
assert.match(platformCode, /#extern\s+"wasi_snapshot_preview1"\s+"fd_read"/);
for (const helper of [
    'stdio_write_mem_result',
    'stdio_write_stderr_mem_result',
    'stdio_write_mem',
    'stdio_write_stderr_mem',
]) {
    assert.doesNotMatch(code, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must not be reintroduced in std/stdio`);
    assert.doesNotMatch(writeCode, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must not be reintroduced in stdio/write`);
    assert.doesNotMatch(
        writeFdCode,
        new RegExp(`\\bfn\\s+${helper}\\b`),
        `${helper} must not exist because it exposes caller-chosen MemPtr/length pairs`,
    );
}
const checkedWrite = 'Result unit StdErrorKind';
for (const [source, name, args, result, noshadow = false] of [
    [writeFdCode, 'write_fd', ['i32', 'str'], checkedWrite],
    [writeFdCode, 'write_fd', ['i32', 'ByteBuf'], checkedWrite],
    [writeFdCode, 'write_fd', ['i32', 'i32'], checkedWrite],
    [writeFdCode, 'write_fd_prefix', ['i32', '&ByteBuilder', 'i32'], checkedWrite],
    [writeTextCode, 'write_stdout', ['str'], checkedWrite],
    [writeTextCode, 'write_stderr', ['str'], checkedWrite],
    [writeBytesCode, 'write_stdout', ['ByteBuf'], checkedWrite],
    [writeBytesCode, 'write_stderr', ['ByteBuf'], checkedWrite],
    [writeBytesCode, 'print', ['ByteBuf'], 'unit', true],
    [writeBytesCode, 'eprint', ['ByteBuf'], 'unit'],
    [writeByteCode, 'print_byte', ['i32'], 'unit'],
]) {
    const signature = fnSignaturePattern(name, args, result, { public: true, effect: 'impure', noshadow });
    assert.match(source, new RegExp(signature + '\\b'), name + ' must accept ' + args.join(' and ') + ' and return ' + result);
    const definition = new RegExp('\\bfn\\s+(?:noshadow\\s+)?' + name + '\\b');
    assert.doesNotMatch(code, definition, name + ' must stay below stdio/write');
    assert.doesNotMatch(writeCode, definition, name + ' must stay in the appropriate implementation module');
}
for (const source of [code, writeCode, writeFdCode, writeTextCode, writeBytesCode, writeByteCode]) {
    assert.doesNotMatch(source, /\bfn\s+(?:noshadow\s+)?stdio_write_\w+\b/, 'stdio must select typed writes by argument type');
}
for (const submodule of ['fd', 'text', 'bytes', 'byte']) {
    assert.match(
        writeCode,
        new RegExp(`pub\\s+#import\\s+"\\.\\/write\\/${submodule}"\\s+as\\s+@merge`),
        `std/stdio/write facade must re-export write/${submodule}`,
    );
}
assert.doesNotMatch(writeCode, /\bfn\s+/, 'std/stdio/write facade must not keep write implementation bodies');
assert.match(writeFdCode, /#import\s+"std\/io\/write"\s+as\s+\*/);
for (const type of ['str', 'ByteBuf', 'i32']) {
    assert.match(
        outputCode,
        new RegExp(fnSignaturePattern('write_all', ['i32', type], 'Result unit WriteError', { effect: 'impure' })),
        'write_all must accept ' + type + ' without an independent byte count',
    );
}
assert.match(outputCode, new RegExp(fnSignaturePattern(
    'write_prefix', ['i32', '&ByteBuilder', 'i32'], 'Result unit WriteError', { effect: 'impure' },
)));
assert.match(outputCode, new RegExp(fnSignaturePattern(
    'drain', ['ByteBuilder', 'i32'], 'Result ByteBuilder ByteBuilderError', { effect: 'impure' },
)));
assert.match(outputCode, /#import\s+"alloc\/io\/bytebuf"\s+as\s+\*/);
assert.match(outputCode, /#import\s+"alloc\/io\/bytebuilder\/types"\s+as\s+\*/);
assert.doesNotMatch(outputCode, /#import\s+"(?:alloc\/io|std\/stdio|std\/fs)"\s/);
assert.doesNotMatch(
    writeBytesCode,
    /#import\s+"alloc\/io"\s+as\s+\*/,
    'std/stdio/write/bytes must import ByteBuf from the direct bytebuf submodule instead of alloc/io root',
);
assert.match(
    writeBytesCode,
    /#import\s+"alloc\/io\/bytebuf"\s+as\s+\*/,
    'std/stdio/write/bytes must import ByteBuf from the direct bytebuf submodule',
);
assert.match(outputCode, /\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+(?:12|13|24):/u, 'scratch storage must have an owner');
assert.match(outputCode, /\bdealloc_region\s+scratch\b/);
assert.doesNotMatch(
    outputCode,
    /\b(?:alloc_ptr|dealloc_ptr|dealloc_raw|std_free|region_new|mem_ptr_wrap)\b/,
    'an address view must not be converted into an owner for cleanup',
);
assert.match(
    writeTextCode,
    /\bwrite_fd\s+1\s+s\b[\s\S]*\bwrite_fd\s+2\s+s\b/,
    'stdio text writes must derive their MemPtr/len pair through the typed str wrapper',
);
assert.doesNotMatch(
    writeTextCode,
    /\b(?:stdio_write_mem_result|stdio_write_stderr_mem_result|string_data_ptr|string_storage::string_data_ptr)\b/,
    'stdio text writes must not reconstruct raw string spans outside write/fd',
);
assert.match(
    writeBytesCode,
    /\bwrite_fd\s+1\s+bytes\b[\s\S]*\bwrite_fd\s+2\s+bytes\b/,
    'stdio ByteBuf writes must consume the ByteBuf through the typed fd wrapper',
);
assert.doesNotMatch(
    writeBytesCode,
    /\b(?:stdio_write_mem_result|stdio_write_stderr_mem_result|ptr|data_ptr)\b/,
    'stdio ByteBuf writes must not expose raw ByteBuf pointers outside write/fd',
);
assert.match(
    writeByteCode,
    /\bwrite_fd\s+1\s+b\b/,
    'print_byte must use the typed one-byte fd wrapper',
);
assert.doesNotMatch(
    writeByteCode,
    /\b(?:alloc_region|region_ptr|stdio_write_mem|stdio_write_fd_mem_result)\b/,
    'print_byte must not own raw scratch allocation or call the raw fd span helper directly',
);

for (const helper of [
    'stdio_fd_read_into_result',
    'stdio_discard_read_buffer',
    'stdio_finish_read_buffer',
]) {
    assert.doesNotMatch(code, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must stay below stdio/read`);
    assert.doesNotMatch(readCode, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must stay in stdio/read/buffer`);
    assert.doesNotMatch(readBytesCode, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must stay in stdio/read/buffer`);
    assert.doesNotMatch(readTextCode, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must stay in stdio/read/buffer`);
    assert.match(readBufferCode, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must exist in stdio/read/buffer`);
}
assert.doesNotMatch(
    readBufferCode,
    /\bpub\s+fn\s+stdio_fd_read_into_result\b/,
    'stdio_fd_read_into_result must not be public because raw MemPtr fd_read spans must stay inside read/buffer',
);
assert.doesNotMatch(
    readBufferCode,
    /\b(?:pub\s+)?fn\s+stdio_fd_read_region_slice_result\b/,
    'stdio read buffer must not expose a lower-level fd_read wrapper that accepts caller-selected buffer slices',
);
assert.match(
    readBufferCode,
    new RegExp(fnSignaturePattern('stdio_read_all_buffer_result', [], 'Result ByteBuf StdErrorKind', { public: true, effect: 'impure' })),
    'stdio read buffer must expose the high-level read-all ByteBuf boundary',
);
assert.match(
    readBufferCode,
    new RegExp(fnSignaturePattern('stdio_read_line_buffer_result', [], 'Result ByteBuf StdErrorKind', { public: true, effect: 'impure' })),
    'stdio read buffer must expose the high-level read-line ByteBuf boundary',
);
assert.match(
    readBufferCode,
    /\bfn\s+stdio_read_all_buffer_result\b[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+8:[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+4:[\s\S]*\bmatch\s+realloc_region_bytes_keep\s+buf_region\s+new_cap:[\s\S]*\bstdio_fd_read_into_result\b[\s\S]*\bmatch\s+dealloc_region\s+nread_region[\s\S]*\bmatch\s+dealloc_region\s+iov_region[\s\S]*\bstdio_finish_read_buffer\b/,
    'read-all buffer boundary must own fd_read scratch allocation, growth, cleanup, and exact-size ByteBuf finalization',
);
assert.match(
    readBufferCode,
    /\bfn\s+stdio_fd_read_into_result\b[\s\S]*\bplatform::fd_read\s+fd\s+iov_raw\s+1\s+nread_raw\b/,
    'stdio fd_read raw layout helper must call the raw ABI using raw addresses derived inside read/buffer owner boundary',
);
assert.doesNotMatch(
    readBufferCode,
    /\bstdio_fd_read_mem\b/,
    'stdio read buffer must not depend on a public MemPtr fd_read wrapper in stdio/raw',
);
assert.match(
    readBufferCode,
    /\bfn\s+read_line_byte\b[\s\S]*\bstdio_fd_read_into_result\s+0\s+iov\s+nread\s+slot\s+1\b[\s\S]*\bload\s+slot\b/,
    'line reads must inspect one validated byte at a time without consuming the next line',
);
assert.match(
    readBufferCode,
    /\bfn\s+read_line_bytes\b[\s\S]*\brealloc_region_bytes_keep\s+region\s+next\b[\s\S]*\bregion_realloc_error_region\s+e\b[\s\S]*\bstdio_discard_read_buffer\s+region\s+e\b[\s\S]*\bstdio_finish_read_buffer\s+region\s+size\b/,
    'line growth must recover the region after a failed allocation and consume it on both exit paths',
);
assert.match(
    readBufferCode,
    /\bfn\s+read_line_buffer\b[\s\S]*\balloc_region\s+13\b[\s\S]*\bread_line_bytes\s+whole_line\s+iov\s+nread\s+probe\b[\s\S]*\bdealloc_region\s+scratch\b/,
    'the iovec, read count and boundary byte must share a scratch region released after the read',
);
assert.match(
    readBufferCode,
    /\bfn\s+stdio_read_complete_line_buffer_result\b[\s\S]*\bread_line_buffer\s+true\b[\s\S]*\bfn\s+stdio_read_line_buffer_result\b[\s\S]*\bread_line_buffer\s+false\b/,
    'text and bounded byte reads must retain distinct stopping conditions',
);

assert.match(
    readCode,
    /pub\s+#import\s+"\.\/read\/bytes"\s+as\s+@merge/,
    'std/stdio/read facade must re-export read/bytes',
);
assert.match(
    readCode,
    /pub\s+#import\s+"\.\/read\/text"\s+as\s+@merge/,
    'std/stdio/read facade must re-export read/text',
);
assert.doesNotMatch(
    readCode,
    /\bfn\s+/,
    'std/stdio/read facade must not keep read implementation bodies',
);
assert.match(
    readBytesCode,
    /#import\s+"\.\/buffer"\s+as\s+\*/,
    'std/stdio/read/bytes must depend on read/buffer boundary helpers',
);
assert.doesNotMatch(
    readBufferSrc,
    /#import\s+"alloc\/io"\s+as\s+\*/,
    'std/stdio/read/buffer must import ByteBuf helpers from alloc/io/bytebuf instead of the alloc/io root facade',
);
assert.match(
    readBufferCode,
    /#import\s+"alloc\/io\/bytebuf"\s+as\s+\*/,
    'std/stdio/read/buffer must import ByteBuf helpers from the direct bytebuf submodule',
);
assert.doesNotMatch(
    readBufferSrc,
    /#import\s+"core\/mem"\s+as\s+\*/,
    'std/stdio/read/buffer must import direct core/mem submodules for region and pointer helpers',
);
for (const memSubmodule of ['layout', 'pointer/region', 'pointer/scalar', 'pointer/view', 'types']) {
    assert.match(
        readBufferCode,
        new RegExp(`#import\\s+"core\\/mem\\/${memSubmodule}"\\s+as\\s+\\*`),
        `std/stdio/read/buffer must import core/mem/${memSubmodule} directly`,
    );
}
assert.match(
    readBufferCode,
    /#import\s+"platforms\/stdio"\s+as\s+platform/,
    'the read boundary must share the platform ABI with std/io/write',
);
assert.doesNotMatch(
    readBufferCode,
    /#import\s+"core\/mem\/pointer\/alloc"\s+as\s+\*/,
    'std/stdio/read/buffer must not import low-level MemPtr owner allocation wrappers',
);
assert.match(
    readBufferCode,
    new RegExp(fnSignaturePattern('stdio_discard_read_buffer', ['RegionToken u8', 'StdErrorKind'], 'Result ByteBuf StdErrorKind', { effect: 'impure' })),
    'stdio read discard helper must consume a RegionToken owner, not a MemPtr owner',
);
assert.match(
    readBufferCode,
    new RegExp(fnSignaturePattern('stdio_finish_read_buffer', ['RegionToken u8', 'i32'], 'Result ByteBuf StdErrorKind', { effect: 'impure' })),
    'stdio read finish helper must consume a RegionToken owner, not a MemPtr owner',
);
assert.match(
    readBufferCode,
    /\bmatch\s+realloc_region_bytes_keep\s+region\s+data_len:/,
    'stdio read finish helper must shrink through owner-preserving RegionToken realloc',
);
assert.match(
    readTextCode,
    /#import\s+"\.\/buffer"\s+as\s+\*/,
    'std/stdio/read/text must depend on read/buffer boundary helpers',
);
assert.match(
    readTextCode,
    /#import\s+"\.\/bytes"\s+as\s+\*/,
    'std/stdio/read/text must build on read/bytes for read_all text conversion',
);
assert.doesNotMatch(
    readTextSrc,
    /#import\s+"std\/text"\s+as\s+\*/,
    'stdio must obtain text conversion directly from alloc/io/bytebuf',
);
assert.match(
    readTextCode,
    /#import\s+"alloc\/io\/bytebuf"\s+as\s+\*/,
    'stdio must import ByteBuf and both from_utf8 overloads together',
);
assert.doesNotMatch(
    readBytesSrc,
    /#import\s+"alloc\/io"\s+as\s+\*/,
    'std/stdio/read/bytes must import ByteBuf helpers from alloc/io/bytebuf instead of the alloc/io root facade',
);
assert.match(
    readBytesCode,
    /#import\s+"alloc\/io\/bytebuf"\s+as\s+\*/,
    'std/stdio/read/bytes must import ByteBuf helpers from the direct bytebuf submodule',
);
assert.doesNotMatch(
    readTextSrc,
    /#import\s+"alloc\/io"\s+as\s+\*/,
    'std/stdio/read/text must import ByteBuf helpers from alloc/io/bytebuf instead of the alloc/io root facade',
);
assert.match(
    readTextCode,
    /#import\s+"alloc\/io\/bytebuf"\s+as\s+\*/,
    'std/stdio/read/text must import ByteBuf helpers from the direct bytebuf submodule',
);

for (const helper of [
    'stdio_read_all_bytes_result',
    'stdio_read_all_bytes',
]) {
    assert.doesNotMatch(code, new RegExp(`\\bfn\\s+(?:noshadow\\s+)?${helper}\\b`), `${helper} must stay in stdio/read`);
    assert.doesNotMatch(readCode, new RegExp(`\\bfn\\s+(?:noshadow\\s+)?${helper}\\b`), `${helper} must stay in stdio/read/bytes`);
    assert.match(readBytesCode, new RegExp(`\\bfn\\s+(?:noshadow\\s+)?${helper}\\b`), `${helper} must exist in stdio/read/bytes`);
    assert.doesNotMatch(readTextCode, new RegExp(`\\bfn\\s+(?:noshadow\\s+)?${helper}\\b`), `${helper} must not be duplicated in stdio/read/text`);
}

for (const helper of [
    'stdio_read_all_text_result',
    'read_all',
    'stdio_read_line_result',
    'read_line',
]) {
    assert.doesNotMatch(code, new RegExp(`\\bfn\\s+(?:noshadow\\s+)?${helper}\\b`), `${helper} must stay in stdio/read/text`);
    assert.doesNotMatch(readCode, new RegExp(`\\bfn\\s+(?:noshadow\\s+)?${helper}\\b`), `${helper} must stay in stdio/read/text`);
    assert.match(readTextCode, new RegExp(`\\bfn\\s+(?:noshadow\\s+)?${helper}\\b`), `${helper} must exist in stdio/read/text`);
    assert.doesNotMatch(readBytesCode, new RegExp(`\\bfn\\s+(?:noshadow\\s+)?${helper}\\b`), `${helper} must not be duplicated in stdio/read/bytes`);
}

const readAllMatch = readBytesCode.match(
    new RegExp(`${fnSignaturePattern('stdio_read_all_bytes_result', [], 'Result ByteBuf StdErrorKind', { effect: 'impure' })}\\s+\\\\void:([\\s\\S]*?)\\n(?:pub\\s+)?fn\\s+stdio_read_all_bytes\\s+`),
);
assert.ok(readAllMatch, 'stdio_read_all_bytes_result body must be found');
assert.match(
    readAllMatch[1],
    /\bstdio_read_all_buffer_result\b/,
    'read_all bytes facade must delegate to the high-level stdio read buffer boundary',
);
assert.doesNotMatch(
    readAllMatch[1],
    /\b(?:stdio_fd_read_into_result|mem_ptr_add|region_ptr|alloc_region|realloc_region_bytes_keep|dealloc_region)\b/,
    'read_all bytes facade must not reconstruct fd_read scratch, raw views, or buffer ownership outside read/buffer',
);
assert.doesNotMatch(
    readAllMatch[1],
    /\b(?:alloc_ptr|realloc_ptr|dealloc_ptr|mem_ptr_addr|(?:load|store)(?:_i32)?)\b/,
    'read_all must not directly own low-level MemPtr allocation or raw layout operations',
);
assert.doesNotMatch(
    readTextCode,
    /#import\s+"core\/mem\/pointer\/alloc"\s+as\s+\*/,
    'std/stdio/read/text must not import low-level MemPtr owner allocation wrappers',
);
assert.doesNotMatch(
    readTextCode,
    /#import\s+"core\/mem\/raw"\s+as\s+\*/,
    'std/stdio/read/text must not import raw memory after read_line moves to RegionToken and checked scalar access',
);
assert.match(
    readTextCode,
    new RegExp(`${fnSignaturePattern('stdio_read_line_result', [], 'Result str StdErrorKind', { effect: 'impure' })}\\s+\\\\void:[\\s\\S]*\\bmatch\\s+stdio_read_complete_line_buffer_result\\b[\\s\\S]*\\bfrom_utf8\\s+bytes\\b`),
    'stdio_read_line_result must delegate raw line reading to read/buffer and only perform UTF-8 conversion',
);
assert.doesNotMatch(
    readTextCode,
    /\b(?:stdio_fd_read_into_result|stdio_fd_read_region_slice_result|alloc_region|dealloc_region|region_ptr|mem_ptr_add|(?:load|store)(?:_u8)?)\b/,
    'read/text must not own fd_read scratch, raw views, or byte inspection after read_line moves to read/buffer',
);

assert.match(
    readTextCode,
    new RegExp(`${fnSignaturePattern('stdio_read_all_text_result', [], 'Result str StdErrorKind', { effect: 'impure' })}\\s+\\\\void:[\\s\\S]*stdio_read_all_bytes_result[\\s\\S]*from_utf8`),
    'stdio_read_all_text_result must convert the read/bytes result through alloc/io/bytebuf',
);

const readLineMatch = readTextCode.match(
    new RegExp(`${fnSignaturePattern('read_line', [], 'str', { effect: 'impure', noshadow: true })}\\s+\\\\void:([\\s\\S]*?)$`),
);
assert.ok(readLineMatch, 'read_line body must be found');
const readLineBody = readLineMatch[1];
assert.match(
    readLineBody,
    /\bmatch\s+stdio_read_line_result\b/,
    'read_line facade must delegate to stdio_read_line_result',
);

for (const pattern of [
    /\balloc_ptr\b/,
    /\bdealloc_ptr\b/,
    /\bstd_alloc\b/,
    /\bstd_free\b/,
    /\bstring_from_addr_unchecked\b/,
    /\bfd_read\b/,
    /\bstore(?:_i32)?\b/,
    /\bload(?:_i32)?\b/,
]) {
    assert.doesNotMatch(
        readLineBody,
        pattern,
        'read_line facade must not rebuild raw string or WASI scratch handling inline',
    );
}

console.log('stdlib stdio read boundary regression passed');
