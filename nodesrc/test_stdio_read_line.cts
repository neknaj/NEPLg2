#!/usr/bin/env node
// 標準入力には実際のファイル記述子を渡す。読み込み量の異常と確保失敗だけは個別に再現する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const os: typeof import("node:os") = require("node:os");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { WASI }: typeof import("node:wasi") = require("node:wasi");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const files = loadStdlibVfsFromFs(process.env.NEPL_STDLIB_ROOT || path.resolve(__dirname, "../stdlib"));
const header = String.raw`#entry main
#target std
#no_prelude
#import "core/result" as *
#import "alloc/io/bytebuf" as *
#import "std/stdio/read/buffer" as *
`;
const lines = header + String.raw`#import "std/stdio" as *

fn checked_line %impure fn void unit \void:
    match stdio_read_line_result:
        Result::Ok line: print line
        Result::Err e:
            match e:
                StdErrorKind::InvalidUtf8: print "<invalid>"
                _: print "<error>"

fn main %impure fn void i32 \void:
    checked_line
    print "|"
    print read_line
    print "|"
    checked_line
    print "|"
    print read_all
    0
`;
const bounded = header + String.raw`#import "std/stdio" as *

fn main %impure fn void i32 \void:
    let first unwrap_ok stdio_read_line_buffer_result
    unwrap_ok write_stdout first
    print "|"
    let rest unwrap_ok stdio_read_all_bytes_result
    unwrap_ok write_stdout rest
    0
`;
const measured = header + String.raw`
fn main %impure fn void i32 \void:
    match stdio_read_complete_line_buffer_result:
        Result::Ok bytes:
            let n len &bytes
            free bytes
            n
        Result::Err e:
            match e:
                StdErrorKind::IoError: -1
                StdErrorKind::InvalidOperation: -2
                StdErrorKind::OutOfMemory: -3
                StdErrorKind::CapacityExceeded: -4
                _: -5
`;

function run(root: string, module: WebAssembly.Module, input: Buffer | string): Buffer {
    const paths = ["in", "out", "err"].map(name => path.join(root, name));
    fs.writeFileSync(paths[0], input);
    const descriptors: number[] = [];
    try {
        for (const [i, file] of paths.entries()) descriptors.push(fs.openSync(file, i === 0 ? "r" : "w"));
        const [stdin, stdout, stderr] = descriptors;
        const wasi = new WASI({ version: "preview1", stdin, stdout, stderr, returnOnExit: true });
        const instance = new WebAssembly.Instance(module, wasi.getImportObject() as WebAssembly.Imports);
        assert.equal(wasi.start(instance), 0);
    } finally {
        for (const fd of descriptors) fs.closeSync(fd);
    }
    assert.equal(fs.readFileSync(paths[2], "utf8"), "");
    return fs.readFileSync(paths[1]);
}

test("標準入力の完全な行と上限付きのバイト列を区別する", t => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "nepl-line-"));
    t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
    const text = compile(lines, files);
    const raw = compile(bounded, files);
    const bound = "a".repeat(1024);
    for (const first of [
        "a".repeat(1023) + "あ",
        "b".repeat(1022) + "雪",
        "c".repeat(1021) + "𠮷",
        "d".repeat(2047) + "é",
        "日".repeat(5500),
        bound,
        "内\r部\0末尾",
        "",
    ]) {
        for (const end of ["\n", "\r\n"]) {
            const second = "い".repeat(342);
            const input = first + end + second + end + "次" + end + "残り\r\n";
            const expected = first + "|" + second + "|次|残り\r\n";
            assert.deepEqual(run(dir, text, input), Buffer.from(expected), "行の長さ " + Buffer.byteLength(first));
        }
    }
    for (const [input, expected] of [
        ["", "|||"],
        ["\n\r\n\n", "|||"],
        ["a\r\nb\r\n終端\r", "a|b|終端\r|"],
        ["a\r\r\nb\n\n", "a\r|b||"],
        ["a".repeat(1023) + "\r\n直後\n", "a".repeat(1023) + "|直後||"],
        [bound + "\n\n次", bound + "||次|"],
        [bound + "\r", bound + "\r|||"],
        [bound + "\r\r\n次", bound + "\r|次||"],
        [bound + "\r雪\n次", bound + "\r雪|次||"],
        [bound + "\r\0\n終端", bound + "\r\0|終端||"],
        [bound, bound + "|||"],
        [bound + "末尾", bound + "末尾|||"],
    ]) assert.deepEqual(run(dir, text, input), Buffer.from(expected));

    const incomplete = Buffer.concat([Buffer.from("a".repeat(1023)), Buffer.from([0xe3, 0x81])]);
    const invalid = Buffer.concat([incomplete, Buffer.from("\n二\n"), Buffer.of(0xff), Buffer.from("\n四")]);
    assert.deepEqual(run(dir, text, invalid), Buffer.from("<invalid>|二|<invalid>|四"));
    assert.deepEqual(run(dir, text, incomplete), Buffer.from("<invalid>|||"));
    assert.deepEqual(run(dir, text, Buffer.from([10, 0xff, 10, 65])), Buffer.from("||A|"));

    for (const input of [
        bound + "\n次", bound + "続き", "a".repeat(1023) + "あ\n次",
        "a".repeat(1023) + "\r\n次",
    ]) {
        const bytes = Buffer.from(input);
        const expected = Buffer.concat([bytes.subarray(0, 1024), Buffer.from("|"), bytes.subarray(1024)]);
        assert.deepEqual(run(dir, raw, input), expected);
    }
    assert.deepEqual(run(dir, raw, "a\r\n残り"), Buffer.from("a\r|残り"));
});

type LastRead = "io" | "count" | "eof";
function observeLine(module: WebAssembly.Module, length: number, failAt = 0, lastRead?: LastRead, cr = false) {
    let memory: WebAssembly.Memory;
    let consumed = 0;
    let eof = false;
    const unused = () => assert.fail("予期しない入出力");
    const result = observe(module, 0, failAt, {
        wasi_snapshot_preview1: {
            proc_exit: unused, fd_write: unused, fd_close: unused, fd_readdir: unused,
            path_open: unused, path_filestat_get: unused,
            fd_read(fd: number, iov: number, count: number, out: number) {
                assert.equal(fd, 0);
                assert.equal(count, 1);
                assert.equal(eof, false, "先読みで確認した EOF の後に再度読み込んだ");
                assert.ok(consumed < 8192, "読み込みが停止しない");
                const view = new DataView(memory.buffer);
                const slot = view.getUint32(iov, true);
                assert.equal(view.getUint32(iov + 4, true), 1);
                const last = length + Number(cr);
                if (consumed === last && lastRead) {
                    eof = lastRead === "eof";
                    view.setUint32(out, eof ? 0 : lastRead === "count" ? 2 : 1, true);
                    return lastRead === "io" ? 29 : 0;
                }
                view.setUint8(slot, consumed === last ? 10 : consumed === length ? 13 : 65);
                view.setUint32(out, 1, true);
                consumed++;
                return 0;
            },
        },
    }, value => { memory = value; });
    assert.equal(result.live.size, 0, "作業領域と行の格納領域を解放する");
    return { status: result.result, requests: result.requests, consumed, eof };
}

test("行の再確保と読み込みの失敗時にも作業領域と格納領域を解放する", () => {
    const module = compile(measured, { ...files, ...allocatorFiles(files) });
    for (const length of [0, 1023, 1024]) {
        for (const cr of [false, true]) {
            const end = observeLine(module, length, 0, "eof", cr);
            assert.equal(end.eof, true);
            assert.equal(end.status, length + Number(cr), "単独の CR は末尾に残す");
            assert.equal(end.consumed, end.status);
        }
    }
    for (const crlf of [false, true]) {
        const exact = observeLine(module, 1024, 0, undefined, crlf);
        assert.equal(exact.status, 1024);
        assert.equal(exact.consumed, 1025 + Number(crlf));
        assert.ok(exact.requests.every(n => n <= 1024), "行末を確認するための倍増を避ける");
        assert.equal(observeLine(module, 1024, 0, "io", crlf).status, -1);
        assert.equal(observeLine(module, 1024, 0, "count", crlf).status, -2);
    }

    const full = observeLine(module, 2049);
    assert.equal(full.status, 2049);
    assert.equal(full.consumed, 2050);
    const growth = full.requests.indexOf(2048) + 1;
    assert.ok(growth > 0);
    for (let i = 1; i <= full.requests.length; i++) {
        assert.equal(observeLine(module, 2049, i).status, -3, "確保要求 " + i);
    }
    const unbounded = observeLine(module, Infinity, growth);
    assert.equal(unbounded.status, -3);
    assert.equal(unbounded.consumed, 1025);
    for (const position of [0, 1027]) {
        assert.equal(observeLine(module, position, 0, "io").status, -1);
        assert.equal(observeLine(module, position, 0, "count").status, -2);
    }
});

// 実メモリを消費せずに、倍増できない最後の領域と容量上限を検査する。
test("改行のない入力でもアロケータの容量上限を超える前に停止する", () => {
    const key = "/stdlib/core/mem/layout.nepl";
    const original: string = files[key].replaceAll("\r\n", "\n");
    const limit = "pub fn max_alloc_payload_bytes %fn void i32 \\void:\n    ";
    const declaration = limit + "2147483632\n";
    assert.equal(original.split(declaration).length, 2);
    const module = compile(measured, {
        ...files, ...allocatorFiles(files), [key]: original.replace(declaration, limit + "1536\n"),
    });
    for (const crlf of [false, true]) {
        const full = observeLine(module, 1536, 0, undefined, crlf);
        assert.equal(full.status, 1536);
        assert.equal(full.consumed, 1537 + Number(crlf));
    }
    const unbounded = observeLine(module, Infinity);
    assert.equal(unbounded.status, -4);
    assert.equal(unbounded.consumed, 1537);
    assert.ok(unbounded.requests.every(n => n <= 1536));
});
