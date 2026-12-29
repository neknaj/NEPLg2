import {
    HACKGEN_CONSOLE_REGULAR_RESOURCE_PATH,
    readGuiFontResourceBinaryFromVfs,
    type GuiFontResourceBinaryReadResult,
    type GuiFontResourceMountResult,
} from './font-resource-vfs.js';
import { guiFontResourceImports } from './host.js';
import type { VFS } from '../runtime/vfs.js';
import type { GuiPreviewTextAlign, GuiPreviewWritingMode } from '../gui-preview/commands.js';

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

export type PreviewFont =
    | { kind: 'loading' }
    | { kind: 'err'; error: TextError }
    | { kind: 'ready'; rasterize: (requests: readonly TextRequest[]) => RasterResult };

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

// 文字列の配置、字形選択、輪郭の走査、標本の合成を NEPL 側でまとめて行う。
// 1 フレーム中の未描画の文字列をまとめ、書体の登録を 1 回に制限する。
function rasterBatch(
    module: WebAssembly.Module,
    resource: Extract<GuiFontResourceBinaryReadResult, { ok: true }>,
    requests: readonly TextRequest[],
): RasterResult {
    const encoder = new TextEncoder();
    const runs = requests.map(r => {
        const bytes = encoder.encode(r.text);
        const fields = [bytes.length, r.em, r.mode === 'vertical-rl' ? 1 : 0,
            r.width, r.height, r.x, r.y, alignments[r.align]];
        return { bytes, fields };
    });
    const masks: TextMask[] = [];
    // ゲストの memory.grow 後は古いビューを使えない。転送のたびに現在の領域を照合する。
    let memory: WebAssembly.Memory;
    function bytesAt(ptr: number, size: number): Uint8Array | number {
        if (!Number.isInteger(ptr) || !Number.isInteger(size) || ptr < 0 || size < 0
            || ptr > memory.buffer.byteLength - size) return -1;
        return new Uint8Array(memory.buffer, ptr, size);
    }
    const host = guiFontResourceImports(bytesAt, (path, policy) => {
        if (policy !== 1) return { ok: false, reason: 'UnsupportedDecodePolicy' };
        if (path !== resource.resourcePath) return { ok: false, reason: 'MissingResource' };
        return resource;
    });
    function present(index: number, ptr: number, width: number, height: number, left: number, top: number) {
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
    try {
        const instance = new WebAssembly.Instance(module, { nepl_gui_web: {
            ...host,
            preview_text_info(index: number, field: number) {
                return runs[index]?.fields[field] ?? -1;
            },
            preview_text_byte(index: number, offset: number) {
                return runs[index]?.bytes[offset] ?? -1;
            },
            preview_text_present: present,
        } });
        const api = instance.exports;
        if (!(api.memory instanceof WebAssembly.Memory) || typeof api.main !== 'function') {
            return { kind: 'err', error: 'font-module' };
        }
        memory = api.memory;
        const code = api.main(requests.length);
        if (code !== 0) {
            const error = failures[code as keyof typeof failures];
            return { kind: 'err', error: error ?? 'font-module' };
        }
        if (masks.length !== runs.length) return { kind: 'err', error: 'text-transfer' };
        return { kind: 'ok', masks };
    } catch (error) {
        return { kind: 'err', error: error instanceof WebAssembly.RuntimeError ? 'font-trap' : 'font-module' };
    }
}

export function createPreviewFont(module: WebAssembly.Module, vfs: VFS): PreviewFont {
    const resource = readGuiFontResourceBinaryFromVfs(vfs, HACKGEN_CONSOLE_REGULAR_RESOURCE_PATH, 1);
    if (!resource.ok) return { kind: 'err', error: 'font-resource' };
    const cache = new MaskCache();
    return { kind: 'ready', rasterize(requests) {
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
            const result = rasterBatch(module, resource, Array.from(missing.values()));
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
