import {
    HACKGEN_CONSOLE_REGULAR_RESOURCE_PATH,
    readGuiFontResourceBinaryFromVfs,
    type GuiFontResourceBinaryReadResult,
    type GuiFontResourceMountResult,
} from './font-resource-vfs.js';
import { guiFontResourceImports } from './host.js';
import type { VFS } from '../runtime/vfs.js';
import type { GuiPreviewBitmapBuffer } from '../gui-preview/bitmap-buffer.js';
import type { GuiPreviewColor, GuiPreviewTextAlign, GuiPreviewWritingMode } from '../gui-preview/commands.js';

export type TextRequest = {
    text: string;
    em: number;
    mode: GuiPreviewWritingMode;
    width: number;
    height: number;
    x: number;
    y: number;
    align: GuiPreviewTextAlign;
};

export type TextMask =
    | { kind: 'empty' }
    | { kind: 'mask'; left: number; top: number; width: number; height: number; alpha: Uint8Array };

const failures = {
    [-1]: 'font-resource',
    [-2]: 'font-registration',
    [-3]: 'invalid-text-style',
    [-4]: 'missing-glyph',
    [-5]: 'unsupported-outline',
    [-6]: 'invalid-font',
    [-7]: 'font-storage',
    [-8]: 'unsupported-cmap',
    [-9]: 'invalid-text',
    [-10]: 'text-transfer',
    [-11]: 'text-coordinate',
    [-12]: 'text-composite',
} as const;

export type TextError =
    | typeof failures[keyof typeof failures]
    | 'font-loading' | 'font-module' | 'font-trap';

type RasterResult =
    | { kind: 'ok'; masks: readonly TextMask[] }
    | { kind: 'err'; error: TextError };

export type TextComposite = (buffer: GuiPreviewBitmapBuffer, mask: Extract<TextMask, { kind: 'mask' }>,
    color: GuiPreviewColor) => TextError | undefined;

export type PreviewFont =
    | { kind: 'loading' }
    | { kind: 'err'; error: TextError }
    | { kind: 'ready'; rasterize: (requests: readonly TextRequest[]) => RasterResult; composite: TextComposite };

const alignments = { left: 0, center: 1, right: 2 } as const;
const maxCachedBytes = 4 * 1024 * 1024;
const maxEntries = 128;

function maskBytes(mask: TextMask): number {
    return mask.kind === 'empty' ? 0 : mask.alpha.byteLength;
}

// 色を除く描画条件が同じ場合は、被覆率を再利用する。書体ごとに別の表を持つ。
class MaskCache {
    private entries = new Map<string, TextMask>();
    private bytes = 0;

    get(key: string) {
        const value = this.entries.get(key);
        if (value) {
            this.entries.delete(key);
            this.entries.set(key, value);
        }
        return value;
    }

    store(key: string, value: TextMask) {
        const size = maskBytes(value);
        if (key.length > 1024 || size > maxCachedBytes) return;
        while (this.bytes + size > maxCachedBytes || this.entries.size >= maxEntries) {
            const oldest = this.entries.entries().next();
            if (oldest.done) break;
            this.entries.delete(oldest.value[0]);
            this.bytes -= maskBytes(oldest.value[1]);
        }
        this.entries.set(key, value);
        this.bytes += size;
    }
}

// 同一の書体では WebAssembly インスタンスを再利用する。
// 入出力の参照は同期呼び出し中だけ保持し、トラップ後は新しいインスタンスで再開する。
function createRenderer(
    module: WebAssembly.Module,
    resource: Extract<GuiFontResourceBinaryReadResult, { ok: true }>,
) {
    const encoder = new TextEncoder();
    function encode(r: TextRequest) {
        const bytes = encoder.encode(r.text);
        const fields = [bytes.length, r.em, r.mode === 'vertical-rl' ? 1 : 0,
            r.width, r.height, r.x, r.y, alignments[r.align]];
        return { bytes, fields };
    }
    type Batch = { requests: readonly TextRequest[]; runs: ReturnType<typeof encode>[]; masks: TextMask[] };
    type Tile = { buffer: GuiPreviewBitmapBuffer; mask: Extract<TextMask, { kind: 'mask' }>; written: boolean };
    let batch: Batch | undefined;
    let tile: Tile | undefined;
    let api: WebAssembly.Exports | undefined;
    // memory.grow によって既存のビューが無効になるため、転送時に現在の範囲を照合する。
    function bytesAt(ptr: number, size: number): Uint8Array | number {
        const memory = api?.memory;
        if (!(memory instanceof WebAssembly.Memory) || !Number.isInteger(ptr) || !Number.isInteger(size)
            || ptr < 0 || size < 0 || ptr > memory.buffer.byteLength - size) return -1;
        return new Uint8Array(memory.buffer, ptr, size);
    }
    const host = guiFontResourceImports(bytesAt, (path, policy) => {
        if (policy !== 1) return { ok: false, reason: 'UnsupportedDecodePolicy' };
        if (path !== resource.resourcePath) return { ok: false, reason: 'MissingResource' };
        return resource;
    });
    function present(index: number, ptr: number, width: number, height: number, left: number, top: number) {
        if (!batch) return -1;
        const { requests, masks } = batch;
        if (index !== masks.length || index >= requests.length) return -1;
        if (width === 0 && height === 0 && ptr === 0 && left === 0 && top === 0) {
            masks.push({ kind: 'empty' });
            return 0;
        }
        const request = requests[index];
        if (width <= 0 || height <= 0 || width > 8192 || height > 8192
            || left < 0 || top < 0 || left > request.width - width || top > request.height - height) return -1;
        const pixels = bytesAt(ptr, width * height * 4);
        if (typeof pixels === 'number') return -1;
        const alpha = new Uint8Array(width * height);
        for (let i = 0; i < alpha.length; ++i) alpha[i] = pixels[4 * i + 3];
        masks.push({ kind: 'mask', left, top, width, height, alpha });
        return 0;
    }
    // 画面の行幅を保ち、マスクに対応する矩形だけを転送する。色の計算は NEPL が行う。
    function transfer(ptr: number, count: number, maskPtr?: number) {
        if (!tile || tile.written || tile.mask.alpha.length !== count) return -1;
        const { buffer, mask } = tile;
        const pixels = bytesAt(ptr, 4 * count);
        if (typeof pixels === 'number') return -1;
        if (maskPtr !== undefined) {
            const alpha = bytesAt(maskPtr, count);
            if (typeof alpha === 'number') return -1;
            alpha.set(mask.alpha);
        }
        const stride = buffer.width * 4;
        const length = mask.width * 4;
        let start = mask.top * stride + mask.left * 4;
        for (let offset = 0; offset < pixels.length; offset += length, start += stride) {
            if (maskPtr !== undefined) pixels.set(buffer.pixels.subarray(start, start + length), offset);
            else buffer.pixels.set(pixels.subarray(offset, offset + length), start);
        }
        if (maskPtr === undefined) tile.written = true;
        return 0;
    }
    function run(count: number, color?: GuiPreviewColor): TextError | undefined {
        try {
            api ??= new WebAssembly.Instance(module, { nepl_gui_web: {
                ...host,
                preview_text_info(index: number, field: number) {
                    return batch?.runs[index]?.fields[field] ?? -1;
                },
                preview_text_byte(index: number, offset: number) {
                    return batch?.runs[index]?.bytes[offset] ?? -1;
                },
                preview_text_present: present,
                preview_text_input(ptr: number, maskPtr: number, size: number) {
                    return transfer(ptr, size, maskPtr);
                },
                preview_text_output: transfer,
            } }).exports;
            if (!(api.memory instanceof WebAssembly.Memory) || typeof api.main !== 'function') return 'font-module';
            const code = color
                ? api.main(count, 1, color.red, color.green, color.blue, color.alpha)
                : api.main(count, 0);
            if (code !== 0) return failures[code as keyof typeof failures] ?? 'font-module';
        } catch (error) {
            api = undefined;
            return error instanceof WebAssembly.RuntimeError ? 'font-trap' : 'font-module';
        } finally {
            batch = undefined;
            tile = undefined;
        }
    }
    function rasterize(requests: readonly TextRequest[]): RasterResult {
        const masks: TextMask[] = [];
        const runs = requests.map(encode);
        batch = { requests, runs, masks };
        const error = run(requests.length);
        if (error) return { kind: 'err', error };
        if (masks.length !== runs.length) return { kind: 'err', error: 'text-transfer' };
        return { kind: 'ok', masks };
    }
    const composite: TextComposite = (buffer, mask, color) => {
        const { width, height, left, top } = mask;
        if (![left, top, width, height, buffer.width, buffer.height].every(Number.isSafeInteger)
            || width <= 0 || height <= 0 || width > 8192 || height > 8192 || left < 0 || top < 0
            || left > buffer.width - width || top > buffer.height - height
            || buffer.pixels.length !== buffer.width * buffer.height * 4 || mask.alpha.length !== width * height) {
            return 'text-transfer';
        }
        const current = { buffer, mask, written: false };
        tile = current;
        const error = run(mask.alpha.length, color);
        return error ?? (current.written ? undefined : 'text-transfer');
    };
    return { rasterize, composite };
}

export function createPreviewFont(module: WebAssembly.Module, vfs: VFS): PreviewFont {
    const resource = readGuiFontResourceBinaryFromVfs(vfs, HACKGEN_CONSOLE_REGULAR_RESOURCE_PATH, 1);
    if (!resource.ok) return { kind: 'err', error: 'font-resource' };
    const cache = new MaskCache();
    const renderer = createRenderer(module, resource);
    return { kind: 'ready', composite: renderer.composite, rasterize(requests) {
        const keys: string[] = [];
        const resolved = new Map<string, TextMask>();
        const missing = new Map<string, TextRequest>();
        for (const r of requests) {
            if (!Number.isInteger(r.em) || r.em < 1 || r.em > 1024 ||
                ![r.x, r.y, r.width, r.height].every(n => Number.isInteger(n) && n >= -2147483648 && n <= 2147483647) ||
                r.width < 0 || r.height < 0) return { kind: 'err', error: 'invalid-text-style' };
            // TextEncoder が不正なサロゲートを置換する前に拒否する。
            if (/[\uD800-\uDFFF]/u.test(r.text)) return { kind: 'err', error: 'invalid-text' };
            const key = JSON.stringify([r.text, r.em, r.mode, r.width, r.height, r.x, r.y, r.align]);
            keys.push(key);
            if (resolved.has(key) || missing.has(key)) continue;
            const hit = cache.get(key);
            if (hit) resolved.set(key, hit);
            else missing.set(key, r);
        }
        if (missing.size) {
            const result = renderer.rasterize(Array.from(missing.values()));
            if (result.kind === 'err') return result;
            let i = 0;
            for (const key of missing.keys()) {
                const mask = result.masks[i++];
                cache.store(key, mask);
                resolved.set(key, mask);
            }
        }
        const masks: TextMask[] = [];
        for (const key of keys) {
            const mask = resolved.get(key);
            if (!mask) return { kind: 'err', error: 'text-transfer' };
            masks.push(mask);
        }
        return { kind: 'ok', masks };
    } };
}

export async function loadPreviewFont(
    vfs: VFS,
    mounted: Promise<GuiFontResourceMountResult>,
): Promise<PreviewFont> {
    try {
        const response = await fetch(new URL('./font-preview.wasm', import.meta.url));
        if (!response.ok) return { kind: 'err', error: 'font-module' };
        const [module, files] = await Promise.all([
            response.arrayBuffer().then(bytes => WebAssembly.compile(bytes)),
            mounted,
        ]);
        if (!files.ok) return { kind: 'err', error: 'font-resource' };
        return createPreviewFont(module, vfs);
    } catch {
        return { kind: 'err', error: 'font-module' };
    }
}
