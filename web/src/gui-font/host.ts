import type { GuiFontResourceBinaryReadResult, GuiFontResourceProviderErrorReason } from './font-resource-vfs.js';

const providerStatus: Record<GuiFontResourceProviderErrorReason, number> = {
    InvalidPath: -2,
    MissingResource: -3,
    PayloadNotBinary: -4,
    UnsupportedDecodePolicy: -5,
};
const RESOURCE_EXHAUSTED = -6;
const BACKEND_FAILURE = -7;
const I32_MAX = 0x7fff_ffff;

/** フォントの取得元と Wasm のメモリを呼び出しごとに参照する。 */
export function guiFontResourceImports(
    memoryBytes: (ptr: number, len: number) => Uint8Array | number,
    read: (path: string, policy: number) => GuiFontResourceBinaryReadResult,
) {
    const decoder = new TextDecoder('utf-8', { fatal: true });

    function view(ptr: number, len: number): Uint8Array | undefined {
        if (!Number.isInteger(ptr) || ptr < 0 || ptr > I32_MAX
            || !Number.isInteger(len) || len <= 0 || len > I32_MAX) {
            return undefined;
        }
        const bytes = memoryBytes(ptr, len);
        return typeof bytes !== 'number' && bytes.byteLength === len ? bytes : undefined;
    }

    function resolveGuiFontResourceBinary(pathPtr: number, pathLen: number, decodePolicyRaw: number): Uint8Array | number {
        let rawPath: string;
        try {
            const bytes = view(pathPtr, pathLen);
            if (!bytes) return providerStatus.InvalidPath;
            rawPath = decoder.decode(bytes);
        } catch {
            return providerStatus.InvalidPath;
        }
        try {
            const result = read(rawPath, decodePolicyRaw);
            if (!result.ok) return providerStatus[result.reason] ?? BACKEND_FAILURE;
            if (result.bytes.byteLength === 0) return providerStatus.PayloadNotBinary;
            if (result.bytes.byteLength > I32_MAX) return RESOURCE_EXHAUSTED;
            return result.bytes;
        } catch {
            return BACKEND_FAILURE;
        }
    }

    return {
        font_resource_byte_len(pathPtr: number, pathLen: number, decodePolicyRaw: number): number {
            const resource = resolveGuiFontResourceBinary(pathPtr, pathLen, decodePolicyRaw);
            return typeof resource === 'number' ? resource : resource.byteLength;
        },
        font_resource_read_bytes(
            pathPtr: number, pathLen: number, decodePolicyRaw: number, dstPtr: number, dstLen: number,
        ): number {
            const resource = resolveGuiFontResourceBinary(pathPtr, pathLen, decodePolicyRaw);
            if (typeof resource === 'number') return resource;
            if (dstLen !== resource.byteLength) return BACKEND_FAILURE;
            try {
                const dst = view(dstPtr, dstLen);
                if (!dst) return BACKEND_FAILURE;
                dst.set(resource);
                return 0;
            } catch {
                return BACKEND_FAILURE;
            }
        },
    };
}
