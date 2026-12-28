#!/usr/bin/env node

// WASI が返した番号とライブラリ内部の診断を同じ処理で VFS へ渡し、由来を照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const source = String.raw`#entry main
#target wasi
#no_prelude
#import "alloc/fs/error" as { VfsErrorKind, VfsOperation }
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "std/fs" as *
#import "std/fs/os/error" as adapter
#extern "sample" "mode" fn mode %impure fn void i32

fn check_host %fn str fn i32 fn FsError unit \operation\code\cause:
    assert_eq operation fs_operation_name fs_error_operation &cause
    assert_eq code unwrap fs_error_errno &cause
    assert is_none fs_error_std_error &cause
    assert_eq code fs_error_to_errno cause
    let reported adapter::host VfsOperation::Read cause
    assert_eq code unwrap reported.errno
    assert is_none reported.detail
    match code:
        12:
            match reported.kind:
                VfsErrorKind::Host: unit
                _: test_fail "WASI の ECHILD を領域確保失敗と誤認した"
        25:
            match reported.kind:
                VfsErrorKind::InvalidUtf8: unit
                _: test_fail "WASI の EILSEQ を識別できない"
        48:
            match reported.kind:
                VfsErrorKind::Storage: unit
                _: test_fail "WASI の ENOMEM を識別できない"
        76:
            match reported.kind:
                VfsErrorKind::PermissionDenied: unit
                _: test_fail "WASI の ENOTCAPABLE を識別できない"
        _: test_fail "想定外のホストエラー"

fn check_local %fn str fn i32 fn FsError unit \operation\code\cause:
    assert_eq operation fs_operation_name fs_error_operation &cause
    assert is_none fs_error_errno &cause
    assert_eq code fs_error_to_errno cause
    let reported adapter::host VfsOperation::Read cause
    assert is_none reported.errno
    let reason unwrap fs_error_std_error &cause
    let detail unwrap reported.detail
    match code:
        12:
            match reason:
                StdErrorKind::OutOfMemory: unit
                _: test_fail "領域確保の失敗を識別できない"
            match detail:
                StdErrorKind::OutOfMemory: unit
                _: test_fail "VFS の診断から確保失敗の原因が失われた"
            match reported.kind:
                VfsErrorKind::Storage: unit
                _: test_fail "VFS で領域確保失敗を識別できない"
        28:
            match detail:
                StdErrorKind::InvalidOperation: unit
                _: test_fail "読み込み量の矛盾を識別できない"
        5:
            match detail:
                StdErrorKind::IoError: unit
                _: test_fail "書き込み量の矛盾を識別できない"
        _: test_fail "想定外のローカルエラー"

fn main %impure fn void i32 \void:
    let code mode
    match code:
        0:
            check_local "ReadFd" 12 unwrap_err fs_read_fd_bytes 7
        -1:
            check_local "ReadFd" 28 unwrap_err fs_read_fd_bytes 7
            check_local "WriteFd" 5 unwrap_err fs_write_fd_bytes 7 unwrap_ok buf::from_str "X"
        -2:
            check_host "CloseAfterRead" 12 unwrap_err %Result ByteBuf FsError fs_read "item"
            check_host "CloseAfterWrite" 12 unwrap_err fs_write "item" "X"
            check_host "CloseAfterReadDir" 12 unwrap_err fs_read_dir "item"
        _:
            check_host "OpenRead" code unwrap_err fs_open_read "item"
            check_host "OpenWrite" code unwrap_err fs_open_write "item"
            check_host "OpenDir" code unwrap_err fs_open_dir "item"
            check_host "PathFileType" code unwrap_err fs_path_filetype "item"
            check_host "ReadFd" code unwrap_err fs_read_fd_bytes 7
            check_host "WriteFd" code unwrap_err fs_write_fd_bytes 7 unwrap_ok buf::from_str "X"
            check_host "ReadDirFd" code unwrap_err fs_read_dir_fd 7
            check_host "CloseFd" code unwrap_err fs_close 7
    0
`;

test("WASI の errno とライブラリ内の確保失敗・転送量の矛盾を区別する", () => {
    const files = loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib"));
    const module = compile(source, { ...files, ...allocatorFiles(files) });

    // 正数はホストの errno、0 は確保失敗、負数は不正な転送量と終了処理の失敗を表す。
    function run(mode: number, failAt = 0) {
        let memory: WebAssembly.Memory;
        const calls: string[] = [];
        function out(name: string, address: number, value: number) {
            calls.push(name);
            if (mode > 0) return mode;
            new DataView(memory.buffer).setUint32(address, value, true);
            return 0;
        }
        const result = observe(module, 0, failAt, {
            sample: { mode: () => mode },
            wasi_snapshot_preview1: {
                proc_exit(code: number) { assert.fail("unexpected proc_exit " + code); },
                path_open(...args: Array<bigint | number>) {
                    return out("path_open", Number(args[8]), 7);
                },
                path_filestat_get() {
                    calls.push("path_filestat_get");
                    return mode;
                },
                fd_read(fd: number, _iov: number, _n: number, count: number) {
                    assert.equal(fd, 7);
                    return out("fd_read", count, mode === -1 ? 65537 : 0);
                },
                fd_write(fd: number, _iov: number, _n: number, count: number) {
                    assert.equal(fd, 7);
                    return out("fd_write", count, mode === -1 ? 2 : 1);
                },
                fd_readdir(fd: number, _buf: number, _len: number, _cookie: bigint, count: number) {
                    assert.equal(fd, 7);
                    return out("fd_readdir", count, 0);
                },
                fd_close(fd: number) {
                    assert.equal(fd, 7);
                    calls.push("fd_close");
                    return mode === -2 ? 12 : mode;
                },
            },
        }, value => { memory = value; });
        assert.equal(result.result, 0);
        assert.equal(result.live.size, 0);
        assert.equal(result.frees, result.requests.length - Number(failAt !== 0));
        return calls;
    }

    for (const errno of [12, 25, 48, 76]) {
        assert.deepEqual(run(errno), [
            "path_open", "path_open", "path_open", "path_filestat_get",
            "fd_read", "fd_write", "fd_readdir", "fd_close",
        ]);
    }
    // 初期バッファ、iovec、読み込み件数の各確保を失敗させる。
    for (const failAt of [1, 2, 3]) assert.deepEqual(run(0, failAt), []);
    assert.deepEqual(run(-1), ["fd_read", "fd_write"]);
    assert.deepEqual(run(-2), [
        "path_open", "fd_read", "fd_close",
        "path_open", "fd_write", "fd_close",
        "path_open", "fd_readdir", "fd_close",
    ]);
});
