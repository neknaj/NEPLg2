// Chrome の Run ボタンに対する click イベントから最初の標準出力の受信までを測定する。
// 通常の回帰検査と独立して起動し、時間に影響するポーリングを測定区間に含めない。
import type { Page } from "playwright-core";

const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const { once }: typeof import("node:events") = require("node:events");
const { chromium }: typeof import("playwright-core") = require("playwright-core");
const { serve, openPlayground }: import("./playground_fixture.cts").PlaygroundFixture = require("./playground_fixture.cts");

const source = `#entry main
#target std
#no_prelude
#import "std/stdio" as *
fn main %impure fn void unit \\void: println "Run ready"
`;
const program = "/work/startup.nepl";

async function measure(page: Page, prepared: boolean) {
    return page.evaluate(async ({ source, program, prepared }) => {
        const manager = window.panelManager;
        const { shell } = manager.getFocusedTerminalRuntime().terminal;
        const button = document.querySelector<HTMLButtonElement>("#run-button")!;
        const original = Worker.prototype.postMessage;
        const edits = "/work/extra.nepl";
        let started = 0;
        let compiled = 0;
        let analysisRequests = 0;
        let readyAt = 0;
        const output = new TextDecoder();
        let begin = 0;
        let first = 0;
        let result = "";
        let module: boolean | null = null;
        let timer: number;
        const sample = new Promise<void>((resolve, reject) => {
            timer = window.setTimeout(() => reject(new Error("The program did not write its first line.")), 90000);
            const launch = () => {
                // 実行開始時の入力は同一である。変更が検査の前か後かだけを変える。
                if (!prepared) shell.vfs.writeFile(edits, "#no_prelude\n");
                button.addEventListener("click", () => { started = performance.now(); }, { capture: true, once: true });
                button.click();
            };
            Worker.prototype.postMessage = function(message: any, ...extra: any[]) {
                if (message.type === "analyze" && message.text === source) {
                    ++analysisRequests;
                    const onReady = ({ data }: MessageEvent) => {
                        if (data.requestId !== message.requestId) return;
                        this.removeEventListener("message", onReady);
                        if (!(data.prepared?.module instanceof WebAssembly.Module)) {
                            reject(new Error("Editor preparation failed: " + JSON.stringify(data.diagnostics)));
                            return;
                        }
                        if (readyAt) return;
                        readyAt = performance.now();
                        // 分析用のリスナーが処理した後、次のイベントで実行を要求する。
                        window.setTimeout(launch, 0);
                    };
                    this.addEventListener("message", onReady);
                }
                if (started && message.type === "execute-neplg2") ++compiled;
                if (started && message.type === "run-wasm") {
                    module = message.bin instanceof WebAssembly.Module;
                    const onOutput = ({ data }: MessageEvent) => {
                        if (data.type === "stdout" && data.fd === 1 && data.data.length > 0) {
                            if (!first) first = performance.now();
                            result += output.decode(data.data, { stream: true });
                        }
                        if (data.type === "error" || data.type === "exit") {
                            this.removeEventListener("message", onOutput);
                            if (data.type === "error" || data.code) reject(new Error(data.message || "Program failed."));
                            else resolve();
                        }
                    };
                    this.addEventListener("message", onOutput);
                }
                return Reflect.apply(original, this, [message, ...extra]);
            };
            if (prepared) shell.vfs.writeFile(edits, "#no_prelude\n");
            shell.vfs.writeFile(program, "#no_prelude\n");
            manager.openFileInFocusedEditor(program);
            begin = performance.now();
            manager.getFirstEditorRuntime().editor.replaceDocument({ path: program, text: source, editable: true });
        });
        try {
            await sample;
            return { prepared, module, compiled, analysisRequests, result, editToReady: readyAt - begin, firstOutput: first - started };
        } finally {
            clearTimeout(timer!);
            Worker.prototype.postMessage = original;
        }
    }, { program, source, prepared });
}

async function main() {
    const pairs = Number(process.argv[2] ?? "5");
    if (!Number.isInteger(pairs) || pairs < 1) throw new Error("Expected a positive number of pairs.");
    const dist = process.env.NEPL_DIST || (fs.existsSync("dist/index.html") ? "dist" : "web/dist");
    const server = serve(dist);
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    const address = server.address();
    assert.ok(address && typeof address !== "string");
    const url = "http://127.0.0.1:" + address.port + "/NEPLg2/";
    try {
        const browser = await chromium.launch(process.env.CHROME_PATH
            ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
        try {
            for (let i = 0; i < pairs; ++i) {
                for (const prepared of i % 2 ? [true, false] : [false, true]) {
                    const page = await browser.newPage({ viewport: { width: 1340, height: 900 } });
                    page.on("pageerror", error => console.error(error));
                    try {
                        await openPlayground(page, url);
                        const value = await measure(page, prepared);
                        assert.equal(value.result, "Run ready\n");
                        assert.equal(value.module, prepared);
                        assert.equal(value.compiled, prepared ? 0 : 1);
                        assert.ok(value.firstOutput >= 0 && value.editToReady > 0);
                        console.log(JSON.stringify({ date: new Date().toISOString(), chrome: browser.version(), pair: i, ...value }));
                    } finally {
                        await page.close();
                    }
                }
            }
        } finally {
            await browser.close();
        }
    } finally {
        server.close();
    }
}

main().catch(error => {
    console.error(error);
    process.exitCode = 1;
});
