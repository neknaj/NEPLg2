import type { GuiPreviewColor } from './commands.js';

export type GuiPreviewBitmapBuffer = {
    width: number;
    height: number;
    pixels: Uint8ClampedArray;
};

// RGBA の並びを保持したまま、整列した画素を一度に 32 ビットずつ書き込む。
const pixelViews = new WeakMap<Uint8ClampedArray, Uint32Array>();
const packedBytes = new Uint8ClampedArray(4);
const packedWord = new Uint32Array(packedBytes.buffer);

export function opaquePixelValue(color: GuiPreviewColor): number {
    packedBytes[0] = color.red;
    packedBytes[1] = color.green;
    packedBytes[2] = color.blue;
    packedBytes[3] = 255;
    return packedWord[0];
}

export function guiPreviewPixelWords(pixels: Uint8ClampedArray): Uint32Array | undefined {
    if ((pixels.byteOffset & 3) !== 0 || (pixels.length & 3) !== 0) {
        return undefined;
    }
    let view = pixelViews.get(pixels);
    if (!view || view.length !== pixels.length / 4) {
        view = new Uint32Array(pixels.buffer, pixels.byteOffset, pixels.length / 4);
        pixelViews.set(pixels, view);
    }
    return view;
}

export function createGuiPreviewBitmapBuffer(
    width: number,
    height: number,
    color: GuiPreviewColor,
): GuiPreviewBitmapBuffer {
    const checkedWidth = guiPreviewPositiveSize(width);
    const checkedHeight = guiPreviewPositiveSize(height);
    const buffer = {
        width: checkedWidth,
        height: checkedHeight,
        pixels: new Uint8ClampedArray(checkedWidth * checkedHeight * 4),
    };
    fillGuiPreviewBitmapRect(buffer, 0, 0, checkedWidth, checkedHeight, color);
    return buffer;
}

export function fillGuiPreviewBitmapRect(
    buffer: GuiPreviewBitmapBuffer,
    x: number,
    y: number,
    width: number,
    height: number,
    color: GuiPreviewColor,
) {
    const left = Math.max(0, Math.floor(x));
    const top = Math.max(0, Math.floor(y));
    const right = Math.min(buffer.width, Math.ceil(x + width));
    const bottom = Math.min(buffer.height, Math.ceil(y + height));
    if (!(left < right && top < bottom) || color.alpha <= 0) {
        return;
    }
    if (color.alpha >= 255) {
        const words = guiPreviewPixelWords(buffer.pixels);
        if (words) {
            const pixel = opaquePixelValue(color);
            if (left === 0 && right === buffer.width) {
                words.fill(pixel, top * buffer.width, bottom * buffer.width);
            } else {
                for (let row = top; row < bottom; row += 1) {
                    const offset = row * buffer.width;
                    words.fill(pixel, offset + left, offset + right);
                }
            }
            return;
        }
    }
    for (let row = top; row < bottom; row += 1) {
        let offset = (row * buffer.width + left) * 4;
        for (let column = left; column < right; column += 1) {
            writeGuiPreviewBitmapColor(buffer.pixels, offset, color);
            offset += 4;
        }
    }
}

export function writeGuiPreviewBitmapPixel(
    buffer: GuiPreviewBitmapBuffer,
    x: number,
    y: number,
    color: GuiPreviewColor,
) {
    const column = Math.floor(x);
    const row = Math.floor(y);
    if (column < 0 || row < 0 || column >= buffer.width || row >= buffer.height) {
        return;
    }
    const offset = (row * buffer.width + column) * 4;
    writeGuiPreviewBitmapColor(buffer.pixels, offset, color);
}

export function writeGuiPreviewBitmapColor(
    pixels: Uint8ClampedArray,
    offset: number,
    color: GuiPreviewColor,
    alpha: number = color.alpha,
) {
    if (alpha >= 255) {
        pixels[offset] = color.red;
        pixels[offset + 1] = color.green;
        pixels[offset + 2] = color.blue;
        pixels[offset + 3] = 255;
        return;
    }
    if (alpha <= 0) {
        return;
    }
    // 標準ライブラリと同じ整数演算で、透明度を乗じていない RGBA を合成する。
    const foreground = alpha * 255;
    const background = pixels[offset + 3] * (255 - alpha);
    const total = foreground + background;
    pixels[offset] = Math.floor((color.red * foreground + pixels[offset] * background) / total);
    pixels[offset + 1] = Math.floor((color.green * foreground + pixels[offset + 1] * background) / total);
    pixels[offset + 2] = Math.floor((color.blue * foreground + pixels[offset + 2] * background) / total);
    pixels[offset + 3] = Math.floor(total / 255);
}

function guiPreviewPositiveSize(value: number): number {
    const size = Math.floor(value);
    return Math.max(1, size);
}
