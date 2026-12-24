import {
    fillGuiPreviewBitmapRect,
    guiPreviewPixelWords,
    opaquePixelValue,
    type GuiPreviewBitmapBuffer,
} from './bitmap-buffer.js';
import type {
    GuiPreviewColor,
    GuiPreviewDrawCommand,
    GuiPreviewTextAlign,
} from './commands.js';

export type GuiPreviewBitmapViewport = {
    left: number;
    top: number;
    scale: number;
};

export type GuiPreviewRasterizeError =
    | { kind: 'unsupported-scalar'; scalar: number }
    | { kind: 'invalid-geometry'; commandKind: GuiPreviewDrawCommand['kind'] };

export type GuiPreviewRasterizeResult =
    | { kind: 'ok' }
    | { kind: 'err'; error: GuiPreviewRasterizeError };

type BitmapGlyph = {
    spans: Uint8Array;
    cells: Uint8Array;
    offsets: (Uint32Array | undefined)[];
    stride: number;
};

type GuiPreviewBitmapGlyphsResult =
    | { kind: 'ok'; value: readonly BitmapGlyph[] }
    | { kind: 'err'; error: GuiPreviewRasterizeError };

export function rasterizeGuiPreviewCommand(
    buffer: GuiPreviewBitmapBuffer,
    command: GuiPreviewDrawCommand,
    viewport: GuiPreviewBitmapViewport,
): GuiPreviewRasterizeResult {
    if (command.kind === 'fill-rect') {
        return rasterizeGuiPreviewFillRect(buffer, command, viewport);
    }
    if (command.kind === 'rgba-row') {
        return rasterizeGuiPreviewRgbaRow(buffer, command, viewport);
    }
    return rasterizeGuiPreviewTextRun(buffer, command, viewport);
}

export function rasterizeGuiPreviewRgbaRow(
    buffer: GuiPreviewBitmapBuffer,
    command: Extract<GuiPreviewDrawCommand, { kind: 'rgba-row' }>,
    viewport: GuiPreviewBitmapViewport,
): GuiPreviewRasterizeResult {
    if (!guiPreviewPositiveFinite(command.cellWidth) || !guiPreviewPositiveFinite(command.cellHeight)) {
        return guiPreviewRasterizeErr({ kind: 'invalid-geometry', commandKind: command.kind });
    }
    if (command.pixels.length === 0) {
        return guiPreviewRasterizeOk();
    }
    let runStart = 0;
    while (runStart < command.pixels.length) {
        const color = command.pixels[runStart];
        let runEnd = runStart + 1;
        while (runEnd < command.pixels.length && guiPreviewColorEquals(color, command.pixels[runEnd])) {
            runEnd += 1;
        }
        fillGuiPreviewBitmapRect(
            buffer,
            viewport.left + (command.origin.x + runStart * command.cellWidth) * viewport.scale,
            viewport.top + command.origin.y * viewport.scale,
            (runEnd - runStart) * command.cellWidth * viewport.scale,
            command.cellHeight * viewport.scale,
            color,
        );
        runStart = runEnd;
    }
    return guiPreviewRasterizeOk();
}

function rasterizeGuiPreviewFillRect(
    buffer: GuiPreviewBitmapBuffer,
    command: Extract<GuiPreviewDrawCommand, { kind: 'fill-rect' }>,
    viewport: GuiPreviewBitmapViewport,
): GuiPreviewRasterizeResult {
    if (!guiPreviewNonNegativeFinite(command.rect.width) || !guiPreviewNonNegativeFinite(command.rect.height)) {
        return guiPreviewRasterizeErr({ kind: 'invalid-geometry', commandKind: command.kind });
    }
    if (command.rect.width === 0 || command.rect.height === 0) {
        return guiPreviewRasterizeOk();
    }
    fillGuiPreviewBitmapRect(
        buffer,
        viewport.left + command.rect.x * viewport.scale,
        viewport.top + command.rect.y * viewport.scale,
        command.rect.width * viewport.scale,
        command.rect.height * viewport.scale,
        command.color,
    );
    return guiPreviewRasterizeOk();
}

function rasterizeGuiPreviewTextRun(
    buffer: GuiPreviewBitmapBuffer,
    command: Extract<GuiPreviewDrawCommand, { kind: 'text-run' }>,
    viewport: GuiPreviewBitmapViewport,
): GuiPreviewRasterizeResult {
    const glyphScale = Math.max(1, Math.floor(command.size * viewport.scale / 7));
    const glyphs = guiPreviewBitmapGlyphs(command.text);
    if (glyphs.kind === 'err') {
        return glyphs;
    }
    const textWidth = measureGuiPreviewBitmapText(glyphs.value.length, glyphScale);
    const startX = alignGuiPreviewBitmapText(
        viewport.left + command.origin.x * viewport.scale,
        textWidth,
        command.align,
    );
    const startY = viewport.top + command.origin.y * viewport.scale;
    const color = command.color;
    if (color.alpha <= 0 || startY >= buffer.height || startY + 7 * glyphScale <= 0) {
        return guiPreviewRasterizeOk();
    }
    const words = color.alpha >= 255 ? guiPreviewPixelWords(buffer.pixels) : undefined;
    const pixel = words ? opaquePixelValue(color) : 0;
    const blend = words ? undefined : guiPreviewCoverageTable(color);
    // 半透明色で座標が整数でない場合、隣り合う点が同一画素に重なる。
    // 個々の点を元の順序で合成し、拡大時の丸めと重なりを保持する。
    const individual = !words && (!Number.isInteger(startX) || !Number.isInteger(startY));
    const contiguous = Number.isInteger(startX) && Number.isInteger(startY)
        && glyphScale <= 4 && startY >= 0 && startY + 7 * glyphScale <= buffer.height;
    let cursorX = startX;
    for (const glyph of glyphs.value) {
        if (cursorX >= buffer.width) break;
        const endX = cursorX + GUI_PREVIEW_BITMAP_GLYPH_WIDTH * glyphScale;
        if (contiguous && cursorX >= 0 && endX <= buffer.width) {
            const offsets = glyphOffsets(glyph, glyphScale, buffer.width);
            const base = startY * buffer.width + cursorX;
            if (words) {
                for (let j = 0; j < offsets.length; j++) words[base + offsets[j]] = pixel;
            } else if (blend) {
                for (let j = 0; j < offsets.length; j++) {
                    blendPixel(buffer.pixels, (base + offsets[j]) * 4, blend);
                }
            }
        } else if (endX > 0) {
            drawGuiPreviewBitmapGlyph(buffer, individual ? glyph.cells : glyph.spans,
                cursorX, startY, glyphScale, words, pixel, blend);
        }
        cursorX += (GUI_PREVIEW_BITMAP_GLYPH_WIDTH + 1) * glyphScale;
    }
    return guiPreviewRasterizeOk();
}

function measureGuiPreviewBitmapText(glyphCount: number, glyphScale: number): number {
    if (glyphCount === 0) {
        return 0;
    }
    return (glyphCount * GUI_PREVIEW_BITMAP_GLYPH_WIDTH + Math.max(0, glyphCount - 1)) * glyphScale;
}

function alignGuiPreviewBitmapText(x: number, width: number, align: GuiPreviewTextAlign): number {
    if (align === 'left') {
        return x;
    }
    if (align === 'center') {
        return x - width / 2;
    }
    if (align === 'right') {
        return x - width;
    }
    const neverAlign: never = align;
    return neverAlign;
}

// 画面内に収まる整数倍の文字では、行幅と倍率から各画素の相対位置を一度だけ求める。
// 行幅を変更したときは位置を再計算する。大きな倍率は区間のまま描画する。
function glyphOffsets(glyph: BitmapGlyph, scale: number, stride: number): Uint32Array {
    if (glyph.stride !== stride) {
        glyph.offsets.length = 0;
        glyph.stride = stride;
    }
    const cached = glyph.offsets[scale];
    if (cached) return cached;
    const offsets = new Uint32Array(glyph.cells.length / 3 * scale * scale);
    let pos = 0;
    const spans = glyph.spans;
    for (let i = 0; i < spans.length; i += 3) {
        const start = (spans[i + 1] * stride + spans[i]) * scale;
        const length = spans[i + 2] * scale;
        for (let row = 0; row < scale; row++) {
            const index = start + row * stride;
            for (let dx = 0; dx < length; dx++) offsets[pos++] = index + dx;
        }
    }
    glyph.offsets[scale] = offsets;
    return offsets;
}

function blendPixel(pixels: Uint8ClampedArray, index: number, blend: Uint8ClampedArray) {
    pixels[index] = blend[pixels[index]];
    pixels[index + 1] = blend[256 + pixels[index + 1]];
    pixels[index + 2] = blend[512 + pixels[index + 2]];
    pixels[index + 3] = blend[768 + pixels[index + 3]];
}

function drawGuiPreviewBitmapGlyph(
    buffer: GuiPreviewBitmapBuffer,
    spans: Uint8Array,
    x: number,
    y: number,
    scale: number,
    words: Uint32Array | undefined,
    pixel: number,
    blend: Uint8ClampedArray | undefined,
) {
    const { pixels, width, height } = buffer;
    for (let i = 0; i < spans.length; i += 3) {
        const start = x + spans[i] * scale;
        const line = y + spans[i + 1] * scale;
        const left = Math.max(0, Math.floor(start));
        const right = Math.min(width, Math.ceil(start + spans[i + 2] * scale));
        const top = Math.max(0, Math.floor(line));
        const bottom = Math.min(height, Math.ceil(line + scale));
        for (let row = top; row < bottom; row++) {
            const offset = row * width;
            if (words) {
                for (let index = offset + left; index < offset + right; index++) words[index] = pixel;
            } else if (blend) {
                const limit = (offset + right) * 4;
                for (let index = (offset + left) * 4; index < limit; index += 4) {
                    blendPixel(pixels, index, blend);
                }
            }
        }
    }
}

// 同じ色の画素を連続して合成するため、各成分の変換結果を一度だけ計算する。
const blendTable = new Uint8ClampedArray(4 * 256);
let blendColor: GuiPreviewColor | undefined;

function guiPreviewCoverageTable(color: GuiPreviewColor): Uint8ClampedArray {
    if (blendColor && guiPreviewColorEquals(color, blendColor)) return blendTable;
    const alpha = Math.min(1, color.alpha / 255);
    for (let channel = 0; channel < 256; channel++) {
        const existing = channel * (1 - alpha);
        blendTable[channel] = Math.round(color.red * alpha + existing);
        blendTable[256 + channel] = Math.round(color.green * alpha + existing);
        blendTable[512 + channel] = Math.round(color.blue * alpha + existing);
        blendTable[768 + channel] = Math.round(255 * alpha + existing);
    }
    blendColor = { ...color };
    return blendTable;
}

function prepareBitmapGlyph(rows: readonly string[]): BitmapGlyph {
    const spans: number[] = [];
    const cells: number[] = [];
    for (const [row, line] of rows.entries()) {
        for (let x = 0; x < line.length;) {
            if (line[x] !== '1') {
                x++;
                continue;
            }
            const left = x;
            while (x < line.length && line[x] === '1') {
                cells.push(x++, row, 1);
            }
            spans.push(left, row, x - left);
        }
    }
    return { spans: Uint8Array.from(spans), cells: Uint8Array.from(cells), offsets: [], stride: 0 };
}

// 文字列全体の検証後に描画を開始する。未対応の文字が末尾にあっても部分描画を避ける。
const glyphRuns = new Map<string, GuiPreviewBitmapGlyphsResult>();

function guiPreviewBitmapGlyphs(text: string): GuiPreviewBitmapGlyphsResult {
    const cached = glyphRuns.get(text);
    if (cached) return cached;
    const glyphs: BitmapGlyph[] = [];
    for (const character of text) {
        const glyph = preparedGlyphs.get(character.toUpperCase());
        if (!glyph) {
            return { kind: 'err', error: { kind: 'unsupported-scalar', scalar: character.codePointAt(0) ?? 0 } };
        }
        glyphs.push(glyph);
    }
    const result = { kind: 'ok', value: glyphs } as const;
    if (text.length <= 256) {
        if (glyphRuns.size >= 128) {
            const first = glyphRuns.keys().next();
            if (!first.done) glyphRuns.delete(first.value);
        }
        glyphRuns.set(text, result);
    }
    return result;
}

function guiPreviewColorEquals(left: GuiPreviewColor, right: GuiPreviewColor): boolean {
    return left.red === right.red
        && left.green === right.green
        && left.blue === right.blue
        && left.alpha === right.alpha;
}

function guiPreviewNonNegativeFinite(value: number): boolean {
    return Number.isFinite(value) && value >= 0;
}

function guiPreviewPositiveFinite(value: number): boolean {
    return Number.isFinite(value) && value > 0;
}

function guiPreviewRasterizeOk(): GuiPreviewRasterizeResult {
    return { kind: 'ok' };
}

function guiPreviewRasterizeErr(error: GuiPreviewRasterizeError): GuiPreviewRasterizeResult {
    return { kind: 'err', error };
}

const GUI_PREVIEW_BITMAP_GLYPH_WIDTH = 5;

const GUI_PREVIEW_BITMAP_FONT: Record<string, readonly string[]> = {
    ' ': [
        '00000',
        '00000',
        '00000',
        '00000',
        '00000',
        '00000',
        '00000',
    ],
    '!': [
        '00100',
        '00100',
        '00100',
        '00100',
        '00100',
        '00000',
        '00100',
    ],
    '"': [
        '01010',
        '01010',
        '01010',
        '00000',
        '00000',
        '00000',
        '00000',
    ],
    '#': [
        '01010',
        '01010',
        '11111',
        '01010',
        '11111',
        '01010',
        '01010',
    ],
    '%': [
        '11001',
        '11010',
        '00100',
        '01000',
        '10110',
        '00110',
        '00000',
    ],
    '&': [
        '01100',
        '10010',
        '10100',
        '01000',
        '10101',
        '10010',
        '01101',
    ],
    '\'': [
        '00100',
        '00100',
        '01000',
        '00000',
        '00000',
        '00000',
        '00000',
    ],
    '(': [
        '00010',
        '00100',
        '01000',
        '01000',
        '01000',
        '00100',
        '00010',
    ],
    ')': [
        '01000',
        '00100',
        '00010',
        '00010',
        '00010',
        '00100',
        '01000',
    ],
    '*': [
        '00000',
        '00100',
        '10101',
        '01110',
        '10101',
        '00100',
        '00000',
    ],
    '+': [
        '00000',
        '00100',
        '00100',
        '11111',
        '00100',
        '00100',
        '00000',
    ],
    ',': [
        '00000',
        '00000',
        '00000',
        '00000',
        '00100',
        '00100',
        '01000',
    ],
    '-': [
        '00000',
        '00000',
        '00000',
        '11111',
        '00000',
        '00000',
        '00000',
    ],
    '.': [
        '00000',
        '00000',
        '00000',
        '00000',
        '00000',
        '00100',
        '00100',
    ],
    '/': [
        '00001',
        '00010',
        '00100',
        '01000',
        '10000',
        '00000',
        '00000',
    ],
    '0': [
        '01110',
        '10001',
        '10011',
        '10101',
        '11001',
        '10001',
        '01110',
    ],
    '1': [
        '00100',
        '01100',
        '00100',
        '00100',
        '00100',
        '00100',
        '01110',
    ],
    '2': [
        '01110',
        '10001',
        '00001',
        '00010',
        '00100',
        '01000',
        '11111',
    ],
    '3': [
        '11110',
        '00001',
        '00001',
        '01110',
        '00001',
        '00001',
        '11110',
    ],
    '4': [
        '00010',
        '00110',
        '01010',
        '10010',
        '11111',
        '00010',
        '00010',
    ],
    '5': [
        '11111',
        '10000',
        '10000',
        '11110',
        '00001',
        '00001',
        '11110',
    ],
    '6': [
        '01110',
        '10000',
        '10000',
        '11110',
        '10001',
        '10001',
        '01110',
    ],
    '7': [
        '11111',
        '00001',
        '00010',
        '00100',
        '01000',
        '01000',
        '01000',
    ],
    '8': [
        '01110',
        '10001',
        '10001',
        '01110',
        '10001',
        '10001',
        '01110',
    ],
    '9': [
        '01110',
        '10001',
        '10001',
        '01111',
        '00001',
        '00001',
        '01110',
    ],
    ':': [
        '00000',
        '00100',
        '00100',
        '00000',
        '00100',
        '00100',
        '00000',
    ],
    ';': [
        '00000',
        '00100',
        '00100',
        '00000',
        '00100',
        '00100',
        '01000',
    ],
    '<': [
        '00010',
        '00100',
        '01000',
        '10000',
        '01000',
        '00100',
        '00010',
    ],
    '=': [
        '00000',
        '00000',
        '11111',
        '00000',
        '11111',
        '00000',
        '00000',
    ],
    '>': [
        '01000',
        '00100',
        '00010',
        '00001',
        '00010',
        '00100',
        '01000',
    ],
    '?': [
        '01110',
        '10001',
        '00001',
        '00010',
        '00100',
        '00000',
        '00100',
    ],
    '@': [
        '01110',
        '10001',
        '10111',
        '10101',
        '10111',
        '10000',
        '01110',
    ],
    A: [
        '01110',
        '10001',
        '10001',
        '11111',
        '10001',
        '10001',
        '10001',
    ],
    B: [
        '11110',
        '10001',
        '10001',
        '11110',
        '10001',
        '10001',
        '11110',
    ],
    C: [
        '01110',
        '10001',
        '10000',
        '10000',
        '10000',
        '10001',
        '01110',
    ],
    D: [
        '11110',
        '10001',
        '10001',
        '10001',
        '10001',
        '10001',
        '11110',
    ],
    E: [
        '11111',
        '10000',
        '10000',
        '11110',
        '10000',
        '10000',
        '11111',
    ],
    F: [
        '11111',
        '10000',
        '10000',
        '11110',
        '10000',
        '10000',
        '10000',
    ],
    G: [
        '01110',
        '10001',
        '10000',
        '10111',
        '10001',
        '10001',
        '01110',
    ],
    H: [
        '10001',
        '10001',
        '10001',
        '11111',
        '10001',
        '10001',
        '10001',
    ],
    I: [
        '01110',
        '00100',
        '00100',
        '00100',
        '00100',
        '00100',
        '01110',
    ],
    J: [
        '00111',
        '00010',
        '00010',
        '00010',
        '10010',
        '10010',
        '01100',
    ],
    K: [
        '10001',
        '10010',
        '10100',
        '11000',
        '10100',
        '10010',
        '10001',
    ],
    L: [
        '10000',
        '10000',
        '10000',
        '10000',
        '10000',
        '10000',
        '11111',
    ],
    M: [
        '10001',
        '11011',
        '10101',
        '10101',
        '10001',
        '10001',
        '10001',
    ],
    N: [
        '10001',
        '11001',
        '10101',
        '10011',
        '10001',
        '10001',
        '10001',
    ],
    O: [
        '01110',
        '10001',
        '10001',
        '10001',
        '10001',
        '10001',
        '01110',
    ],
    P: [
        '11110',
        '10001',
        '10001',
        '11110',
        '10000',
        '10000',
        '10000',
    ],
    Q: [
        '01110',
        '10001',
        '10001',
        '10001',
        '10101',
        '10010',
        '01101',
    ],
    R: [
        '11110',
        '10001',
        '10001',
        '11110',
        '10100',
        '10010',
        '10001',
    ],
    S: [
        '01111',
        '10000',
        '10000',
        '01110',
        '00001',
        '00001',
        '11110',
    ],
    T: [
        '11111',
        '00100',
        '00100',
        '00100',
        '00100',
        '00100',
        '00100',
    ],
    U: [
        '10001',
        '10001',
        '10001',
        '10001',
        '10001',
        '10001',
        '01110',
    ],
    V: [
        '10001',
        '10001',
        '10001',
        '10001',
        '10001',
        '01010',
        '00100',
    ],
    W: [
        '10001',
        '10001',
        '10001',
        '10101',
        '10101',
        '10101',
        '01010',
    ],
    X: [
        '10001',
        '10001',
        '01010',
        '00100',
        '01010',
        '10001',
        '10001',
    ],
    Y: [
        '10001',
        '10001',
        '01010',
        '00100',
        '00100',
        '00100',
        '00100',
    ],
    Z: [
        '11111',
        '00001',
        '00010',
        '00100',
        '01000',
        '10000',
        '11111',
    ],
    '[': [
        '01110',
        '01000',
        '01000',
        '01000',
        '01000',
        '01000',
        '01110',
    ],
    '\\': [
        '10000',
        '01000',
        '00100',
        '00010',
        '00001',
        '00000',
        '00000',
    ],
    ']': [
        '01110',
        '00010',
        '00010',
        '00010',
        '00010',
        '00010',
        '01110',
    ],
    '^': [
        '00100',
        '01010',
        '10001',
        '00000',
        '00000',
        '00000',
        '00000',
    ],
    '_': [
        '00000',
        '00000',
        '00000',
        '00000',
        '00000',
        '00000',
        '11111',
    ],
    '|': [
        '00100',
        '00100',
        '00100',
        '00100',
        '00100',
        '00100',
        '00100',
    ],
};

const preparedGlyphs = new Map(Object.entries(GUI_PREVIEW_BITMAP_FONT)
    .map(([key, rows]) => [key, prepareBitmapGlyph(rows)]));
