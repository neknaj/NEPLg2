// 描画命令の結果を、文字を一点ずつ展開する独立した実装と照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const test: typeof import("node:test") = require("node:test");
const path = require("node:path") as typeof import("node:path");
const { pathToFileURL } = require("node:url") as typeof import("node:url");
type Preview = typeof import("../web/src/gui-preview/bitmap-rasterizer.js");
type Presenter = typeof import("../web/src/gui-preview/bitmap-presenter.js");
type Command = Extract<Parameters<Preview["rasterizeGuiPreviewCommand"]>[1], { kind: "text-run" }>;
type ImageBuffer = Parameters<Preview["rasterizeGuiPreviewCommand"]>[0];
const loadModule = (name: string) => import(pathToFileURL(path.join(__dirname, "../web/dist_ts/gui-preview", name)).href);

const alphabet: Record<string, string[]> = {
    A: ["01110","10001","10001","11111","10001","10001","10001"],
    B: ["11110","10001","10001","11110","10001","10001","11110"],
    W: ["10001","10001","10001","10101","10101","10101","01010"],
    " ": Array(7).fill("00000"),
};

function image(width: number, offset: number): ImageBuffer {
    const pixels = new Uint8ClampedArray(new ArrayBuffer(width * 34 * 4 + offset + 8), offset, width * 34 * 4);
    for (let i = 0; i < pixels.length; i++) pixels[i] = (97 + 31 * i) % 256;
    return { width, height: 34, pixels };
}

function reference(image: ImageBuffer, command: Command) {
    const { pixels, width, height } = image;
    const { origin, color, text, align } = command;
    const scale = Math.max(1, Math.floor(command.size / 7));
    const length = (6 * text.length - 1) * scale;
    const start = origin.x - length * (align === "left" ? 0 : align === "center" ? 0.5 : 1);
    const alpha = color.alpha / 255;
    const rgba = [color.red, color.green, color.blue, 255];
    for (let i = 0; i < text.length; i++) {
        const glyph = alphabet[text[i].toUpperCase()];
        for (let y = 0; y < 7; y++) {
            for (let x = 0; x < 5; x++) {
                if (glyph[y][x] !== "1") continue;
                const left = start + (6 * i + x) * scale;
                const top = origin.y + y * scale;
                for (let row = Math.floor(top); row < Math.ceil(top + scale); row++) {
                    for (let col = Math.floor(left); col < Math.ceil(left + scale); col++) {
                        if (row < 0 || row >= height || col < 0 || col >= width) continue;
                        for (let c = 0; c < 4; c++) {
                            const p = 4 * (row * width + col) + c;
                            pixels[p] = Math.round(alpha * rgba[c] + (1 - alpha) * pixels[p]);
                        }
                    }
                }
            }
        }
    }
}

const viewport = { left: 0, top: 0, scale: 1 };
const color = { kind: "rgba8888" as const, red: 83, green: 255, blue: 7, alpha: 255 };

test("text pixels match at fractional origins, all alignments, clipping edges and different row strides", async () => {
    const { rasterizeGuiPreviewCommand }: Preview = await loadModule("bitmap-rasterizer.js");
    let n = 0;
    for (const size of [7, 14, 21, 28, 35]) {
        for (const align of ["left", "center", "right"] as const) {
            for (const alpha of [255, 0, 1, 127, 254]) {
                for (const [x, y] of [[1, 2], [-3, -4], [62.25, 7.5], [91, 25], [119, -1]]) {
                    const width = n++ % 2 === 0 ? 100 : 113;
                    const offset = [0, 4, 1][n % 3];
                    const actual = image(width, offset);
                    const expected = image(width, offset);
                    const cmd: Command = { kind: "text-run", origin: { x, y }, color: { ...color, alpha },
                        text: "aB W", size, align };
                    reference(expected, cmd);
                    assert.equal(rasterizeGuiPreviewCommand(actual, cmd, viewport).kind, "ok");
                    assert.deepEqual(new Uint8Array(actual.pixels.buffer), new Uint8Array(expected.pixels.buffer),
                        JSON.stringify({ width, offset, cmd }));
                }
            }
        }
    }
});

test("unsupported code points do not leave a partially drawn run", async () => {
    const { rasterizeGuiPreviewCommand }: Preview = await loadModule("bitmap-rasterizer.js");
    const buffer = image(45, 0);
    const before = buffer.pixels.slice();
    for (const text of ["A日", "A😀", "a".repeat(400) + "日"]) {
        const result = rasterizeGuiPreviewCommand(buffer,
            { kind: "text-run", origin: { x: 0, y: 1 }, text, size: 7, align: "left", color }, viewport);
        assert.deepEqual(result, {kind: "err", error: {kind: "unsupported-scalar", scalar: [...text].at(-1)!.codePointAt(0)}});
        assert.deepEqual(buffer.pixels, before);
    }
});

test("image presentation respects offsets, source replacement and shared memory updates", async () => {
    const { presentGuiPreviewBitmapToCanvas }: Presenter = await loadModule("bitmap-presenter.js");
    const previous = Object.getOwnPropertyDescriptor(globalThis, "ImageData");
    const frames: ImageData[] = [];
    const fake = { putImageData(frame: ImageData) { frames.push(frame); } } as unknown as CanvasRenderingContext2D;
    class TestImageData {
        data: Uint8ClampedArray;
        width: number;
        height: number;
        constructor(data: Uint8ClampedArray, width: number, height: number) {
            assert.ok(data.buffer instanceof ArrayBuffer);
            this.data = data;
            this.width = width;
            this.height = height;
        }
    }
    Object.defineProperty(globalThis, "ImageData", { configurable: true, value: TestImageData });
    try {
        const buffer = image(15, 4);
        presentGuiPreviewBitmapToCanvas(fake, buffer);
        assert.equal(frames[0].data.buffer, buffer.pixels.buffer);
        assert.equal(frames[0].data.byteOffset, 4);
        buffer.pixels[0] = 113;
        presentGuiPreviewBitmapToCanvas(fake, buffer);
        assert.equal(frames[1], frames[0]);
        assert.equal(frames[1].data[0], 113);
        buffer.pixels = new Uint8ClampedArray(new SharedArrayBuffer(buffer.pixels.length));
        presentGuiPreviewBitmapToCanvas(fake, buffer);
        assert.notEqual(frames[2], frames[0]);
        buffer.pixels[0] = 71;
        presentGuiPreviewBitmapToCanvas(fake, buffer);
        assert.equal(frames[3], frames[2]);
        assert.equal(frames[3].data[0], 71);
        assert.equal(frames[0].data[0], 113);
    } finally {
        if (previous) Object.defineProperty(globalThis, "ImageData", previous);
        else Reflect.deleteProperty(globalThis, "ImageData");
    }
});
