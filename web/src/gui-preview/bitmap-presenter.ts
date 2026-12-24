import {
    createGuiPreviewBitmapBuffer,
    type GuiPreviewBitmapBuffer,
} from './bitmap-buffer.js';
import { guiPreviewRgb } from './commands.js';

const guiPreviewImageDataCache = new WeakMap<GuiPreviewBitmapBuffer, {
    source: Uint8ClampedArray;
    data: ImageData;
}>();

export function presentGuiPreviewBitmapToCanvas(
    ctx: CanvasRenderingContext2D,
    buffer: GuiPreviewBitmapBuffer,
) {
    const imageData = guiPreviewImageDataForBuffer(buffer);
    ctx.putImageData(imageData, 0, 0);
}

function guiPreviewImageDataForBuffer(buffer: GuiPreviewBitmapBuffer): ImageData {
    const cached = guiPreviewImageDataCache.get(buffer);
    const { pixels, width, height } = buffer;
    if (cached && cached.source === pixels && cached.data.width === width && cached.data.height === height) {
        if (cached.data.data.buffer !== pixels.buffer) {
            cached.data.data.set(pixels);
        }
        return cached.data;
    }
    // ImageData は通常の ArrayBuffer の表示領域を共有できる。共有メモリでは
    // 転送用の配列を確保し、次のフレームも同じ領域を使用する。
    const bytes = pixels.buffer instanceof ArrayBuffer
        ? new Uint8ClampedArray(pixels.buffer, pixels.byteOffset, pixels.length)
        : new Uint8ClampedArray(pixels);
    const imageData = new ImageData(bytes, width, height);
    guiPreviewImageDataCache.set(buffer, { source: pixels, data: imageData });
    return imageData;
}

export function presentGuiPreviewCanvasBackground(
    ctx: CanvasRenderingContext2D,
) {
    const buffer = createGuiPreviewBitmapBuffer(
        Math.max(1, ctx.canvas.width),
        Math.max(1, ctx.canvas.height),
        guiPreviewRgb(13, 17, 23),
    );
    presentGuiPreviewBitmapToCanvas(ctx, buffer);
}
