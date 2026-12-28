// Windows の常駐プロセスと Chrome で、同じ引数なしの関数を指定回数だけ実行する。
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { createInterface } from "node:readline";
import type { Page } from "../web/node_modules/playwright-core/index.d.ts";

const requireWeb = createRequire(new URL("../web/package.json", import.meta.url));
const { chromium }: typeof import("../web/node_modules/playwright-core/index.d.ts") = requireWeb("playwright-core");

export function launchChrome() {
    return chromium.launch(process.env.CHROME_PATH ?
        { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
}

export async function startNative(exe: string) {
    const child = spawn(exe, [], { windowsHide: true, stdio: ["pipe", "pipe", "inherit"] });
    const exit = new Promise<number | null>((resolve, reject) => {
        child.on("error", reject);
        child.on("exit", resolve);
    });
    const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
    const first = await lines.next();
    assert.equal(first.value, "ready");
    return {
        async run(count: number) {
            child.stdin.write(String(count) + "\n");
            const line = await lines.next();
            assert.equal(line.done, false);
            const [result, ms] = line.value.split(" ").map(Number);
            return { result, ms };
        },
        async end() {
            child.stdin.end();
            assert.equal(await exit, 0);
        },
    };
}

export function median(values: number[]) {
    values.sort((a, b) => a - b);
    const k = Math.floor(values.length / 2);
    return (values[k] + values[values.length - k - 1]) / 2;
}

export async function loadWasm(page: Page, file: string, route: string) {
    await page.evaluate(({ data, route }) => {
        const mod = new WebAssembly.Module(Uint8Array.from(atob(data), c => c.charCodeAt(0)));
        if (WebAssembly.Module.imports(mod).length) throw Error("unexpected host imports");
        const api = new WebAssembly.Instance(mod, {}).exports;
        const kernel = api.nepl_test_main ?? api.run ?? api.main;
        if (typeof kernel !== "function") throw Error("missing entry point");
        Object.assign(globalThis, { [route]: kernel });
    }, { data: readFileSync(file, "base64"), route });
}

export async function runWasm(page: Page, route: string, loops: number) {
    return page.evaluate(({ route, loops }) => {
        const work = (globalThis as unknown as Record<string, () => number>)[route];
        let result = 0;
        const t = performance.now();
        for (let i = 0; i < loops; ++i) result = (result + work()) >>> 0;
        return { result, ms: performance.now() - t };
    }, { route, loops });
}
