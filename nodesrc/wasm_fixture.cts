// テストファイルごとにコンパイラを初期化し、生成した Wasm に各テストの入出力を接続する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { before }: typeof import("node:test") = require("node:test");
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");

type Compiler = {
    compile_source_with_vfs_and_profile_test_mode(
        path: string, source: string, files: Record<string, string>, profile: string, testMode: boolean,
    ): Uint8Array<ArrayBuffer>;
};

let compiler: Compiler;
before(async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    compiler = new api.CompilerSession();
});

function compile(source: string, files: Record<string, string> = {}, testMode = false, entry = "/virtual/entry.nepl"): WebAssembly.Module {
    const wasm = compiler.compile_source_with_vfs_and_profile_test_mode(entry, source, files, "release", testMode);
    return new WebAssembly.Module(wasm);
}

type Response = { count: number } | { errno: number };
type Write = { fd: number, bytes: Buffer };
type Reply = (attempt: Write, index: number) => Response;

function run(module: WebAssembly.Module, reply: Reply) {
    const requests: Write[] = [];
    const accepted: Buffer[] = [];
    const { exports } = new WebAssembly.Instance(module, {
        wasi_snapshot_preview1: {
            fd_read() { throw new Error("unexpected fd_read"); },
            proc_exit(code: number) { throw new Error(`unexpected proc_exit(${code})`); },
            fd_write(fd: number, iov: number, n: number, written: number) {
                assert.ok(requests.length < 8192, "fd_write failed to make progress");
                const view = new DataView((exports.memory as WebAssembly.Memory).buffer);
                const parts: Buffer[] = [];
                for (let j = 0; j < n; ++j) {
                    const address = view.getUint32(iov + 8 * j, true);
                    const length = view.getUint32(iov + 8 * j + 4, true);
                    parts.push(Buffer.from(view.buffer, address, length));
                }
                const bytes = Buffer.concat(parts);
                const next = reply({ fd, bytes }, requests.length);
                requests.push({ fd, bytes });
                if ("errno" in next) return next.errno;
                if (next.count <= bytes.length) accepted.push(bytes.subarray(0, next.count));
                view.setUint32(written, next.count, true);
                return 0;
            },
        },
    });
    const result = (exports.main as () => number | undefined)();
    return { result, requests, output: Buffer.concat(accepted).toString("utf8") };
}

const wasm = { compile, run };
export type WasmFixture = typeof wasm;
module.exports = wasm;
