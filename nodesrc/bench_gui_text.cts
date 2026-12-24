// Web プレビューの文字描画と背景の消去を個別に計測する。Canvas への転送時間は含まない。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path = require("node:path") as typeof import("node:path");
const { pathToFileURL } = require("node:url") as typeof import("node:url");

type Preview = typeof import("../web/src/gui-preview/bitmap-rasterizer.js");
type BufferModule = typeof import("../web/src/gui-preview/bitmap-buffer.js");
type Command = Extract<Parameters<Preview["rasterizeGuiPreviewCommand"]>[1], { kind: "text-run" }>;

function sample(draw: () => void) {
    for (let n = 0; n < 10; n++) draw();
    const times: number[] = [];
    for (let n = 0; n < 61; n++) {
        const before = performance.now();
        draw();
        times.push(performance.now() - before);
    }
    times.sort((a, b) => a - b);
    return { medianMs: +times[30].toFixed(3), p95Ms: +times[57].toFixed(3) };
}

async function main() {
    const root = process.argv[2] ?? path.join(__dirname, "../web/dist_ts/gui-preview");
    const file = (name: string) => pathToFileURL(path.resolve(root, name)).href;
    const { rasterizeGuiPreviewCommand }: Preview = await import(file("bitmap-rasterizer.js"));
    const { createGuiPreviewBitmapBuffer, fillGuiPreviewBitmapRect }: BufferModule =
        await import(file("bitmap-buffer.js"));
    const width = 1920, height = 1080;
    const background = { kind: "rgba8888", red: 13, green: 17, blue: 23, alpha: 255 } as const;
    const view = { left: 0, top: 0, scale: 1 };
    const image = createGuiPreviewBitmapBuffer(width, height, background);
    const measurements = [];
    const clear = () => fillGuiPreviewBitmapRect(image, 0, 0, width, height, background);
    measurements.push({ name: "clear", ...sample(clear) });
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
        }));
        const draw = () => {
            for (const cmd of commands) {
                const result = rasterizeGuiPreviewCommand(image, cmd, view);
                if (result.kind === "err") throw new Error(JSON.stringify(result.error));
            }
        };
        clear();
        draw();
        let pixels = 0;
        for (let i = 0; i < image.pixels.length; i += 4) {
            if (image.pixels[i] !== background.red) pixels++;
        }
        assert.ok(pixels > 0);
        measurements.push({ name, glyphs: commands.length * text.length, pixels, ...sample(draw) });
    }
    console.log(JSON.stringify({ node: process.version, v8: process.versions.v8, width, height, measurements }));
}

main().catch((error: unknown) => { console.error(error); process.exitCode = 1; });
