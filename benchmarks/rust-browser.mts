// 同じ Rust ソースを Windows の実行ファイルと Chrome 用の Wasm に変換する。
// build、verify、measure は別々に実行し、計測時には生成物と入力の一致を確認する。
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { benchmark, dir, hash, nativeName, product, root } from "./browser-runner.mts";

const cases = [
    { name: "fib", kernel: 0, n: 35, count: 1, expected: 9_227_465 },
    { name: "f7", kernel: 1, n: 7, count: 256, expected: 228 * 128 + 16 },
    { name: "f10", kernel: 1, n: 10, count: 1, expected: 73_196 * 128 + 38 },
];

// 開始と終端の印がそれぞれ一か所にあることを確認する。関数は属性を含めてそのまま使う。
function extract(suite: string, start: string, end: RegExp) {
    const src = readFileSync(join(root, "benchmarks", suite, "main.rs"), "utf8");
    const first = src.indexOf(start);
    const ends = [...src.matchAll(end)];
    assert.equal(ends.length, 1, suite);
    const last = ends[0].index;
    assert.ok(first >= 0 && first === src.lastIndexOf(start) && last > first, suite);
    const text = src.slice(first, last);
    assert.ok(text.trimEnd().endsWith("}"), suite);
    return text;
}
const kernels = extract("recursive-fibonacci", "fn fib(n: i32)", /^#\[no_mangle\]/gm)
    + extract("fannkuch-redux", "#[inline(never)]", /^#\[cfg\(target_family = "wasm"\)\]\r?\n#\[no_mangle\]/gm);
const driver = readFileSync(join(root, "benchmarks/rust-browser.rs"), "utf8");

function build() {
    writeFileSync(product("kernels.rs"), kernels);
    writeFileSync(product("driver.rs"), driver);
    const rustc = process.env.RUSTC || "rustc";
    const version = execFileSync(rustc, ["-vV"], { encoding: "utf8", windowsHide: true }).trim();
    const host = version.match(/^host: (\S+)/m)?.[1];
    assert.ok(host, version);
    const flags = ["--edition=2021", "-Copt-level=3", "-Cpanic=abort", "-Ccodegen-units=1", "-Cstrip=symbols"];
    const commands = [
        ["--target=" + host, "--crate-type=bin", ...flags, "driver.rs", "-o", nativeName],
        ["--target=wasm32-unknown-unknown", "--crate-type=cdylib", ...flags, "driver.rs", "-o", "chrome.wasm"],
    ];
    for (const args of commands) {
        execFileSync(rustc, args, { cwd: dir, stdio: "inherit", windowsHide: true });
    }
    return { version, commands };
}

await benchmark(cases, { kernels: hash(kernels), driver: hash(driver) }, build);
