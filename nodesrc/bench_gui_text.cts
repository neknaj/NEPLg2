// Web プレビューの初回の文字描画と、被覆率を再利用する反復を分けて計測する。
// Node.js 上で画素バッファの合成までを扱う。Canvas への転送と画面表示は対象外である。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs = require("node:fs") as typeof import("node:fs");
const path = require("node:path") as typeof import("node:path");
const { pathToFileURL } = require("node:url") as typeof import("node:url");

type Preview = typeof import("../web/src/gui-preview/bitmap-rasterizer.js");
type BufferModule = typeof import("../web/src/gui-preview/bitmap-buffer.js");
type FontModule = typeof import("../web/src/gui-font/raster.js");
type VfsModule = typeof import("../web/src/runtime/vfs.js");
type Command = Extract<Parameters<Preview["prepareGuiPreviewCommands"]>[1][number], { kind: "text-run" }>;
type Prepared = Parameters<Preview["rasterizeGuiPreviewCommand"]>[1];
const warmup = 10, repetitions = 61;
const ms = (value: number) => +value.toFixed(3);

// 準備済みの命令を合成するときは計時の前に背景を消去する。結果の照合は計時後に行う。
function sample<T>(run: () => T, reset?: () => void, check?: (value: T) => void) {
    const times: number[] = [];
    for (let n = 0; n < warmup + repetitions; n++) {
        reset?.();
        const before = performance.now();
        const result = run();
        const elapsed = performance.now() - before;
        if (n >= warmup) times.push(elapsed);
        check?.(result);
    }
    times.sort((a, b) => a - b);
    const percentile = (p: number) => ms(times[Math.ceil(times.length * p) - 1]);
    return { medianMs: percentile(0.5), p95Ms: percentile(0.95) };
}

async function main() {
    const root = process.argv[2] ?? path.join(__dirname, "../web/dist_ts/gui-preview");
    const file = (name: string) => pathToFileURL(path.resolve(root, name)).href;
    const loading = performance.now();
    const { prepareGuiPreviewCommands, rasterizeGuiPreviewCommand }: Preview = await import(file("bitmap-rasterizer.js"));
    const { createGuiPreviewBitmapBuffer, fillGuiPreviewBitmapRect }: BufferModule =
        await import(file("bitmap-buffer.js"));
    const { VFS }: VfsModule = await import(file("../runtime/vfs.js"));
    const { createPreviewFont }: FontModule = await import(file("../gui-font/raster.js"));
    const vfs = new VFS();
    const resource = "fonts/HackGenConsoleNF-Regular.ttf";
    vfs.writeFile("/" + resource, fs.readFileSync(path.resolve(__dirname, "../web/src", resource)));
    const wasm = fs.readFileSync(path.resolve(root, "../gui-font/font-preview.wasm"));
    const module = await WebAssembly.compile(wasm);
    const loadAndCompileMs = ms(performance.now() - loading);
    const width = 1920, height = 1080;
    const background = { kind: "rgba8888", red: 13, green: 17, blue: 23, alpha: 255 } as const;
    const view = { left: 0, top: 0, scale: 1 };
    const image = createGuiPreviewBitmapBuffer(width, height, background);
    const measurements = [];
    const clear = () => fillGuiPreviewBitmapRect(image, 0, 0, width, height, background);
    const clearOnly = sample(clear);
    for (const name of ["repeated", "mixed", "translucent", "clipped"]) {
        const token = name === "repeated" ? "A" : "NEPLg2.1 > fn main 0123456789 +-* / ";
        const text = token.repeat(160).slice(0, 160);
        const commands: Command[] = Array.from({ length: 75 }, (_, row) => ({
            kind: "text-run",
            origin: { x: name === "clipped" ? -960 : 0, y: row * 14 },
            text: text.slice(row) + text.slice(0, row),
            color: { kind: "rgba8888", red: 184, green: 221, blue: 150, alpha: name === "translucent" ? 127 : 255 },
            size: 14,
            align: "left",
            writingMode: "horizontal-tb",
        }));
        // 色以外の条件が一致する場合も、各ケースの先頭では空のキャッシュを使う。
        const setup = performance.now();
        const font = createPreviewFont(module, vfs);
        const fontSetupMs = ms(performance.now() - setup);
        if (font.kind !== "ready") throw new Error(JSON.stringify(font));
        const prepare = () => {
            const result = prepareGuiPreviewCommands(image, commands, view, font);
            if (result.kind === "err") throw new Error(JSON.stringify(result.error));
            return result.commands;
        };
        const draw = (prepared: readonly Prepared[]) => {
            for (const cmd of prepared) {
                const result = rasterizeGuiPreviewCommand(image, cmd, view);
                if (result.kind === "err") throw new Error(JSON.stringify(result.error));
            }
        };

        const start = performance.now();
        clear();
        const cleared = performance.now();
        const initial = prepare();
        const prepared = performance.now();
        draw(initial);
        const drawn = performance.now();
        const first = {
            fontSetupMs, clearMs: ms(cleared - start), prepareMs: ms(prepared - cleared),
            drawMs: ms(drawn - prepared), clearPrepareDrawMs: ms(drawn - start),
        };
        assert.equal(initial.length, commands.length);
        const masks = initial.map(cmd => {
            assert.ok(cmd.kind === "text-mask" && cmd.mask.kind === "mask");
            return cmd.mask;
        });
        const checkReuse = (next: readonly Prepared[]) => {
            assert.equal(next.length, masks.length);
            for (let i = 0; i < next.length; i++) {
                const cmd = next[i];
                assert.ok(cmd.kind === "text-mask" && cmd.mask === masks[i], name + " mask " + i);
            }
        };
        const expected = image.pixels.slice();
        let pixels = 0;
        for (let i = 0; i < expected.length; i += 4) {
            if (expected[i] !== background.red) pixels++;
        }
        assert.ok(pixels > 0);
        const cachedPrepare = sample(prepare, undefined, checkReuse);
        const drawOnly = sample(() => draw(initial), clear);
        assert.deepEqual(image.pixels, expected);
        const cachedClearPrepareDraw = sample(() => {
            clear();
            const next = prepare();
            draw(next);
            return next;
        }, undefined, checkReuse);
        assert.deepEqual(image.pixels, expected);
        measurements.push({
            name, glyphs: commands.length * text.length, pixels,
            masks: masks.length, alphaBytes: masks.reduce((sum, mask) => sum + mask.alpha.byteLength, 0),
            first, cachedPrepare, drawOnly, cachedClearPrepareDraw,
        });
    }
    console.log(JSON.stringify({
        node: process.version, v8: process.versions.v8, width, height, resource, loadAndCompileMs,
        warmup, repetitions, presentation: "not-measured", clearOnly, measurements,
    }));
}

main().catch((error: unknown) => { console.error(error); process.exitCode = 1; });
