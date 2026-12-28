// 編集画面の起動や Service Worker の登録を行わず、配布用モジュールを同一オリジンで読み込む。
import type { BrowserStorage } from "./src/runtime/browser-vfs.js";

const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { chromium }: typeof import("playwright-core") = require("playwright-core");
const { serve }: import("./playground_fixture.cts").PlaygroundFixture = require("./playground_fixture.cts");

type Api = typeof import("./src/runtime/browser-vfs.js");
type Playground = typeof import("./src/runtime/vfs.js");

test("Browser VFS in Chrome", { timeout: 64000 }, async t => {
    const scripts = path.join(process.env.NEPL_DIST || __dirname, "dist_ts");
    assert.ok(fs.existsSync(path.join(scripts, "runtime/browser-vfs.js")), "Compile web/src before the browser tests.");
    const server = serve(scripts);
    await new Promise<void>(resolve => server.listen(0, "127.0.0.1", resolve));
    t.after(() => server.close());
    const address = server.address();
    assert.ok(address && typeof address !== "string");
    const base = "http://127.0.0.1:" + address.port + "/NEPLg2/";
    const moduleUrl = base + "runtime/browser-vfs.js";
    const browser = await chromium.launch(process.env.CHROME_PATH
        ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
    t.after(() => browser.close());
    const page = await browser.newPage();
    const errors: string[] = [];
    page.on("pageerror", error => errors.push(error.message));
    await page.route(base + "vfs.html", route => route.fulfill({ contentType: "text/html", body: "<!doctype html>" }));
    await page.goto(base + "vfs.html");

    await t.test("the build volume never opens persistent storage", async () => {
        const value = await page.evaluate(async url => {
            const restore: (() => void)[] = [];
            try {
                for (const key of ["localStorage", "indexedDB"]) {
                    const original = Object.getOwnPropertyDescriptor(window, key);
                    Object.defineProperty(window, key, { configurable: true, get() { throw new Error(key); } });
                    restore.push(() => {
                        if (original) Object.defineProperty(window, key, original);
                        else Reflect.deleteProperty(window, key);
                    });
                }
                const { BrowserVfs }: Api = await import(url);
                const build = await BrowserVfs.open("memory", "build");
                await build.write("result", "生成物");
                const bytes = await build.readText("result");
                build.close();
                const next = await BrowserVfs.open("memory", "build");
                const missing = !await next.exists("result");
                next.close();
                return { bytes, missing };
            } finally {
                for (const fn of restore) fn();
            }
        }, moduleUrl);
        assert.deepEqual(value, { bytes: "生成物", missing: true });
    });

    const backends: BrowserStorage[] = ["memory", "indexedDB", "localStorage"];
    for (const backend of backends) {
        await t.test(backend + " preserves bytes, path boundaries and unrelated names", async () => {
            const actual = await page.evaluate(async ({ url, backend }) => {
                const { BrowserVfs, BrowserVfsError }: Api = await import(url);
                const { VFS }: Playground = await import(new URL("vfs.js", url).href);
                const editor = new VFS();
                editor.writeFile("/README", "original");
                editor.setReadOnly("/README");
                editor.writeFile("/main.nepl", "unsaved");
                const layout = "neplg2-playground-workspace-v1";
                localStorage.setItem(layout, "layout");
                const files = await BrowserVfs.open(backend, "資料");
                const other = await BrowserVfs.open(backend, "資料別");
                const code = async (operation: Promise<unknown>) => {
                    try { await operation; return "success"; }
                    catch (error) {
                        if (error instanceof BrowserVfsError) return error.code;
                        throw error;
                    }
                };
                await other.write("main.nepl", "別領域");
                await files.write("main.nepl", backend);
                await files.write("README", "別の文書");
                await files.createDir("文書");
                await files.write("文書//./空", new Uint8Array());
                await files.write("文書/本文", "\uFEFF日本語と𠮷\r\n");
                const memory = new WebAssembly.Memory({ initial: 1 });
                const view = new Uint8Array(memory.buffer, 37, 5);
                view.set([0, 255, 128, 97, 42]);
                const saving = files.write("文書/data", view);
                view.fill(0);
                memory.grow(1);
                await saving;
                const first = await files.read("文書/data");
                first.fill(0);
                const binary = Array.from(await files.read("文書/../文書/data"));
                for (const name of ["A", "a", "𠮷", "\uE000"]) await files.write("文書/" + name, name);
                const invalid = ["/README", "../main.nepl", "文書/../../main.nepl", "a\\b", "C:drive", "a\0b", "\uD800"];
                const rejected = await Promise.all(invalid.map(name => code(files.write(name, "invalid"))));
                const kinds = [
                    await files.isDir("文書/.."), await files.isDir("文書/"),
                    await files.isFile("文書/空"), await files.exists("文書/空"), await files.exists("欠落"),
                ];
                const failures = [
                    await code(files.read("欠落")), await code(files.readText("文書/data")),
                    await code(files.write("欠落/file", "x")), await code(files.write("main.nepl/file", "x")),
                    await code(files.write("文書", "x")), await code(files.createDir("main.nepl")),
                    await code(files.removeDir("文書")), await code(files.removeFile("文書")),
                    await code(files.removeDir("main.nepl")), await code(files.remove("文書/..")),
                ];
                const suffixes = [];
                for (const end of ["/", "/.", "/節/.."]) {
                    const name = "main.nepl" + end;
                    suffixes.push([
                        await code(files.read(name)), await code(files.write(name, "")),
                        await code(files.removeFile(name)), await code(files.remove(name)),
                        await files.readText("文書/../main.nepl"),
                    ]);
                }
                const root = [
                    await code(files.read("")), await code(files.write("文書/..", "x")),
                    await code(files.removeFile("./")), await code(files.remove("")),
                ];
                await files.createDir("作業/");
                await files.write("作業/f", "a");
                await files.removeFile("作業/f");
                await files.removeDir("作業/.");
                await files.createDir("空ディレクトリ");
                await files.remove("空ディレクトリ/");
                await files.write("tmp", "b");
                await files.remove("tmp");
                const result = {
                    layout: localStorage.getItem(layout), editor: editor.serialize(), compile: editor.serializeForCompile(),
                    other: await other.readText("main.nepl"), main: await files.readText("main.nepl"),
                    names: await files.readDir(""), children: await files.readDir("文書"),
                    empty: (await files.read("文書/空")).length, text: await files.readText("文書/本文"),
                    binary, rejected, failures, kinds, suffixes, root,
                };
                files.close();
                other.close();
                return result;
            }, { url: moduleUrl, backend });
            assert.deepEqual(actual, {
                layout: "layout", editor: { "/README": "original", "/main.nepl": "unsaved" },
                compile: { "/main.nepl": "unsaved" }, other: "別領域", main: backend,
                names: ["README", "main.nepl", "文書"], children: ["A", "a", "data", "本文", "空", "\uE000", "𠮷"],
                empty: 0, text: "\uFEFF日本語と𠮷\r\n", binary: [0, 255, 128, 97, 42],
                rejected: Array(7).fill("InvalidPath"),
                suffixes: Array(3).fill(["InvalidPath", "InvalidPath", "InvalidPath", "NotDirectory", backend]),
                root: ["IsDirectory", "IsDirectory", "InvalidOperation", "InvalidOperation"],
                failures: [
                    "NotFound", "InvalidUtf8", "NotFound", "NotDirectory", "IsDirectory", "AlreadyExists",
                    "DirectoryNotEmpty", "IsDirectory", "NotDirectory", "InvalidOperation",
                ],
                kinds: [true, true, true, true, false],
            });
        });
    }

    await t.test("IndexedDB abort after request success preserves the previous bytes", async () => {
        const result = await page.evaluate(async url => {
            const { BrowserVfs, BrowserVfsError }: Api = await import(url);
            const files = await BrowserVfs.open("indexedDB", "失敗");
            await files.write("saved", "previous");
            const original = IDBObjectStore.prototype.put;
            let requestSucceeded = false;
            let code = "success";
            try {
                IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
                    const request = original.call(this, value, key);
                    request.addEventListener("success", () => {
                        requestSucceeded = true;
                        this.transaction.abort();
                    });
                    return request;
                };
                await files.write("saved", "discarded");
            } catch (error) {
                if (!(error instanceof BrowserVfsError)) throw error;
                code = error.code;
            } finally {
                IDBObjectStore.prototype.put = original;
            }
            const text = await files.readText("saved");
            files.close();
            return { requestSucceeded, code, text };
        }, moduleUrl);
        assert.deepEqual(result, { requestSucceeded: true, code: "Storage", text: "previous" });
    });

    await t.test("Chrome localStorage quota failure preserves the previous bytes", async () => {
        const result = await page.evaluate(async url => {
            const { BrowserVfs, BrowserVfsError }: Api = await import(url);
            const files = await BrowserVfs.open("localStorage", "失敗");
            await files.write("saved", "previous");
            let code = "success";
            let name = "";
            try {
                // 独立したテスト用オリジンで Base64 の長さが 5 MiB を超える入力を保存する。
                await files.write("saved", new Uint8Array(4 * 1024 * 1024));
            } catch (error) {
                if (!(error instanceof BrowserVfsError)) throw error;
                code = error.code;
                if (error.cause instanceof DOMException) name = error.cause.name;
            }
            const text = await files.readText("saved");
            files.close();
            return { code, name, text };
        }, moduleUrl);
        assert.deepEqual(result, { code: "LimitExceeded", name: "QuotaExceededError", text: "previous" });
    });

    await t.test("a reload restores only the selected persistent area", async () => {
        await page.reload();
        const result = await page.evaluate(async ({ url, backends }) => {
            const { BrowserVfs }: Api = await import(url);
            const restored = [];
            for (const backend of backends) {
                const files = await BrowserVfs.open(backend, "資料");
                if (backend === "memory") {
                    restored.push(await files.readDir("."));
                } else {
                    restored.push([
                        await files.readText("main.nepl"), await files.readText("文書/本文"),
                        (await files.read("文書/空")).length, Array.from(await files.read("文書/data")),
                    ]);
                }
                files.close();
            }
            return restored;
        }, { url: moduleUrl, backends });
        assert.deepEqual(result, [
            [], ["indexedDB", "\uFEFF日本語と𠮷\r\n", 0, [0, 255, 128, 97, 42]],
            ["localStorage", "\uFEFF日本語と𠮷\r\n", 0, [0, 255, 128, 97, 42]],
        ]);
    });
    assert.deepEqual(errors, []);
});
