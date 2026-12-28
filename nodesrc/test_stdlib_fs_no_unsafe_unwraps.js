#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { legacyTypeSyntaxView, fnSignaturePattern, stripNeplComments } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const relPaths = [
    'stdlib/core/fs/path.nepl',
    'stdlib/alloc/fs/path.nepl',
    'stdlib/alloc/fs/path/ranges.nepl',
    'stdlib/std/fs.nepl',
    'stdlib/std/fs/constants.nepl',
    'stdlib/std/fs/error.nepl',
    'stdlib/std/fs/path.nepl',
    'stdlib/std/fs/path/entry.nepl',
    'stdlib/std/fs/path/normalize.nepl',
    'stdlib/std/fs/path/normalize/build.nepl',
    'stdlib/std/fs/path/normalize/range_stack.nepl',
    'stdlib/std/fs/path/normalize/validate.nepl',
    'stdlib/std/fs/raw.nepl',
    'stdlib/std/fs/raw/wasi.nepl',
    'stdlib/std/fs/raw/llvm.nepl',
    'stdlib/std/fs/fd.nepl',
    'stdlib/std/fs/stat.nepl',
    'stdlib/std/fs/dir.nepl',
    'stdlib/std/fs/dir/open.nepl',
    'stdlib/std/fs/dir/read_fd.nepl',
    'stdlib/std/fs/dir/path.nepl',
    'stdlib/std/fs/bytes.nepl',
    'stdlib/std/fs/read.nepl',
    'stdlib/std/fs/read/fd.nepl',
    'stdlib/std/fs/read/path.nepl',
    'stdlib/std/fs/write.nepl',
    'stdlib/std/fs/write/fd.nepl',
    'stdlib/std/fs/write/path.nepl',
];

function source(relPath) {
    return fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
}

function implementation(relPath) {
    return legacyTypeSyntaxView(sourceByPath.get(relPath));
}

const sourceByPath = new Map(relPaths.map((relPath) => [relPath, source(relPath)]));
const codeByPath = new Map(relPaths.map((relPath) => [relPath, implementation(relPath)]));
const combinedCode = [...codeByPath.values()].join('\n');
const facadeCode = codeByPath.get('stdlib/std/fs.nepl');
const errorCode = codeByPath.get('stdlib/std/fs/error.nepl');
const sharedPathCode = stripNeplComments(sourceByPath.get('stdlib/alloc/fs/path.nepl'));
const inspectCode = stripNeplComments(sourceByPath.get('stdlib/core/fs/path.nepl'));
const rangeCode = stripNeplComments(sourceByPath.get('stdlib/alloc/fs/path/ranges.nepl'));
const normalizeSource = stripNeplComments(sourceByPath.get('stdlib/std/fs/path/normalize.nepl'));
const pathCode = codeByPath.get('stdlib/std/fs/path.nepl');
const pathEntryCode = codeByPath.get('stdlib/std/fs/path/entry.nepl');
const pathNormalizeCode = codeByPath.get('stdlib/std/fs/path/normalize.nepl');
const pathNormalizeBuildCode = codeByPath.get('stdlib/std/fs/path/normalize/build.nepl');
const pathNormalizeRangeStackCode = codeByPath.get('stdlib/std/fs/path/normalize/range_stack.nepl');
const pathNormalizeValidateCode = stripNeplComments(sourceByPath.get('stdlib/std/fs/path/normalize/validate.nepl'));
const rawCode = codeByPath.get('stdlib/std/fs/raw.nepl');
const rawLlvmCode = stripNeplComments(source('stdlib/platforms/linux/fs.nepl'));
const fdCode = codeByPath.get('stdlib/std/fs/fd.nepl');
const statCode = codeByPath.get('stdlib/std/fs/stat.nepl');
const dirCode = codeByPath.get('stdlib/std/fs/dir.nepl');
const dirOpenCode = codeByPath.get('stdlib/std/fs/dir/open.nepl');
const dirReadFdCode = codeByPath.get('stdlib/std/fs/dir/read_fd.nepl');
const dirPathCode = codeByPath.get('stdlib/std/fs/dir/path.nepl');
const readCode = codeByPath.get('stdlib/std/fs/read.nepl');
const readFdCode = codeByPath.get('stdlib/std/fs/read/fd.nepl');
const readPathCode = codeByPath.get('stdlib/std/fs/read/path.nepl');
const writeCode = codeByPath.get('stdlib/std/fs/write.nepl');
const writeFdCode = codeByPath.get('stdlib/std/fs/write/fd.nepl');
const writePathCode = codeByPath.get('stdlib/std/fs/write/path.nepl');
const removedRawFdIoPath = path.join(repoRoot, 'stdlib/std/fs/raw/fd_io.nepl');

const forbidden = [
    /\bunwrap\b/,
    /\bunwrap_ok\b/,
    /\bunwrap_err\b/,
    /\buwok\b/,
    /\buwerr\b/,
];

for (const pattern of forbidden) {
    for (const [relPath, code] of codeByPath) {
        assert.doesNotMatch(code, pattern, `${relPath} must not use unsafe unwrap helpers in implementation code`);
    }
}

for (const [relPath, code] of codeByPath) {
    const lines = code.split(/\r?\n/);
    for (let i = 0; i < lines.length; i += 1) {
        const declaration = lines[i].match(/^\s*pub\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)\b/);
        if (!declaration || !/\bResult<[\s\S]*,i32>>/.test(lines[i])) {
            continue;
        }
        const name = declaration[1];
        assert.match(
            name,
            /(?:_raw_errno|_errno|_errno_result)$|^__/,
            `${relPath}:${i + 1} public fs APIs returning raw i32 errors must be explicitly named as raw/errno compatibility boundaries`,
        );
    }
}

for (const [relPath, code] of sourceByPath) {
    const lines = code.split(/\r?\n/);
    for (let i = 0; i < lines.length; i += 1) {
        const declaration = lines[i].match(/^\s*pub\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)\b/);
        if (!declaration || !/\bResult\b[^\n\\]*\bi32\s+\\/.test(lines[i])) {
            continue;
        }
        const name = declaration[1];
        assert.match(
            name,
            /(?:_raw_errno|_errno|_errno_result)$|^__/,
            `${relPath}:${i + 1} current-syntax public fs APIs returning raw i32 errors must be explicitly named as raw/errno compatibility boundaries`,
        );
    }
}

for (const [relPath, code] of codeByPath) {
    const lines = code.split(/\r?\n/);
    for (let i = 0; i < lines.length; i += 1) {
        if (!/#intrinsic\s+"unreachable"/.test(lines[i])) {
            continue;
        }
        const window = lines.slice(Math.max(0, i - 5), i + 1).join('\n');
        assert.match(
            window,
            /\bmatch\s+dealloc_ptr<[^>]+>\s+[^\n]+:[\s\S]*\bResult::Err\s+_:/,
            `${relPath}:${i + 1} may only use unreachable as a typed dealloc_ptr owner-cleanup invariant`,
        );
    }
}

assert.match(facadeCode, /pub\s+#import\s+"\.\/fs\/constants"\s+as\s+\*/, 'std/fs facade must re-export constants submodule');
assert.match(facadeCode, /pub\s+#import\s+"\.\/fs\/error"\s+as\s+\*/, 'std/fs facade must re-export typed error submodule');
assert.match(facadeCode, /pub\s+#import\s+"\.\/fs\/path"\s+as\s+\*/, 'std/fs facade must re-export path submodule');
assert.doesNotMatch(facadeCode, /pub\s+#import\s+"\.\/fs\/raw"\s+as\s+\*/, 'std/fs safe facade must not re-export raw syscall submodule');
assert.match(facadeCode, /pub\s+#import\s+"\.\/fs\/fd"\s+as\s+\*/, 'std/fs facade must re-export fd submodule');
assert.match(facadeCode, /pub\s+#import\s+"\.\/fs\/stat"\s+as\s+\*/, 'std/fs facade must re-export stat submodule');
assert.match(facadeCode, /pub\s+#import\s+"\.\/fs\/dir"\s+as\s+\*/, 'std/fs facade must re-export dir submodule');
assert.match(facadeCode, /pub\s+#import\s+"\.\/fs\/bytes"\s+as\s+\*/, 'std/fs facade must re-export bytes submodule');
assert.match(facadeCode, /pub\s+#import\s+"\.\/fs\/read"\s+as\s+\*/, 'std/fs facade must re-export read submodule');
assert.match(facadeCode, /pub\s+#import\s+"\.\/fs\/write"\s+as\s+\*/, 'std/fs facade must re-export write submodule');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_normalize_relative\b/, 'std/fs facade must not inline path normalization helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_path_has_forbidden_host_byte\b/, 'std/fs facade must not inline path validation helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_fd_read_into_result\b/, 'std/fs facade must not inline raw fd read helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_finish_read_buffer\b/, 'std/fs facade must not inline raw read buffer finish helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_open_with_flags\b/, 'std/fs facade must not inline fd open helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_close\b/, 'std/fs facade must not inline fd close helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_path_filetype\b/, 'std/fs facade must not inline stat helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_exists\b/, 'std/fs facade must not inline existence helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_read_dir_fd\b/, 'std/fs facade must not inline directory listing helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_open_dir\b/, 'std/fs facade must not inline directory open helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_std_error_to_errno\b/, 'std/fs facade must not inline fs errno conversion helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_bytes_to_string_result\b/, 'std/fs facade must not inline ByteBuf conversion helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_read_fd_bytes\b/, 'std/fs facade must not inline fd read helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_read(?:_checked|_errno)?\b/, 'std/fs facade must not inline path read helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_write_fd_bytes\b/, 'std/fs facade must not inline fd write helpers');
assert.doesNotMatch(facadeCode, /\bfn\s+fs_write(?:_errno)?\b/, 'std/fs facade must not inline path write helpers');
assert.match(errorCode, /\bpub\s+enum\s+FsOperation\b[\s\S]*\bOpenWithFlags\b[\s\S]*\bOpenDir\b[\s\S]*\bReadDirFd\b[\s\S]*\bCloseAfterReadDir\b[\s\S]*\bNormalizePath\b[\s\S]*\bSortEntries\b/, 'std/fs/error must identify lower filesystem failures as typed operations');
assert.match(errorCode, /\bpub\s+enum\s+FsErrorKind\b[\s\S]*\bInvalidUtf8\b[\s\S]*\bOutOfMemory\b[\s\S]*\bNotCapable\b/, 'std/fs/error must expose typed filesystem error kinds');
assert.match(errorCode, /\bpub\s+struct\s+FsError\b[\s\S]*\boperation\s+<FsOperation>[\s\S]*\bkind\s+<FsErrorKind>[\s\S]*\berrno\s+<Option<i32>>/, 'std/fs/error must store operation, kind, and optional errno as structured payload');
assert.match(errorCode, /\bfn\s+fs_error_to_errno\b[\s\S]*\bmatch\s+fs_error_errno\s+&err\b[\s\S]*\bfs_errno_ilseq\b/, 'errno projection must be an explicit compatibility function on FsError');
assert.doesNotMatch(combinedCode, /\bfs_std_error_to_errno\b/, 'std/fs must not keep the old StdErrorKind-to-errno flattening helper');
for (const helper of ['path_open_status', 'wasi_path_open', 'wasi_path_filestat_get', 'wasi_fd_read', 'wasi_fd_write', 'wasi_fd_readdir', '__linux_syscall_openat_path', '__linux_syscall_rw', 'fs_fd_read_into_result', 'fs_fd_write_from_result']) {
    assert.doesNotMatch(facadeCode, new RegExp(`\\b${helper}\\b`), `std/fs safe facade must not expose raw helper ${helper}`);
}
for (const [relPath, code] of [
    ['stdlib/std/fs/fd.nepl', fdCode],
    ['stdlib/std/fs/stat.nepl', statCode],
    ['stdlib/std/fs/dir/read_fd.nepl', dirReadFdCode],
    ['stdlib/std/fs/read/fd.nepl', readFdCode],
]) {
    assert.match(code, /#import\s+"std\/fs\/raw"\s+as\s+\*/, `${relPath} must import std/fs/raw explicitly when crossing the raw ABI boundary`);
}

const fdSource = stripNeplComments(sourceByPath.get('stdlib/std/fs/fd.nepl'));
assert.match(fdSource, /\bpub\s+fn\s+fs_open_with_flags\b[\s\S]*?\bmatch\s+fs_normalize_relative\s+path:[\s\S]*?\bResult::Ok\s+normalized:[\s\S]*?\bfs_open_normalized\s+normalized\s+oflags\s+rights\b/, 'file and directory opens must share the relative path check before passing flags to the host');
assert.equal(fdSource.match(/\bpath_open_status\b/g)?.length, 1, 'only one host path_open boundary is permitted');
assert.equal(fdSource.match(/\bfs_open_normalized\b/g)?.length, 2, 'only the checked entry point may call the private host boundary');
assert.match(fdSource, /^fn\s+fs_open_normalized\b[\s\S]*?\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+4[\s\S]*?\blet\s+fd_out_buf\s+%MemPtr\s+u8\s+region_ptr\s+&fd_out_region[\s\S]*?\bmem_ptr_addr\s+string_data_ptr\s+path\s+let\s+path_len\s+%i32\s+text::len\s+path\s+match\s+path_open_status\s+3\s+0\s+path_ptr\s+path_len\s+oflags\s+rights\s+rights\s+0\s+fd_out_raw[\s\S]*?\bmatch\s+dealloc_region\s+fd_out_region/m, 'path_open must use the same normalized UTF-8 string for address and length and retain ownership of fd_out scratch');
// Numeric compatibility APIs project the cause only after the typed operation has completed.
function checkProjection(source, name, args) {
    const declaration = new RegExp('^pub\\s+fn\\s+' + name + '_raw_errno\\b[^\\n]*(?:\\n[ \\t]+[^\\n]*)*', 'm');
    const body = source.match(declaration);
    assert.ok(body, 'missing numeric adapter for ' + name);
    const call = ['map_err', name, ...args, 'fs_error_to_errno'].join('\\s+');
    assert.match(body[0], new RegExp(':\\s+' + call + '\\s*$'), name + ' must project the typed failure once');
}
checkProjection(fdSource, 'fs_open_with_flags', ['path', 'oflags', 'rights']);
checkProjection(fdSource, 'fs_open_read', ['path']);
checkProjection(fdSource, 'fs_open_write', ['path']);
assert.match(fdSource, /\bfs_error_from_errno\s+FsOperation::OpenWithFlags\s+WasiErrno\s+errno\b/);
assert.match(fdSource, /\bfs_error_from_errno\s+FsOperation::CloseFd\s+WasiErrno\s+e\b/);
for (const operation of ['OpenRead', 'OpenWrite']) {
    assert.match(fdSource, new RegExp('\\bfs_error_with_operation\\s+FsOperation::' + operation + '\\s+e\\b'));
}
assert.doesNotMatch(fdCode, /\b(?:alloc_ptr|realloc_ptr|dealloc_ptr)\b/, 'std/fs/fd must not use MemPtr as a scratch free-obligation owner');
assert.match(stripNeplComments(sourceByPath.get('stdlib/std/fs/stat.nepl')), /\bfn\s+fs_path_filetype_normalized\b[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+64[\s\S]*\blet\s+stat_buf\s+%MemPtr\s+u8\s+region_ptr\s+&stat_region[\s\S]*\bwasi_path_filestat_get\b[\s\S]*\bmatch\s+dealloc_region\s+stat_region/, 'fs stat out buffer must be owned by RegionToken and keep filestat raw layout local');
assert.match(statCode, /\bpub\s+fn\s+fs_path_filetype\b[\s\S]*\bfs_normalize_relative\s+path[\s\S]*\bfs_path_filetype_normalized\s+stat_path/, 'fs path filetype API must normalize paths before entering the raw stat boundary');
checkProjection(stripNeplComments(sourceByPath.get('stdlib/std/fs/stat.nepl')), 'fs_path_filetype', ['path']);
assert.match(statCode, /\bfs_error_from_errno\s+FsOperation::PathFileType\s+WasiErrno\s+errno\b/);
assert.doesNotMatch(statCode, /\b(?:alloc_ptr|realloc_ptr|dealloc_ptr)\b/, 'std/fs/stat must not use MemPtr as a scratch free-obligation owner');

assert.match(readCode, /pub\s+#import\s+"std\/fs\/read\/fd"\s+as\s+\*/, 'std/fs/read facade must re-export fd read helper submodule');
assert.match(readCode, /pub\s+#import\s+"std\/fs\/read\/path"\s+as\s+\*/, 'std/fs/read facade must re-export path read helper submodule');
assert.doesNotMatch(readCode, /^\s*(fn|struct|impl)\s/m, 'std/fs/read root must stay a facade without implementation bodies');
const readFdSource = stripNeplComments(sourceByPath.get('stdlib/std/fs/read/fd.nepl'));
assert.match(readFdSource, new RegExp(String.raw`\bfn\s+fs_read_fd_bytes\b[\s\S]*\blet\s+mut\s+([A-Za-z_][A-Za-z0-9_]*)\s+%i32\s+65536[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+\1[\s\S]*\blet\s+mut\s+buf_region\s+%RegionToken\s+u8[\s\S]*\bmatch\s+realloc_region_bytes_keep\s+buf_region\s+new_cap:[\s\S]*\bfs_fd_read_into_result\b[\s\S]*\bmatch\s+dealloc_region\s+nread_region[\s\S]*\bmatch\s+dealloc_region\s+iov_region[\s\S]*\bfs_finish_read_buffer\s+buf_region\s+read_len\b`), 'fd read loop must own growable buffer and scratch through RegionToken in std/fs/read/fd');
checkProjection(readFdSource, 'fs_read_fd_bytes', ['fd']);
assert.match(readFdSource, /\bfs_error_from_errno\s+FsOperation::ReadFd\s+WasiErrno\s+errno\b/);
assert.match(readFdSource, /\bfs_error_from_std_error\s+FsOperation::ReadFd\s+StdErrorKind::OutOfMemory\b/);
assert.doesNotMatch(readFdCode, /\bpub\s+fn\s+fs_fd_read_into_result\b/, 'raw fd_read MemPtr helper must stay private inside std/fs/read/fd');
assert.match(readFdCode, /\bfn\s+fs_fd_read_into_result\b[\s\S]*\bstore_i32\s+iov_raw\s+data_raw[\s\S]*\bwasi_fd_read\s+fd\s+iov_raw\s+1\s+nread_raw[\s\S]*\bload_i32\s+nread_raw/, 'fd read scratch initialization must stay inside the std/fs/read/fd owner boundary');
assert.match(readFdSource, /\bfn\s+fs_discard_read_buffer\s+%impure\s+fn\s+RegionToken\s+u8\s+impure\s+fn\s+FsError\s+Result\s+ByteBuf\s+FsError\b/, 'fs read discard helper must consume a RegionToken owner, not a MemPtr owner');
assert.match(readFdSource, /\bfn\s+fs_finish_read_buffer\s+%impure\s+fn\s+RegionToken\s+u8\s+impure\s+fn\s+i32\s+Result\s+ByteBuf\s+FsError\b[\s\S]*\bmatch\s+realloc_region_bytes_keep\s+region\s+data_len:[\s\S]*\bio_bytebuf_finish_region\b/, 'ByteBuf finish ownership normalization must stay on the RegionToken owner boundary in std/fs/read/fd');
assert.doesNotMatch(readFdCode, /#import\s+"core\/mem\/pointer\/alloc"\s+as\s+\*/, 'std/fs/read/fd must not import low-level MemPtr owner allocation wrappers');
assert.doesNotMatch(readFdCode, /\b(?:alloc_ptr|realloc_ptr|dealloc_ptr)\b/, 'std/fs/read/fd must not use MemPtr as a read buffer or scratch free-obligation owner');
// Match one declaration at a time so an adjacent overload cannot satisfy a missing check.
function pathFunction(module, name, params, result) {
    const code = stripNeplComments(sourceByPath.get(`stdlib/std/fs/${module}/path.nepl`));
    const signature = fnSignaturePattern(name, params, result, { public: true, effect: 'impure' });
    const pattern = new RegExp(signature + '\\s+\\\\');
    const bodies = code.match(/^pub\s+fn\s+[^\n]+(?:\n[ \t]+[^\n]*)*/gm) || [];
    const matches = bodies.filter(body => pattern.test(body));
    assert.equal(matches.length, 1, `expected one definition of ${name} for ${params} returning ${result}`);
    return matches[0];
}

assert.doesNotMatch(combinedCode, /\bfs_(?:read|write)_to_(?:bytes|string)(?:_checked)?(?:_errno)?\b/);
const readBytes = pathFunction('read', 'fs_read', ['str'], 'Result ByteBuf FsError');
assert.match(readBytes, /fs_open_read\s+path[\s\S]*fs_read_fd_bytes\s+fd[\s\S]*fs_close_raw_errno\s+fd/);
assert.match(readBytes, /Result::Err\s+close_errno:\s+free\s+bytes\s+Result::Err\s+fs_error_from_errno\s+FsOperation::CloseAfterRead\s+WasiErrno\s+close_errno/);
assert.match(readBytes, /Result::Err\s+read_error:[\s\S]*fs_close_raw_errno\s+fd[\s\S]*Result::Err\s+read_error\b/);
for (const [name, convert] of [['fs_read', 'fs_bytes_to_string_result'], ['fs_read_checked', 'fs_bytes_to_utf8_string_result']]) {
    const readText = pathFunction('read', name, ['str'], 'Result str FsError');
    assert.match(readText, /match\s+%Result\s+ByteBuf\s+FsError\s+fs_read\s+path:/);
    assert.match(readText, new RegExp(`Result::Ok\\s+bytes:\\s+${convert}\\s+bytes\\b`));
    assert.match(readText, /Result::Err\s+e:\s+Result::Err\s+e\b/);
}
for (const type of ['ByteBuf', 'str']) {
    const adapter = pathFunction('read', 'fs_read_errno', ['str'], `Result ${type} i32`);
    assert.match(adapter, new RegExp(`map_err\\s+%Result\\s+${type}\\s+FsError\\s+fs_read\\s+path\\s+fs_error_to_errno\\b`));
}
assert.doesNotMatch(readPathCode, /\b(?:alloc_ptr|realloc_ptr|dealloc_raw|fs_fd_read_into_result)\b/, 'std/fs/read/path must not own fd scratch raw read loop');
assert.match(writeCode, /pub\s+#import\s+"std\/fs\/write\/fd"\s+as\s+\*/, 'std/fs/write facade must re-export fd write helper submodule');
assert.match(writeCode, /pub\s+#import\s+"std\/fs\/write\/path"\s+as\s+\*/, 'std/fs/write facade must re-export path write helper submodule');
assert.doesNotMatch(writeCode, /^\s*(fn|struct|impl)\s/m, 'std/fs/write root must stay a facade without implementation bodies');
assert.match(writeFdCode, /#import\s+"std\/io\/write"\s+as\s+\*/);
assert.match(writeFdCode, /\bwrite_all\s+fd\s+bytes\b/, 'file writes must share the typed write boundary');
assert.match(writeFdCode, /\bWriteError::Host\s+(\w+):\s+Result::Err\s+fs_error_from_errno\s+FsOperation::WriteFd\s+WasiErrno\s+\1\b/, 'file writes must preserve the host errno');
assert.doesNotMatch(writeFdCode, /\b(?:MemPtr|wasi_fd_write|mem_ptr_addr|dealloc_ptr|store(?:_i32)?)\b/, 'fs must not reconstruct raw spans from ByteBuf');
checkProjection(stripNeplComments(sourceByPath.get('stdlib/std/fs/write/fd.nepl')), 'fs_write_fd_bytes', ['fd', 'bytes']);
assert.match(writeFdCode, /\bWriteError::InvalidCount:\s+Result::Err\s+fs_error_from_std_error\s+FsOperation::WriteFd\s+StdErrorKind::IoError\b/);
const writeBytes = pathFunction('write', 'fs_write', ['str', 'ByteBuf'], 'Result unit FsError');
assert.match(writeBytes, /fs_open_write\s+path[\s\S]*fs_write_fd_bytes\s+fd\s+bytes[\s\S]*fs_close_raw_errno\s+fd/);
assert.match(writeBytes, /Result::Err\s+e:\s+free\s+bytes\s+Result::Err\s+e\b/);
assert.match(writeBytes, /fs_error_from_errno\s+FsOperation::CloseAfterWrite\s+WasiErrno\s+close_errno/);
assert.match(writeBytes, /Result::Err\s+write_error:[\s\S]*fs_close_raw_errno\s+fd[\s\S]*Result::Err\s+write_error\b/);
const writeText = pathFunction('write', 'fs_write', ['str', 'str'], 'Result unit FsError');
assert.match(writeText, /from_str\s+text:\s+Result::Ok\s+bytes:\s+fs_write\s+path\s+bytes\b/);
assert.match(writeText, /fs_error_from_std_error\s+FsOperation::BuildWriteBuffer\s+e/);
for (const [type, input] of [['ByteBuf', 'bytes'], ['str', 'text']]) {
    const adapter = pathFunction('write', 'fs_write_errno', ['str', type], 'Result unit i32');
    assert.match(adapter, new RegExp(`map_err\\s+fs_write\\s+path\\s+${input}\\s+fs_error_to_errno\\b`));
}
assert.doesNotMatch(writePathCode, /\b(?:alloc_ptr|realloc_ptr|fs_fd_write_from_result)\b/, 'std/fs/write/path must not own fd scratch raw write loop');

assert.match(pathCode, /pub\s+#import\s+"std\/fs\/path\/entry"\s+as\s+\*/, 'std/fs/path facade must re-export entry helper submodule');
assert.match(pathCode, /pub\s+#import\s+"std\/fs\/path\/normalize"\s+as\s+\*/, 'std/fs/path facade must re-export normalize submodule');
assert.doesNotMatch(pathCode, /^\s*(fn|struct|impl)\s/m, 'std/fs/path root must stay a facade without implementation bodies');

assert.doesNotMatch(combinedCode, /\bstr_split_result\b/, 'fs_normalize_relative must not use owned Vec<str> split');
assert.doesNotMatch(combinedCode, /\bstr_split_ranges_result\b/, 'fs_normalize_relative must not allocate split range vectors');
assert.doesNotMatch(inspectCode, /#import\s+"(?:alloc|std|platforms)\//, 'checking a path must depend only on core');
for (const text of [sharedPathCode, rangeCode]) {
    assert.doesNotMatch(text, /#import\s+"(?:std|platforms)\//, 'in-memory paths must work without host I/O');
}
assert.match(inspectCode, /\bfn\s+inspect\s+%fn\s+str\s+Result\s+PathShape\s+PathError[\s\S]*\btext::byte_at_or\s+path\s+i\s+-1[\s\S]*\bforbidden\s+byte\b/);
assert.match(sharedPathCode, /\bfn\s+normalize\b[\s\S]*match\s+check::inspect\s+path:[\s\S]*if\s+shape\.canonical:\s+then:\s+Result::Ok\s+path[\s\S]*\branges::rebuild\s+path\s+shape\.peak/, 'a canonical path must reuse its original string');
assert.match(sharedPathCode, /\bfn\s+prepare\b[\s\S]*match\s+check::inspect\s+path:[\s\S]*if\s+shape\.canonical:\s+then:\s+try_append\s+string_builder_empty\s+path/, 'the OS path owns its output buffer even for canonical paths');
assert.match(normalizeSource, /\bfn\s+fs_normalize_relative_builder_raw_errno\s+%impure\s+fn\s+str\s+Result\s+StringBuilder\s+i32\s+\\path:\s+map_err\s+relative::prepare\s+path\s+path_errno\b/);
assert.match(normalizeSource, /\bfn\s+path_errno\b[\s\S]*PathError::InvalidPath:\s+fs_errno_notcapable\s+PathError::Storage\s+_:\s+12\b/);
assert.match(rangeCode, /str_split_next\s+path\s+"\/"\s+cursor[\s\S]*StrSplitStepKind::Part:[\s\S]*set\s+stack\s+pop\s+stack[\s\S]*set\s+stack\s+match\s+push\s+stack\s+start\s+end/);
assert.match(rangeCode, /match\s+v::push\s+stack\s+index:[\s\S]*v::error_kind\s+&error\s+v::free\s+v::into_owner\s+error/, 'the range stack must be reclaimed on either failed insertion');
assert.match(rangeCode, /match\s+append_index\s+stack\s+start:[\s\S]*append_index\s+next\s+end\b/);
assert.match(rangeCode, /\bfn\s+pop\s+%impure\s+fn\s+Vec\s+i32\s+Vec\s+i32\s+\\stack:\s+v::drop_last\s+v::drop_last\s+stack\b/, 'remove exactly the final start and end offsets together');
assert.match(rangeCode, /try_append_slice\s+next\s+path\s+start\s+end\b/, 'copy only complete UTF-8 ranges');
assert.match(rangeCode, /let\s+result\s+build\s+path\s+&ranges\s+v::free\s+ranges\s+result\b/, 'the stack must be released whether building succeeds or fails');
assert.doesNotMatch(pathNormalizeCode, /\bfn\s+fs_path_has_forbidden_host_byte\b/, 'std/fs/path/normalize root must not inline host-path byte validation');
assert.doesNotMatch(pathNormalizeCode, /\bfn\s+fs_normalize_range_push\b/, 'std/fs/path/normalize root must not inline range-stack mutation');
assert.doesNotMatch(pathNormalizeCode, /\bfn\s+fs_normalize_build_ranges_builder\b/, 'std/fs/path/normalize root must not inline range-stack output construction');
assert.doesNotMatch(pathNormalizeValidateCode, /#import\s+"(?:alloc|std|platforms)\//, 'path byte validation must depend only on core');
assert.match(pathNormalizeValidateCode, /\bfn\s+fs_path_has_forbidden_host_byte\b[\s\S]*\bmatch\s+byte_at\s+path\s+i:\s+Option::Some\s+ch:[\s\S]*Option::None:\s+set\s+i\s+n\b/, 'path validation must read the current byte through core/str and stop at the end of the path');
assert.match(pathNormalizeRangeStackCode, /\bfn\s+fs_normalize_range_push_raw_errno\s+<\(Vec<i32>,i32,i32\)\*>Result<Vec<i32>,i32>>[\s\S]*\bfs_normalize_range_push\s+stack\s+start\s+end:[\s\S]*?\bResult::Err\s+_:\s+Result::Err\s+12\b/, 'the compatibility API must preserve ownership and the impure effect');
assert.match(pathNormalizeRangeStackCode, /\bfn\s+fs_normalize_range_push\s+<\(Vec<i32>,i32,i32\)\*>Result<Vec<i32>,FsError>>[\s\S]*ranges::push\s+stack\s+start\s+end[\s\S]*fs_error_from_std_error\s+FsOperation::NormalizePathBuilder\s+e/, 'range-stack push must retain the local failure');
assert.match(pathNormalizeRangeStackCode, /\bfn\s+fs_normalize_range_pop\s+<\(Vec<i32>\)\*>Vec<i32>>[\s\S]*\branges::pop\s+stack/);
assert.match(pathNormalizeBuildCode, /\bfn\s+fs_normalize_build_ranges_builder_raw_errno\b[\s\S]*?\bfs_normalize_build_ranges_builder\s+path\s+stack:[\s\S]*?\bResult::Err\s+_:\s+Result::Err\s+12\b/);
assert.match(pathNormalizeBuildCode, /\bfn\s+fs_normalize_build_ranges_raw_errno\b[\s\S]*?\bfs_normalize_build_ranges\s+path\s+stack:[\s\S]*?\bResult::Err\s+_:\s+Result::Err\s+12\b/);
assert.match(pathNormalizeBuildCode, /\bfn\s+fs_normalize_build_ranges_builder\b[\s\S]*?Result<StringBuilder,FsError>[\s\S]*?ranges::build\s+path\s+stack[\s\S]*?fs_error_from_std_error\s+FsOperation::NormalizePathRanges\s+e\b/);
assert.match(pathNormalizeBuildCode, /\bfn\s+fs_normalize_build_ranges\b[\s\S]*?Result<str,FsError>[\s\S]*?fs_normalize_build_ranges_builder\s+path\s+stack[\s\S]*?try_build\s+sb:[\s\S]*?fs_error_from_std_error\s+FsOperation::NormalizePathRanges\s+e\b/);
assert.match(normalizeSource, /\bfn\s+fs_normalize_relative_raw_errno\s+%impure\s+fn\s+str\s+Result\s+str\s+i32\s+\\path:\s+map_err\s+relative::normalize\s+path\s+path_errno\b/);
assert.match(normalizeSource, /\bfn\s+fs_normalize_relative\b[\s\S]*?\bmatch\s+relative::normalize\s+path:[\s\S]*?\bpath_error\s+FsOperation::NormalizePath\s+e\b/);
assert.match(normalizeSource, /\bfn\s+fs_normalize_relative_builder\b[\s\S]*?\bmatch\s+relative::prepare\s+path:[\s\S]*?\bpath_error\s+FsOperation::NormalizePathBuilder\s+e\b/);
assert.match(normalizeSource, /\bPathError::Storage\s+kind:\s+fs_error_from_std_error\s+operation\s+kind\b/);
assert.match(pathEntryCode, /\bfn\s+fs_str_lt\b[\s\S]*\brelative::less\s+a\s+b\b/, 'directory ordering must agree with the in-memory filesystem');
assert.match(sharedPathCode, /^#import\s+"core\/traits\/ord"\s+as\s+order\b/m, 'path ordering must use the shared Ord implementation');
assert.match(sharedPathCode, /^pub\s+fn\s+less\s+%fn\s+str\s+fn\s+str\s+bool\s+\\(\w+)\\(\w+):\s+order::lt\s+\1\s+\2[ \t]*$/m, 'path ordering must pass both names to Ord in their original order');
const orderCode = stripNeplComments(source('stdlib/core/traits/ord.nepl'));
const stringOrder = orderCode.match(/^impl\s+Ord\s+for\s+str:\s+fn\s+lt\s+%fn\s+str\s+fn\s+str\s+bool\s+\\\w+\\\w+:(?:\n[ \t]{8,}.*)+/m);
assert.ok(stringOrder, 'Ord for str must provide the less-than comparison');
assert.match(stringOrder[0], /\\(\w+)\\(\w+):[\s\S]*\btext::byte_at_or\s+\1\s+(\w+)\s+-1\b[\s\S]*\btext::byte_at_or\s+\2\s+\3\s+-1\b/, 'UTF-8 ordering must compare bytes at matching offsets and place the end of a name before every byte');
checkProjection(stripNeplComments(sourceByPath.get('stdlib/std/fs/path/entry.nepl')), 'fs_sort_strings', ['entries']);
assert.match(pathEntryCode, /\bfn\s+fs_sort_strings\s+<\(&Vec<str>\)\*>Result<unit,FsError>>\s+\(entries\):[\s\S]*\bv::get\s+entries\s+i[\s\S]*\bv::replace\s+entries\s+j\s+key[\s\S]*\bfs_error_from_std_error\s+FsOperation::SortEntries\s+StdErrorKind::IndexOutOfBounds\b/, 'the typed sort must access entries through Vec and retain local failures');
assert.doesNotMatch(pathEntryCode, /\bfn\s+fs_sort_strings\s+<\(i32,i32\)/, 'directory entry sort must not accept raw Vec storage pointers');
assert.doesNotMatch(stripNeplComments(sourceByPath.get('stdlib/std/fs/path/entry.nepl')), /\b(?:load|store|mem_ptr_addr)\b/, 'directory entry helpers must not sort Vec<str> through raw str storage');
assert.doesNotMatch(pathEntryCode, /\bfs_string_from_bytes\b/, 'std/fs/path/entry must not publish raw fd_readdir byte conversion through the path facade');
assert.doesNotMatch(pathEntryCode, /\b(?:mem_ptr_wrap|string_utf8_validate_mem|string_from_mem_unchecked_result)\b/, 'std/fs/path/entry must not own fd_readdir raw byte conversion');
assert.match(dirCode, /pub\s+#import\s+"std\/fs\/dir\/open"\s+as\s+\*/, 'std/fs/dir facade must re-export directory open helper submodule');
assert.match(dirCode, /pub\s+#import\s+"std\/fs\/dir\/read_fd"\s+as\s+\*/, 'std/fs/dir facade must re-export fd directory reader submodule');
assert.match(dirCode, /pub\s+#import\s+"std\/fs\/dir\/path"\s+as\s+\*/, 'std/fs/dir facade must re-export path directory listing submodule');
assert.doesNotMatch(dirCode, /^\s*(fn|struct|impl)\s/m, 'std/fs/dir root must stay a facade without implementation bodies');
assert.match(dirOpenCode, /\bfn\s+fs_open_dir\b[\s\S]*?\bfs_open_with_flags\s+path\s+fs_oflags_directory\s+fs_right_fd_readdir\b/, 'directory opens must request directory rights at the checked fd boundary');
assert.doesNotMatch(dirOpenCode, /\bfs_normalize_relative\w*\b|\b(?:wasi_path_open|path_open_status)\b/, 'directory opens must not duplicate normalization or call the host directly');
checkProjection(stripNeplComments(sourceByPath.get('stdlib/std/fs/dir/open.nepl')), 'fs_open_dir', ['path']);
assert.match(dirOpenCode, /\bfs_error_with_operation\s+FsOperation::OpenDir\s+e\b/);
const dirReadSource = stripNeplComments(sourceByPath.get('stdlib/std/fs/dir/read_fd.nepl'));
assert.match(dirReadSource, /\bfn\s+fs_read_dir_fd\b[\s\S]*let\s+mut\s+(\w+)\s+%Option\s+FsError\s+none[\s\S]*\bwasi_fd_readdir\b[\s\S]*match\s+v::push\s+entries\s+name:[\s\S]*Result::Err\s+e:\s+let\s+(\w+)\s+v::error_kind\s+&e\s+set\s+entries\s+v::into_owner\s+e\s+set\s+\1\s+some\s+fs_error_from_std_error\s+FsOperation::ReadDirFd\s+\2\b/, 'directory accumulation must recover the owner and retain the local error');
assert.match(dirReadSource, /\bmatch\s+fs_sort_strings\s+&entries:[\s\S]*Result::Err\s+(\w+):\s+v::free\s+entries\s+Result::Err\s+fs_error_with_operation\s+FsOperation::ReadDirFd\s+\1\b/, 'sorting errors must free the entries and retain their local origin');
checkProjection(dirReadSource, 'fs_read_dir_fd', ['fd']);
assert.match(dirReadSource, /\bfs_error_from_errno\s+FsOperation::ReadDirFd\s+WasiErrno\s+errno\b/);
assert.match(dirReadSource, /\bfn\s+fs_read_dir_fd\b[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+buf_len[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+4[\s\S]*\blet\s+buf_ptr\s+%MemPtr\s+u8\s+region_ptr\s+&buf_region[\s\S]*\blet\s+used_ptr\s+%MemPtr\s+u8\s+region_ptr\s+&used_region[\s\S]*\bwasi_fd_readdir\b[\s\S]*\bmatch\s+dealloc_region\s+used_region[\s\S]*\bmatch\s+dealloc_region\s+buf_region/, 'fs_read_dir_fd boundary must own fd_readdir buffers through RegionToken and pass only non-owning views to the raw ABI');
assert.match(dirReadFdCode, /\bfn\s+fs_dirent_name_to_string\s+<\(MemPtr<u8>,i32\)->Result<str,StdErrorKind>>\s+\(src_ptr,\s*byte_len\):[\s\S]*\bstring_utf8_validate_mem\s+src_ptr\s+byte_len[\s\S]*\bstring_from_mem_unchecked_result\s+src_ptr\s+byte_len/, 'fd_readdir name conversion must validate UTF-8 before constructing str inside std/fs/dir/read_fd');
assert.match(
    dirReadSource,
    /DirEntryBoundary::Complete\s+next:\s+let\s+start\s+add\s+off\s+fs_dirent_header_size[\s\S]*?\bif\s+or\s+lt\s+start\s+0\s+or\s+lt\s+next\s+start\s+gt\s+next\s+used:\s+then:\s+Result::Err\s+StdErrorKind::InvalidOperation\s+else:\s+let\s+name_ptr\s+%MemPtr\s+u8\s+mem_ptr_add\s+buf_ptr\s+start\s+fs_dirent_name_to_string\s+name_ptr\s+sub\s+next\s+start\b/,
    'fs_read_dir_fd must bound the entry name by the used bytes before deriving its pointer and length',
);
assert.doesNotMatch(dirReadFdCode, /\bmem_ptr_wrap\b/, 'std/fs/dir/read_fd must not rewrap raw fd_readdir addresses as MemPtr');
assert.doesNotMatch(dirReadFdCode, /#import\s+"core\/mem\/pointer\/alloc"\s+as\s+\*/, 'std/fs/dir/read_fd must not import low-level MemPtr owner allocation wrappers');
assert.doesNotMatch(dirReadFdCode, /\b(?:alloc_ptr|realloc_ptr|dealloc_ptr)\b/, 'std/fs/dir/read_fd must not use MemPtr as an fd_readdir buffer or scratch free-obligation owner');
assert.doesNotMatch(dirReadFdCode, /\bget\s+entries\s+"data"/, 'fs_read_dir_fd must not depend on the removed Vec.data field');
assert.match(dirPathCode, /\bfn\s+fs_read_dir_raw_errno\b[\s\S]*\bfs_open_dir_raw_errno\s+path[\s\S]*\bfs_read_dir_fd_raw_errno\s+fd[\s\S]*\bfs_close_raw_errno\s+fd/, 'path directory raw listing API must stay in std/fs/dir/path');
assert.match(dirPathCode, /\bfn\s+fs_read_dir\b[\s\S]*Result<Vec<str>,FsError>[\s\S]*\bfs_open_dir\s+path[\s\S]*\bfs_read_dir_fd\s+fd[\s\S]*\bfs_close_raw_errno\s+fd[\s\S]*FsOperation::CloseAfterReadDir\s+WasiErrno\s+close_errno/, 'path directory listing API must stay typed and preserve close-after-read-dir failures');
assert.doesNotMatch(dirPathCode, /\b(?:alloc_ptr|wasi_fd_readdir|(?:load|store)(?:_i32)?)\b/, 'std/fs/dir/path must not own fd_readdir raw entry conversion');
assert.match(rawCode, /pub\s+#import\s+"std\/fs\/raw\/wasi"\s+as\s+\*/, 'std/fs/raw facade must re-export WASI syscall submodule');
assert.doesNotMatch(rawCode, /#import\s+"std\/fs\/raw\/fd_io"\s+as\s+\*/, 'std/fs/raw facade must not re-export fd I/O MemPtr scratch helpers');
assert.match(rawCode, /pub\s+#import\s+"std\/fs\/raw\/llvm"\s+as\s+\*/, 'std/fs/raw facade must re-export LLVM fallback submodule');
assert.doesNotMatch(rawCode, /^\s*(#extern|fn|struct|impl)\s/m, 'std/fs/raw root must stay a facade without syscall or helper bodies');
assert.equal(fs.existsSync(removedRawFdIoPath), false, 'std/fs/raw/fd_io must not remain as a direct-importable raw MemPtr helper module');
assert.match(codeByPath.get('stdlib/std/fs/raw/llvm.nepl'), /pub\s+#import\s+"platforms\/linux\/fs"/);
assert.match(codeByPath.get('stdlib/std/fs/raw/wasi.nepl'), /pub\s+#import\s+"platforms\/wasi\/fs"/);
assert.doesNotMatch(fdSource, /\bwasi_path_open\b/, 'the checked open must preserve local failures before conversion');
assert.match(fdSource, /\bmatch\s+path_open_status\b[\s\S]*?\bResult::Err\s+cause:\s+Result::Err\s+fs_error_from_std_error\s+FsOperation::OpenWithFlags\s+cause\b/);
assert.match(rawLlvmCode, /\bfn\s+__fs_copy_to_cstr\s+%impure\s+fn\s+i32\s+impure\s+fn\s+i32\s+Result\s+RegionToken\s+u8\s+i32\b[\s\S]*?\bmatch\s+copy_to_cstr\b/);
assert.match(rawLlvmCode, /\bfn\s+copy_to_cstr\s+%impure\s+fn\s+i32\s+impure\s+fn\s+i32\s+Result\s+RegionToken\s+u8\s+StdErrorKind\b[\s\S]*\bmatch\s+%Result\s+RegionToken\s+u8\s+str\s+alloc_region\s+size:/);
assert.match(rawLlvmCode, /\bfn\s+wasi_path_open\b[\s\S]*?\bmatch\s+path_open_status\b[\s\S]*?\bStdErrorKind::OutOfMemory:\s+48\b/);
assert.match(rawLlvmCode, /\bfn\s+path_open_status\b[\s\S]*\bopen_flags\b[\s\S]*\bcopy_to_cstr\b[\s\S]*\b__linux_syscall_openat_path\b[\s\S]*\blinux::last\b[\s\S]*\blet\s+_\s+dealloc_region\s+cpath_region/, 'Linux path_open must validate flags before opening and release the temporary C string');
assert.doesNotMatch(rawLlvmCode, /#import\s+"core\/mem\/pointer\/alloc"\s+as\s+\*/, 'std/fs/raw/llvm must not import low-level MemPtr owner allocation wrappers');
assert.doesNotMatch(rawLlvmCode, /\b(?:alloc_ptr|realloc_ptr|dealloc_ptr)\b/, 'std/fs/raw/llvm must not use MemPtr as a temporary C string free-obligation owner');

console.log('stdlib fs unsafe unwrap regression passed');
