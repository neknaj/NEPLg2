import {
    fillGuiPreviewBitmapRect,
    writeGuiPreviewBitmapColor,
    type GuiPreviewBitmapBuffer,
} from './bitmap-buffer.js';
import type {
    GuiPreviewColor,
    GuiPreviewDrawCommand,
} from './commands.js';

import type { PreviewFont, TextError, TextMask, TextRequest } from '../gui-font/raster.js';

export type GuiPreviewBitmapViewport = {
    left: number;
    top: number;
    scale: number;
};

export type GuiPreviewRasterizeError =
    | { kind: TextError }
    | { kind: 'invalid-geometry'; commandKind: GuiPreviewDrawCommand['kind'] };

export type GuiPreviewRasterizeResult =
    | { kind: 'ok' }
    | { kind: 'err'; error: GuiPreviewRasterizeError };

type TextRun = Extract<GuiPreviewDrawCommand, { kind: 'text-run' }>;
type PreparedCommand = Exclude<GuiPreviewDrawCommand, TextRun>
    | { kind: 'text-mask'; color: GuiPreviewColor; mask: TextMask };

type PreparedFrame =
    | { kind: 'ok'; commands: readonly PreparedCommand[] }
    | { kind: 'err'; error: GuiPreviewRasterizeError };

// 描画の前に文字列をまとめて処理し、画像に重ねる順序は元の命令列に従う。
export function prepareGuiPreviewCommands(
    buffer: GuiPreviewBitmapBuffer,
    commands: readonly GuiPreviewDrawCommand[],
    viewport: GuiPreviewBitmapViewport,
    font: PreviewFont,
): PreparedFrame {
    const requests: TextRequest[] = [];
    for (const command of commands) {
        if (command.kind !== 'text-run') continue;
        if (!guiPreviewPositiveFinite(command.size) || !guiPreviewPositiveFinite(viewport.scale)) {
            return { kind: 'err', error: { kind: 'invalid-geometry', commandKind: command.kind } };
        }
        requests.push({
            text: command.text,
            em: Math.max(1, Math.round(command.size * viewport.scale)),
            mode: command.writingMode,
            width: buffer.width,
            height: buffer.height,
            x: Math.round(viewport.left + command.origin.x * viewport.scale),
            y: Math.round(viewport.top + command.origin.y * viewport.scale),
            align: command.align,
        });
    }
    const prepared: PreparedCommand[] = [];
    let masks: readonly TextMask[] = [];
    if (requests.length) {
        if (font.kind === 'loading') return { kind: 'err', error: { kind: 'font-loading' } };
        if (font.kind === 'err') return { kind: 'err', error: { kind: font.error } };
        const result = font.rasterize(requests);
        if (result.kind === 'err') return { kind: 'err', error: { kind: result.error } };
        if (result.masks.length !== requests.length) return { kind: 'err', error: { kind: 'text-transfer' } };
        masks = result.masks;
    }
    let index = 0;
    for (const command of commands) {
        prepared.push(command.kind === 'text-run'
            ? { kind: 'text-mask', color: command.color, mask: masks[index++] }
            : command);
    }
    return { kind: 'ok', commands: prepared };
}

export function rasterizeGuiPreviewCommand(
    buffer: GuiPreviewBitmapBuffer,
    command: PreparedCommand,
    viewport: GuiPreviewBitmapViewport,
): GuiPreviewRasterizeResult {
    switch (command.kind) {
        case 'fill-rect': return rasterizeGuiPreviewFillRect(buffer, command, viewport);
        case 'rgba-row': return rasterizeGuiPreviewRgbaRow(buffer, command, viewport);
        case 'text-mask':
            if (command.mask.kind === 'mask') {
                blendGuiPreviewTextMask(buffer, command.mask, command.color);
            }
            return guiPreviewRasterizeOk();
    }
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

// NEPL の描画器が出力した 8 ビットの被覆率と、文字色のアルファを一度ずつ適用する。
function blendGuiPreviewTextMask(
    buffer: GuiPreviewBitmapBuffer,
    mask: Extract<TextMask, { kind: 'mask' }>,
    color: GuiPreviewColor,
) {
    if (color.alpha === 0) return;
    let sample = 0;
    for (let y = 0; y < mask.height; y++) {
        let offset = ((mask.top + y) * buffer.width + mask.left) * 4;
        for (let x = 0; x < mask.width; x++, offset += 4) {
            const coverage = mask.alpha[sample++];
            if (coverage === 0) continue;
            // 白の被覆率から 2 × 2 の標本数を復元し、元の色の alpha を一度だけ切り捨てる。
            const covered = Math.round(coverage * 4 / 255);
            const alpha = Math.floor(covered * color.alpha / 4);
            writeGuiPreviewBitmapColor(buffer.pixels, offset, color, alpha);
        }
    }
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
