// Trunk が生成した Playground を、GitHub Pages と同じサブディレクトリから開く。
import type { Page } from "playwright-core";
import type { Terminal } from "@xterm/xterm";

const fs: typeof import("node:fs") = require("node:fs");
const http: typeof import("node:http") = require("node:http");
const path: typeof import("node:path") = require("node:path");

function serve(dist: string, wasmDelayMs = 0, beforeMain?: () => Promise<void> | undefined) {
    const root = path.resolve(dist);
    const mime: Record<string, string> = {
        ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".mjs": "text/javascript",
        ".wasm": "application/wasm", ".css": "text/css", ".json": "application/json", ".ttf": "font/ttf", ".woff2": "font/woff2",
    };
    const base = "/NEPLg2/";
    return http.createServer((req, res) => {
        const url = new URL(req.url!, "http://localhost");
        const relative = url.pathname.slice(base.length) || "index.html";
        const file = path.resolve(root, relative);
        if (!url.pathname.startsWith(base) || !file.startsWith(root + path.sep) || !fs.statSync(file, { throwIfNoEntry: false })?.isFile()) {
            res.writeHead(404).end();
            return;
        }
        res.setHeader("Content-Type", mime[path.extname(file)] ?? "application/octet-stream");
        const send = () => {
            if (!res.destroyed) fs.createReadStream(file).pipe(res);
        };
        const ready = relative === "dist_ts/main.js" && beforeMain?.();
        if (ready) ready.then(send, () => res.writeHead(503).end());
        else if (wasmDelayMs && file.endsWith(".wasm")) setTimeout(send, wasmDelayMs);
        else send();
    });
}

declare global {
    interface Window {
        playgroundScreen: Terminal;
        panelManager: {
            openFileInFocusedEditor(path: string): void;
            getFocusedTerminalRuntime(): { terminal: { screen: Terminal; shell: {
                cmdNeplg2(args: string[]): Promise<unknown>;
                vfs: { writeFile(path: string, text: string): void };
            } } };
            getFirstEditorRuntime(): { editor: {
                setLanguage(id: string): void;
                replaceDocument(doc: { path: string; text: string; editable: boolean }): void;
                getRawEditor(): {
                    text: string;
                    diagnostics: { code: string; startIndex: number; endIndex: number }[];
                    inputHandler: { handleHover(pos: number, x: number, y: number): Promise<void> };
                };
            } };
        };
    }
}

async function openPlayground(page: Page, url: string) {
    await page.goto(url, { waitUntil: "domcontentloaded" });
    await page.locator(".terminal-content .xterm").waitFor();
    // Service Worker による再読み込み後、端末の生成から操作対象の登録まで待つ。
    await page.waitForFunction(() => window.panelManager?.getFocusedTerminalRuntime()?.terminal.screen != null);
    await page.evaluate(async () => {
        window.playgroundScreen = window.panelManager.getFocusedTerminalRuntime().terminal.screen;
        await document.fonts.ready;
        window.playgroundScreen.focus();
    });
}

module.exports = { serve, openPlayground };
export type PlaygroundFixture = { serve: typeof serve; openPlayground: typeof openPlayground };
