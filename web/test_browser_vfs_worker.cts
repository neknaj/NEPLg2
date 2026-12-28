import type { BrowserStorage, BrowserVfs } from "./src/runtime/browser-vfs.js";
import type { BrowserVfsAccess } from "./src/runtime/browser-vfs/protocol.js";

const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { chromium }: typeof import("playwright-core") = require("playwright-core");
const { serve, openPlayground }: import("./playground_fixture.cts").PlaygroundFixture = require("./playground_fixture.cts");

const header = String.raw`#entry main
#target std
#no_prelude
#import "std/fs/browser" as *
#import "std/fs/browser/host" as host
#import "alloc/io/bytebuf" as bytes
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/result" as *
#import "core/str" as text
#import "core/math/i32/compare" as *
#import "core/test" as { test_fail }
`;

const exchange = header + String.raw`
fn main %impure fn void i32 \void:
    let fs unwrap_ok %Result BrowserFs VfsError host::directory
    let rejected unwrap_err write fs "../escape" "x"
    let denied error_kind &rejected
    let fs into_owner rejected
    let input unwrap_ok %Result ByteBuf VfsError read &fs "入力.bin"
    let fs unwrap_ok write fs "転送.bin" &input
    let denied_write unwrap_err write fs "転送.bin/." &input
    match error_kind &denied_write:
        VfsErrorKind::InvalidPath: unit
        _: test_fail "バイト列の保存先にディレクトリを指定した"
    let fs into_owner denied_write
    bytes::free input
    let fs unwrap_ok write fs "空" ""
    let fs unwrap_ok write fs "本文" "日本語と𠮷"
    let denied_text unwrap_err write fs "本文/" ""
    match error_kind &denied_text:
        VfsErrorKind::InvalidPath: unit
        _: test_fail "文字列の保存先にディレクトリを指定した"
    let fs into_owner denied_text
    let denied_read unwrap_err %Result str VfsError read read_only &fs "本文/節/.."
    match denied_read.kind:
        VfsErrorKind::InvalidPath: unit
        _: test_fail "ディレクトリを文字列として読み込んだ"
    let value unwrap_ok %Result str VfsError read read_only &fs "節/../本文"
    let empty unwrap_ok %Result ByteBuf VfsError read &fs "空"
    let size bytes::len &empty
    bytes::free empty
    let invalid unwrap_err %Result str VfsError read &fs "入力.bin"
    free fs
    match denied:
        VfsErrorKind::InvalidPath:
            match invalid.kind:
                VfsErrorKind::InvalidUtf8:
                    if eq size 0:
                        then: if text::eq value "日本語と𠮷" 23 1
                        else: 2
                _: 3
        _: 4
`;

const reader = header + String.raw`
fn main %impure fn void i32 \void:
    match %Result BrowserReader VfsError host::directory:
        Result::Err reason:
            match reason.kind:
                VfsErrorKind::PermissionDenied: 31
                _: 1
        Result::Ok fs:
            let value unwrap_ok %Result str VfsError read &fs "本文"
            free fs
            let denied unwrap_err %Result BrowserFs VfsError host::directory
            match denied.kind:
                VfsErrorKind::PermissionDenied: if text::eq value "日本語と𠮷" 29 2
                _: 3
`;

const failed = header + String.raw`
fn main %impure fn void i32 \void:
    let fs unwrap_ok %Result BrowserFs VfsError host::directory
    let rejected unwrap_err write fs "本文" "破棄"
    let reason error_kind &rejected
    let fs into_owner rejected
    let previous unwrap_ok %Result str VfsError read &fs "本文"
    free fs
    if text::eq previous "日本語と𠮷":
        then:
            match reason:
                VfsErrorKind::PermissionDenied: 37
                VfsErrorKind::Storage: 41
                _: 1
        else: 2
`;

test("NEPL file operations through a Web Worker", { timeout: 126000 }, async t => {
    const dist = process.env.NEPL_DIST || (fs.existsSync("dist/index.html") ? "dist" : "web/dist");
    assert.ok(fs.existsSync(path.join(dist, "dist_ts/runtime/browser-vfs/host.js")), "Build the Playground before this test.");
    const server = serve(dist);
    await new Promise<void>(resolve => server.listen(0, "127.0.0.1", resolve));
    t.after(() => server.close());
    const address = server.address();
    assert.ok(address && typeof address !== "string");
    const base = "http://127.0.0.1:" + address.port + "/NEPLg2/";
    const browser = await chromium.launch(process.env.CHROME_PATH
        ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
    t.after(() => browser.close());
    const page = await browser.newPage();
    const errors: string[] = [];
    page.on("pageerror", error => errors.push(error.message));
    await openPlayground(page, base);
    const result = await page.evaluate(async sources => {
        const url = (relative: string) => new URL("./dist_ts/runtime/" + relative, document.baseURI).href;
        const api: typeof import("./src/runtime/browser-vfs.js") = await import(url("browser-vfs.js"));
        const host: typeof import("./src/runtime/browser-vfs/host.js") = await import(url("browser-vfs/host.js"));
        const worker = new Worker(url("worker.js"), { type: "module" });
        const compiler = Reflect.get(window, "NEPLg2CompilerAssets");
        const committed: string[] = [];
        type Program = string | Uint8Array | WebAssembly.Module;
        async function run(program: Program, files?: BrowserVfs, access: BrowserVfsAccess = "read", claimWrite = false) {
            const grant = files && host.grantBrowserVfs(files, access);
            const browserVfs = grant?.connection;
            // 主張する権限だけを書き換えてもホストが許可していない操作を実行できない。
            if (browserVfs && claimWrite) browserVfs.access = "read-write";
            const common = { env: {}, sab: null, browserVfs };
            const request = typeof program === "string"
                ? {
                    ...common, type: "execute-neplg2", compiler, entryPath: "/browser.nepl", source: program,
                    compileVfsData: {}, runtimeVfsData: {}, emitValues: ["wasm"], attachSource: false,
                    runAfterBuild: true, runArgs: [],
                }
                : { ...common, type: "run-wasm", bin: program, args: [], vfsData: {}, guiSab: null };
            try {
                return await new Promise<{ code: number; saved: string[]; bin?: Uint8Array }>((resolve, reject) => {
                    let bin: Uint8Array | undefined;
                    worker.onerror = event => reject(new Error(event.message));
                    worker.onmessage = ({ data }) => {
                        if (data.type === "compile_result") bin = data.outputs.wasm;
                        if (data.type === "error") reject(new Error(data.phase + " " + data.message));
                        if (data.type === "exit") resolve({ code: data.code, saved: [...committed], bin });
                    };
                    worker.postMessage(request, browserVfs ? [browserVfs.port] : []);
                });
            } finally {
                await grant?.close();
            }
        }

        try {
            const exchanged = [];
            let binary: Uint8Array | undefined;
            const backends: BrowserStorage[] = ["indexedDB", "localStorage", "memory"];
            for (const backend of backends) {
                const files = await api.BrowserVfs.open(backend, "project");
                try {
                    await files.write("入力.bin", Uint8Array.of(0, 255, 128, 1));
                    const save = files.write.bind(files);
                    files.write = async (path, data) => {
                        await new Promise(resolve => setTimeout(resolve, 12));
                        await save(path, data);
                        committed.push(path);
                    };
                    committed.length = 0;
                    const program = binary && backend === "memory" ? await WebAssembly.compile(binary) : binary;
                    const answer = await run(program ?? sources.exchange, files, "read-write");
                    binary ??= answer.bin;
                    if (!binary) throw new Error("Worker did not return the compiled module.");
                    exchanged.push({
                        code: answer.code, saved: answer.saved,
                        value: await files.readText("本文"), size: (await files.read("空")).length,
                        bytes: Array.from(await files.read("転送.bin")), escaped: await files.exists("escape"),
                    });
                } finally {
                    files.close();
                }
            }

            const files = await api.BrowserVfs.open("indexedDB", "project");
            try {
                const readOnly = await run(sources.reader, files);
                const noPort = await run(readOnly.bin!);
                const denied = await run(sources.failed, files, "read", true);
                const original = IDBObjectStore.prototype.put;
                let requestSucceeded = false;
                try {
                    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
                        const request = original.call(this, value, key);
                        request.addEventListener("success", () => {
                            requestSucceeded = true;
                            this.transaction.abort();
                        });
                        return request;
                    };
                    const aborted = await run(denied.bin!, files, "read-write");
                    return {
                        exchanged, readOnly: readOnly.code, noPort: noPort.code, denied: denied.code,
                        aborted: aborted.code, requestSucceeded, previous: await files.readText("本文"),
                    };
                } finally {
                    IDBObjectStore.prototype.put = original;
                }
            } finally {
                files.close();
            }
        } finally {
            worker.terminate();
        }
    }, { exchange, reader, failed });

    const expected = {
        code: 23, saved: ["転送.bin", "空", "本文"], value: "日本語と𠮷", size: 0,
        bytes: [0, 255, 128, 1], escaped: false,
    };
    await t.test("compiled NEPL, saved bytes and a prepared Wasm module", () => {
        assert.deepEqual(result.exchanged, [expected, expected, expected]);
    });
    await t.test("read-only, ungranted and inconsistent permissions", () => {
        assert.deepEqual([result.readOnly, result.noPort, result.denied], [29, 31, 37]);
    });
    await t.test("a transaction abort returns the owner and the previous data", () => {
        assert.equal(result.requestSucceeded, true);
        assert.equal(result.aborted, 41);
        assert.equal(result.previous, "日本語と𠮷");
    });
    assert.deepEqual(errors, []);
});
