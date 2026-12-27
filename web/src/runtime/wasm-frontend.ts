import type { Checked, Frontend, InputUnit } from "./live-program.js";

// フロントエンドのプロセスを起動せず、標準入出力をメモリ上のバイト列に接続する。
// 言語の解析器と共通 IR の検証器・生成器は同じモジュールで実行する。
export class WasmFrontend implements Frontend {
    #module: WebAssembly.Module;

    constructor(module: WebAssembly.Module) {
        this.#module = module;
    }

    check({ source }: Readonly<InputUnit>): Checked<Uint8Array> {
        const input = new TextEncoder().encode(source);
        let cursor = 0;
        const output: Uint8Array[] = [];
        const errors: Uint8Array[] = [];
        // 前のコンパイルの一時領域とグローバル変数を次の検査に持ち込まない。
        const instance = new WebAssembly.Instance(this.#module, {
            wasi_snapshot_preview1: {
                fd_read(fd: number, base: number, count: number, size: number) {
                    if (fd !== 0) return 8;
                    const memory = new DataView((instance.exports.memory as WebAssembly.Memory).buffer);
                    const start = cursor;
                    for (let i = 0; i < count && cursor < input.length; ++i) {
                        const ptr = memory.getUint32(base + i * 8, true);
                        const len = Math.min(input.length - cursor, memory.getUint32(base + i * 8 + 4, true));
                        new Uint8Array(memory.buffer, ptr, len).set(input.subarray(cursor, cursor + len));
                        cursor += len;
                    }
                    memory.setUint32(size, cursor - start, true);
                    return 0;
                },
                fd_write(fd: number, base: number, count: number, size: number) {
                    if (fd !== 1 && fd !== 2) return 8;
                    const memory = new DataView((instance.exports.memory as WebAssembly.Memory).buffer);
                    let total = 0;
                    for (let i = 0; i < count; ++i) {
                        const ptr = memory.getUint32(base + i * 8, true);
                        const len = memory.getUint32(base + i * 8 + 4, true);
                        (fd === 1 ? output : errors).push(new Uint8Array(memory.buffer, ptr, len).slice());
                        total += len;
                    }
                    memory.setUint32(size, total, true);
                    return 0;
                },
                proc_exit(code: number) {
                    throw new Error(`The compiler exited before returning a result (status ${code}).`);
                },
            },
        });
        const status = (instance.exports.main as () => number)();
        if (status !== 0) {
            const diagnostic = new TextDecoder().decode(join(errors)).trim();
            return { ok: false, diagnostic: diagnostic || `Compilation failed (status ${status}).` };
        }
        const value = join(output);
        if (cursor !== input.length || !WebAssembly.validate(value)) {
            return { ok: false, diagnostic: "Expected a complete input and a valid Wasm module." };
        }
        return { ok: true, value };
    }
}

function join(parts: Uint8Array[]): Uint8Array<ArrayBuffer> {
    const bytes = new Uint8Array(parts.reduce((size, part) => size + part.length, 0));
    let offset = 0;
    for (const part of parts) {
        bytes.set(part, offset);
        offset += part.length;
    }
    return bytes;
}
