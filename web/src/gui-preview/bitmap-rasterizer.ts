import {
    fillGuiPreviewBitmapRect,
    type GuiPreviewBitmapBuffer,
} from './bitmap-buffer.js';
import type {
    GuiPreviewColor,
    GuiPreviewDrawCommand,
} from './commands.js';

import type { PreviewFont, TextComposite, TextError, TextMask, TextRequest } from '../gui-font/raster.js';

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
    | { kind: 'text-mask'; color: GuiPreviewColor; mask: TextMask; composite: TextComposite };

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
        if (command.kind !== 'text-run') prepared.push(command);
        else if (font.kind === 'ready') {
            prepared.push({ kind: 'text-mask', color: command.color, mask: masks[index++], composite: font.composite });
        }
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
                const error = command.composite(buffer, command.mask, command.color);
                if (error) return guiPreviewRasterizeErr({ kind: error });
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
