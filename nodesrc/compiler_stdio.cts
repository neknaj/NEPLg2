// コンパイラの標準入出力をメモリに接続する。短い転送と失敗を指定して同じ CLI の検査にも用いる。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");

export type Channel = "input" | "output" | "diagnostic" | "none";
type Options = { fail?: Channel; readLimit?: number; writeLimit?: number };

function invoke(compiler: WebAssembly.Module, source: string | Buffer, options: Options = {}) {
    const input = typeof source === "string" ? Buffer.from(source) : source;
    const stdout: Buffer[] = [];
    const stderr: Buffer[] = [];
    let offset = 0;
    let eof: number | undefined;
    let output: number | undefined;
    const start = performance.now();
    const { exports } = new WebAssembly.Instance(compiler, {
        wasi_snapshot_preview1: {
            fd_read(fd: number, base: number, count: number, read: number) {
                assert.equal(fd, 0);
                assert.ok(count > 0);
                if (options.fail === "input") return 5;
                const data = Buffer.from((exports.memory as WebAssembly.Memory).buffer);
                const limit = Math.min(options.readLimit ?? Infinity, input.length - offset);
                let size = 0;
                for (let i = 0; i < count && size < limit; ++i) {
                    const address = base + 8 * i;
                    const length = Math.min(data.readUInt32LE(address + 4), limit - size);
                    const target = data.readUInt32LE(address);
                    assert.ok(target + length <= data.length);
                    input.copy(data, target, offset + size, offset + size + length);
                    size += length;
                }
                data.writeUInt32LE(size, read);
                offset += size;
                if (!size && offset === input.length) eof ??= performance.now();
                return 0;
            },
            fd_write(fd: number, base: number, count: number, written: number) {
                output ??= performance.now();
                assert.ok(fd === 1 || fd === 2);
                assert.ok(count > 0);
                if ((options.fail === "output" && fd === 1) || (options.fail === "diagnostic" && fd === 2)) return 5;
                // memory.grow に備え、各呼び出しの先頭でビューを再取得する。
                const data = Buffer.from((exports.memory as WebAssembly.Memory).buffer);
                const limit = options.writeLimit ?? Infinity;
                let size = 0;
                for (let i = 0; i < count && size < limit; ++i) {
                    const address = base + 8 * i;
                    const length = Math.min(data.readUInt32LE(address + 4), limit - size);
                    const ptr = data.readUInt32LE(address);
                    assert.ok(ptr + length <= data.length);
                    (fd === 1 ? stdout : stderr).push(Buffer.from(data.subarray(ptr, ptr + length)));
                    size += length;
                }
                data.writeUInt32LE(size, written);
                return 0;
            },
            proc_exit(status: number) { throw Error(`main returned through proc_exit(${status})`); },
        },
    });
    const ready = performance.now();
    const status = (exports.main as () => number)();
    const bytes = Buffer.concat(stdout);
    const diagnostic = Buffer.concat(stderr).toString("utf8");
    const end = performance.now();
    const times = eof === undefined || output === undefined || output < eof ? null : {
        setup_ms: ready - start, input_ms: eof - ready, compiler_ms: output - eof,
        output_ms: end - output, total_ms: end - ready,
    };
    return { status, bytes, diagnostic, times, memory_bytes: (exports.memory as WebAssembly.Memory).buffer.byteLength };
}

const host = { invoke };
export type CompilerStdio = typeof host;
module.exports = host;
