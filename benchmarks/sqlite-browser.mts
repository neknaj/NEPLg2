// SQLITE_ROOT には公式の sqlite-amalgamation-3550000.zip を展開したディレクトリを指定する。
// SQLite と測定用 C コードには両対象で共通のオプションを使う。
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { benchmark, dir, hash, here, nativeName, product } from "./browser-runner.mts";

assert.equal(process.platform, "win32", "The native timer uses QueryPerformanceCounter");
assert.ok(process.env.SQLITE_ROOT, "set SQLITE_ROOT to the extracted SQLite amalgamation directory");
const src = resolve(process.env.SQLITE_ROOT);
const sqlite = join(src, "sqlite3.c");
const driver = join(here, "sqlite-browser.c");
const inputs = {
    sqlite3: hash(readFileSync(sqlite)),
    header: hash(readFileSync(join(src, "sqlite3.h"))),
    driver: hash(readFileSync(driver)),
};
assert.equal(inputs.sqlite3, "d16663a4682aed21b2e595c68d94758b94c1efba655636093cf18f12b4c1df5a", "sqlite3.c 3.55.0");
assert.equal(inputs.header, "40f64c4288bb9ec835d5f8926bfcbb610e715af625d4041a4d82beaaa3945ed6", "sqlite3.h 3.55.0");

// SQL を使わずに全件を集計する。売上額が等しい地域は地域番号の昇順に並べる。
function reference(n: number) {
    const rows = Array.from({ length: 64 }, (_, region) => [region, 0, 0, 0]);
    for (let id = 1; id <= n; ++id) {
        const customer = (id * 73 + 19) % 1024;
        const row = rows[(customer * 37 + 11) % 64];
        const gross = (id * 7919 + 104729) % 100000 + 1 + (id % 17 === 0 ? 75 : 0);
        if (gross < 20000) continue;
        ++row[1];
        row[2] += gross;
        row[3] = Math.max(row[3], gross);
    }
    return rows.filter(row => row[1]).sort((a, b) => b[2] - a[2] || a[0] - b[0]);
}

function version(command: string, ...args: string[]) {
    return execFileSync(command, args, { encoding: "utf8", windowsHide: true }).trim();
}

function build() {
    assert.ok(process.env.WASI_SYSROOT, "set WASI_SYSROOT to the wasi-sdk sysroot");
    const sysroot = resolve(process.env.WASI_SYSROOT);
    const lib = join(sysroot, "lib/wasm32-wasip1");
    const clang = process.env.CLANG || "clang";
    const rustc = process.env.RUSTC || "rustc";
    const host = version(rustc, "-vV").match(/^host: (\S+)/m)?.[1];
    assert.ok(host);
    const lld = join(version(rustc, "--print", "sysroot"), "lib/rustlib", host, "bin/rust-lld.exe");
    const common = [
        "-std=c11", "-O3", "-DNDEBUG", "-DSQLITE_OS_OTHER=1", "-DSQLITE_THREADSAFE=0",
        "-DSQLITE_TEMP_STORE=3", "-DSQLITE_MAX_MMAP_SIZE=0", "-DSQLITE_OMIT_LOAD_EXTENSION",
        "-DSQLITE_OMIT_LOCALTIME", "-I", src,
    ];
    const wasm = ["--target=wasm32-wasip1", "--sysroot=" + sysroot, ...common];
    const commands = [
        [clang, "--target=x86_64-pc-windows-msvc", ...common, "-D_CRT_SECURE_NO_WARNINGS",
            driver, sqlite, "-o", nativeName],
        [clang, ...wasm, "-c", sqlite, "-o", "sqlite3.o"],
        [clang, ...wasm, "-c", driver, "-o", "driver.o"],
        [lld, "-flavor", "wasm", "--strip-all", "--no-entry", "--export=_initialize", "--export=run",
            "--export=output", "--export-memory", "-z", "stack-size=1048576", join(lib, "crt1-reactor.o"),
            "driver.o", "sqlite3.o", "-L", lib, "-lc", "-lm", "-o", "chrome.wasm"],
    ];
    for (const [command, ...args] of commands) {
        execFileSync(command, args, { cwd: dir, stdio: "inherit", windowsHide: true });
    }
    // 実行中のホスト側の入出力や時刻取得を排除する。
    const module = new WebAssembly.Module(readFileSync(product("chrome.wasm")));
    const imports = WebAssembly.Module.imports(module);
    assert.deepEqual(imports, [], "unexpected host calls in Wasm");
    return {
        sqliteVersion: "3.55.0", source: "https://www.sqlite.org/2026/sqlite-amalgamation-3550000.zip",
        clang: version(clang, "--version").split(/\r?\n/)[0], lld: version(lld, "-flavor", "wasm", "--version"),
        libc: hash(readFileSync(join(lib, "libc.a"))), reactor: hash(readFileSync(join(lib, "crt1-reactor.o"))),
        imports, commands: commands.map(args => args.map(arg => arg.replace(lld, "rust-lld")
            .replace(sysroot, "$WASI_SYSROOT").replace(src, "$SQLITE_ROOT").replace(driver, "sqlite-browser.c"))),
    };
}

const n = 100_000;
const rows = reference(n);
await benchmark([{ name: "sqlite", kernel: 0, n, count: 1, expected: rows.length, output: rows.flat() }], inputs, build);
