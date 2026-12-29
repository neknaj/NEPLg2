// NEPL の描画器を Web のホストに接続し、字形、配置、色、転送を照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const test: typeof import("node:test") = require("node:test");
const path = require("node:path") as typeof import("node:path");
const { pathToFileURL } = require("node:url") as typeof import("node:url");
type Preview = typeof import("../web/src/gui-preview/bitmap-rasterizer.js");
type Presenter = typeof import("../web/src/gui-preview/bitmap-presenter.js");
type Command = Extract<Parameters<Preview["prepareGuiPreviewCommands"]>[1][number], { kind: "text-run" }>;
type ImageBuffer = Parameters<Preview["rasterizeGuiPreviewCommand"]>[0];
type ReadyFont = Extract<import("../web/src/gui-font/raster.js").PreviewFont, { kind: "ready" }>;
type Request = import("../web/src/gui-font/raster.js").TextRequest;
type Modules = { rasterizer: Preview; buffer: typeof import("../web/src/gui-preview/bitmap-buffer.js"); font: ReadyFont };
const { loadGuiPreviewBitmapModules }: { loadGuiPreviewBitmapModules(): Promise<Modules> } =
    require("./test_web_gui_preview_renderer.js");
const { createHash } = require("node:crypto") as typeof import("node:crypto");
const loadModule = (name: string) => import(pathToFileURL(path.join(__dirname, "../web/dist_ts/gui-preview", name)).href);

const viewport = { left: 0, top: 0, scale: 1 };
const foreground = { kind: "rgba8888" as const, red: 243, green: 123, blue: 29, alpha: 219 };
const background = { kind: "rgba8888" as const, red: 5, green: 15, blue: 44, alpha: 255 };
const sample: Command = { kind: "text-run", origin: { x: 4, y: 7 }, text: "AあO",
    size: 28, align: "left", color: foreground, writingMode: "horizontal-tb" };

function image(width: number, offset: number): ImageBuffer {
    const pixels = new Uint8ClampedArray(new ArrayBuffer(width * 34 * 4 + offset + 8), offset, width * 34 * 4);
    for (let i = 0; i < pixels.length; i++) pixels[i] = (97 + 31 * i) % 256;
    return { width, height: 34, pixels };
}

function draw(m: Modules, frames: readonly import("../web/src/gui-preview/commands.js").GuiPreviewDrawCommand[],
    buffer = m.buffer.createGuiPreviewBitmapBuffer(80, 40, background), view = viewport) {
    const prepared = m.rasterizer.prepareGuiPreviewCommands(buffer, frames, view, m.font);
    assert.equal(prepared.kind, "ok");
    for (const command of prepared.commands) {
        assert.equal(m.rasterizer.rasterizeGuiPreviewCommand(buffer, command, view).kind, "ok");
    }
    return buffer.pixels;
}

test("Web の合成結果は輪郭から独立に算出した RGBA8888 と一致する", async () => {
    const m = await loadGuiPreviewBitmapModules();
    // test_gui_font_pixels.js と同じ輪郭、基準線 31 と 17、前景色、背景色を使用する。
    const cases: [Partial<Command>, string][] = [
        [{}, "c9c6c4b14dd2fffabb9affb47529212bc2796157dae4c9f07ce733f1a1fa7ef5"],
        [{ text: "A O" }, "b5272a5d3352ae5ce0b194b22e658c543706ab13c1c041bbec949ff5393eba29"],
        [{ origin: { x: -7, y: -7 } }, "36cba329a660067cf19fe00ad71043946ae82ed4c72f94e52c38361f63fa2d12"],
        [{ text: "" }, "e5abe20ce07115243add932e2477601fe3684a05fc45f122f12818f1497fa8fd"],
    ];
    for (const [overrides, expected] of cases) {
        const pixels = draw(m, [{ ...sample, ...overrides }]);
        assert.equal(createHash("sha256").update(pixels).digest("hex"), expected);
    }
    assert.notDeepEqual(draw(m, [{ ...sample, text: "a" }]), draw(m, [{ ...sample, text: "A" }]));
    const cover = { kind: "fill-rect" as const, rect: { x: 0, y: 0, width: 80, height: 40 }, color: background };
    assert.deepEqual(draw(m, [sample, cover]), draw(m, []));
    assert.deepEqual(draw(m, [cover, sample]), draw(m, [sample]));
});

test("2×2 の白マスクを任意の背景に一度ずつ合成し、繰り返し使用できる", async () => {
    const { font, buffer } = await loadGuiPreviewBitmapModules();
    const mask = { kind: "mask" as const, left: 1, top: 1, width: 5, height: 256,
        alpha: Uint8Array.from({ length: 5 * 256 }, (_, i) => Math.floor((i % 5) * 255 / 4)) };
    const saved = mask.alpha.slice();
    const target = buffer.createGuiPreviewBitmapBuffer(7, 258, background);
    for (let y = 0; y < 256; y++) {
        for (let x = 1; x <= 5; x++) target.pixels[4 * ((y + 1) * target.width + x) + 3] = y;
    }
    const original = target.pixels.slice();
    const expected = target.pixels.slice();
    for (let alpha = 0; alpha < 256; alpha++) {
        const color = { ...foreground, alpha };
        target.pixels.set(original);
        expected.set(original);
        assert.equal(font.composite(target, mask, color), undefined);
        for (let y = 0; y < 256; y++) {
            for (let x = 0; x < 5; x++) {
                const at = 4 * ((y + 1) * target.width + x + 1);
                buffer.writeGuiPreviewBitmapColor(expected, at, color, Math.floor(alpha * x / 4));
            }
        }
        assert.deepEqual(target.pixels, expected, "alpha " + alpha);
    }
    const second = { ...background, alpha: 128 };
    assert.equal(font.composite(target, mask, second), undefined);
    for (let i = 0; i < saved.length; i++) {
        const x = i % 5;
        const at = 4 * ((Math.floor(i / 5) + 1) * target.width + x + 1);
        buffer.writeGuiPreviewBitmapColor(expected, at, second, Math.floor(second.alpha * x / 4));
    }
    assert.deepEqual(target.pixels, expected);
    assert.deepEqual(mask.alpha, saved);
});

test("不正な転送範囲は画素を更新する前に棄却する", async () => {
    const { font } = await loadGuiPreviewBitmapModules();
    const target = image(5, 1);
    const before = target.pixels.slice();
    const mask = { kind: "mask" as const, left: 2, top: 32, width: 3, height: 2, alpha: new Uint8Array(6).fill(255) };
    for (const change of [{ left: -1 }, { left: 3 }, { top: 33 }, { width: 0 },
        { width: 1.5 }, { height: 3 }, { alpha: new Uint8Array(5) }, { alpha: new Uint8Array(7) }]) {
        assert.equal(font.composite(target, { ...mask, ...change }, foreground), "text-transfer");
        assert.deepEqual(target.pixels, before);
    }
    const short = { ...target, pixels: target.pixels.subarray(1) };
    assert.equal(font.composite(short, mask, foreground), "text-transfer");
    assert.deepEqual(target.pixels, before);
    assert.equal(font.composite(target, mask, foreground), undefined);
    assert.notDeepEqual(target.pixels, before);
});

test("縦書きの改行は左へ、横書きの改行は下へ 1 em 進む", async () => {
    const m = await loadGuiPreviewBitmapModules();
    for (const writingMode of ["horizontal-tb", "vertical-rl"] as const) {
        const first = { ...sample, size: 18, origin: { x: 34, y: 2 }, text: "あ", writingMode };
        const next = { ...first, origin: writingMode === "vertical-rl" ? { x: 16, y: 2 } : { x: 34, y: 20 }, text: "い" };
        const expected = draw(m, [first, next]);
        assert.notDeepEqual(expected, draw(m, [first]));
        for (const newline of ["\n", "\r", "\r\n"]) {
            assert.deepEqual(draw(m, [{ ...first, text: "あ" + newline + "い" }]), expected);
        }
    }
});

test("小書き仮名の字形とマスクは縦書きと横書きで区別する", async () => {
    const m = await loadGuiPreviewBitmapModules();
    const vertical: Request = {
        text: "ぁっゃ\nッヵヶ", x: 48, y: 1, em: 16, width: 104, height: 72, mode: "vertical-rl", align: "left",
    };
    const horizontal: Request = { ...vertical, mode: "horizontal-tb" };
    const first = m.font.rasterize([vertical, horizontal]);
    const second = m.font.rasterize([{ ...horizontal }, { ...vertical }]);
    assert.equal(first.kind, "ok");
    assert.equal(second.kind, "ok");
    assert.notEqual(first.masks[0], first.masks[1]);
    assert.equal(first.masks[0], second.masks[1]);
    assert.equal(first.masks[1], second.masks[0]);

    // test_gui_font_pixels.js で縦組み用と横組み用の各 6 字の輪郭から算出した RGBA8888。
    // em が 16 のときに基準線は上端から 14 px であり、最初の基準線は y = 15 になる。
    for (const [request, digest] of [
        [vertical, "ab13a4b9a4683e6e6af3305bab100249c8f26b3479987d7509ce16148519ad9d"],
        [horizontal, "ff0a94d58235ad8085bca7b88863580a62883c21a43ca60a11a76d7a346023e9"],
    ] as const) {
        const buffer = m.buffer.createGuiPreviewBitmapBuffer(request.width, request.height, background);
        const pixels = draw(m, [{
            ...sample, text: request.text, size: request.em, writingMode: request.mode,
            origin: { x: request.x, y: request.y },
        }], buffer);
        assert.equal(createHash("sha256").update(pixels).digest("hex"), digest, request.mode);
    }
});

test("空白の送り幅と透明な画素はマスクの再利用後も変化しない", async () => {
    const { font } = await loadGuiPreviewBitmapModules();
    for (const mode of ["horizontal-tb", "vertical-rl"] as const) {
        const request: Request = { text: "\u3000A", x: 8, y: 2, em: 16, width: 80, height: 40, mode, align: "left" };
        // 同梱書体の横書きで U+3000 の送り幅は U+0020 の 2 倍、縦書きでは同じ 1 em である。
        const equivalent = { ...request, text: mode === "horizontal-tb" ? "  A" : " A" };
        const blank = { ...request, text: " \u3000" };
        const first = font.rasterize([request, equivalent, blank]);
        assert.equal(first.kind, "ok");
        const [full, spaces, empty] = first.masks;
        assert.equal(full.kind, "mask");
        assert.ok(full.alpha.some(alpha => alpha > 0));
        assert.deepEqual(full, spaces);
        if (empty.kind === "mask") assert.ok(empty.alpha.every(alpha => alpha === 0));
        const pair = { ...request, height: 72, text: "A\u3000A" };
        const narrow = { ...pair, text: mode === "horizontal-tb" ? "A  A" : "A A" };
        const second = font.rasterize([blank, request, pair, narrow]);
        assert.equal(second.kind, "ok");
        assert.equal(second.masks[0], empty);
        assert.equal(second.masks[1], full);
        assert.equal(second.masks[2].kind, "mask");
        assert.deepEqual(second.masks[2], second.masks[3]);
    }
});

test("整列、表示倍率、画像の行幅と画素列の先頭位置を区別する", async () => {
    const m = await loadGuiPreviewBitmapModules();
    for (const offset of [0, 1, 4]) {
        for (const width of [32, 79]) {
            // 同梱書体の A の送り幅は 540 / 1024 em。28 px では切り上げて 15 px。
            const a = { ...sample, text: "A", origin: { x: 12, y: 1 } };
            const expected = draw(m, [a], image(width, offset));
            for (const [align, x] of [["center", 19], ["right", 27]] as const) {
                assert.deepEqual(draw(m, [{ ...a, align, origin: { x, y: 1 } }], image(width, offset)), expected);
            }
            assert.deepEqual(draw(m, [{ ...a, size: 14, origin: { x: 5.75, y: 0.5 } }], image(width, offset),
                { left: 0.5, top: 0, scale: 2 }), expected);
        }
    }
    const clear = m.buffer.createGuiPreviewBitmapBuffer(1, 1, { ...background, alpha: 0 });
    m.buffer.writeGuiPreviewBitmapPixel(clear, 0, 0, foreground);
    assert.deepEqual([...clear.pixels], [243, 123, 29, 219]);
    m.buffer.writeGuiPreviewBitmapPixel(clear, 0, 0, { ...background, alpha: 85 });
    const red = Math.floor((5 * 85 * 255 + 243 * 219 * 170) / (85 * 255 + 219 * 170));
    assert.equal(clear.pixels[0], red);
    assert.equal(clear.pixels[3], Math.floor((85 * 255 + 219 * 170) / 255));
});

test("文字列の失敗で描画途中の画像を公開せず、次のフレームを処理する", async () => {
    const m = await loadGuiPreviewBitmapModules();
    const buffer = image(80, 1);
    const before = buffer.pixels.slice();
    for (const [text, kind] of [["A\u0378", "missing-glyph"], ["A\u{10ffff}", "unsupported-cmap"],
        ["A\ud800", "invalid-text"], ["\udffe", "invalid-text"]]) {
        const result = m.rasterizer.prepareGuiPreviewCommands(buffer, [sample, { ...sample, text }], viewport, m.font);
        assert.deepEqual(result, { kind: "err", error: { kind } });
        assert.deepEqual(buffer.pixels, before);
    }
    for (const size of [-1, 0, Infinity, 1025]) {
        const result = m.rasterizer.prepareGuiPreviewCommands(buffer, [{ ...sample, size }], viewport, m.font);
        assert.equal(result.kind, "err");
    }
    assert.equal(m.rasterizer.prepareGuiPreviewCommands(buffer, [], viewport, { kind: "loading" }).kind, "ok");
    assert.deepEqual(m.rasterizer.prepareGuiPreviewCommands(buffer, [sample], viewport, { kind: "loading" }),
        { kind: "err", error: { kind: "font-loading" } });
    assert.deepEqual(draw(m, [{ ...sample, origin: { x: 200, y: 0 } }], buffer), before);
    assert.notDeepEqual(draw(m, [sample], buffer), before);
});

test("同一書体内の同じ要求だけを共有し、空の要求にも 1 回応答する", async () => {
    const m = await loadGuiPreviewBitmapModules();
    const r: Request = { text: "A", x: 4, y: 7, em: 28, width: 80, height: 40, mode: "horizontal-tb", align: "left" };
    const first = m.font.rasterize([r, { ...r }, { ...r, width: 0 }, { ...r, text: "" }]);
    assert.equal(first.kind, "ok");
    assert.equal(first.masks.length, 4);
    assert.equal(first.masks[0], first.masks[1]);
    assert.deepEqual(first.masks.slice(2), [{ kind: "empty" }, { kind: "empty" }]);
    const second = m.font.rasterize([{ ...r, mode: "vertical-rl" }, r, { ...r, align: "right" }]);
    assert.equal(second.kind, "ok");
    assert.equal(first.masks[0], second.masks[1]);
    assert.notEqual(second.masks[0], second.masks[1]);
    assert.notEqual(second.masks[1], second.masks[2]);
    const many = m.font.rasterize(Array.from({ length: 130 }, (_, i) => ({ ...r, x: 100 + i })));
    assert.equal(many.kind, "ok");
    const again = m.font.rasterize([r]);
    assert.equal(again.kind, "ok");
    assert.notEqual(first.masks[0], again.masks[0]);
    assert.deepEqual(first.masks[0], again.masks[0]);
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
