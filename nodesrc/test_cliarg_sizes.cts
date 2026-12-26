// WASI の引数の個数とバッファ長を独立に指定し、取得を開始する条件を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { before, test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromDist } = require("./compiler_loader.js");

const header = String.raw`#entry main
#indent 4
#target std

#import "std/env/cliarg" as *
#import "alloc/string" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    `;
const get = (index: number) => header + `match cliarg_get ${index}:
        Option::Some value:
            if eq value "A" 1 2
        Option::None:
            0
`;

let first: WebAssembly.Module, second: WebAssembly.Module, negative: WebAssembly.Module, countArgs: WebAssembly.Module;
before(async () => {
    const dist = process.argv[2] ?? process.env.NEPL_DIST ?? path.join(__dirname, "../dist");
    const { api } = await loadCompilerFromDist(path.resolve(dist));
    function compile(source: string) {
        const session = new api.CompilerSession();
        try {
            const bytes = session.compile_source_with_vfs_and_profile("/virtual/cliarg.nepl", source, {}, "release");
            return new WebAssembly.Module(Uint8Array.from(bytes));
        } finally {
            session.free();
        }
    }
    first = compile(get(0));
    second = compile(get(1));
    negative = compile(get(-1));
    countArgs = compile(header + "cliarg_count\n");
});

interface HostOptions {
    sizeError?: number;
    readError?: number;
    offset?: number;
    bytes?: [number, number];
}

function run(program: WebAssembly.Module, count: number, size: number, host: HostOptions = {}) {
    let sizes = 0, reads = 0;
    const memory = (): DataView => new DataView((instance.exports.memory as WebAssembly.Memory).buffer);
    const instance: WebAssembly.Instance = new WebAssembly.Instance(program, {
        wasi_snapshot_preview1: {
            proc_exit(code: number) { throw new Error(`unexpected proc_exit(${code})`); },
            args_sizes_get(countOut: number, sizeOut: number) {
                ++sizes;
                memory().setUint32(countOut, count, true);
                memory().setUint32(sizeOut, size, true);
                return host.sizeError ?? 0;
            },
            args_get(argv: number, buffer: number) {
                ++reads;
                assert.equal(count, 1);
                assert.equal(size, 2);
                memory().setUint32(argv, buffer + (host.offset ?? 0), true);
                const [a, b] = host.bytes ?? [65, 0];
                memory().setUint8(buffer, a);
                memory().setUint8(buffer + 1, b);
                return host.readError ?? 0;
            },
        },
    });
    const result = (instance.exports.main as () => number)();
    return { sizes, reads, result };
}

test("argv[0] fits exactly including the trailing NUL", () => {
    assert.deepEqual(run(first, 1, 2), { sizes: 1, reads: 1, result: 1 });
});

test("an error from args_sizes_get invalidates both output slots", () => {
    assert.deepEqual(run(first, 1, 2, { sizeError: 1 }), { sizes: 1, reads: 0, result: 0 });
});

for (const [count, size] of [
    [0, 0], [1, 0], [3, 2], [0xffff_ffff, 2], [1, 0xffff_ffff],
    [0x2000_0000, 2], [0x4000_0001, 2],
]) {
    test("reject inconsistent argv count " + count + " and buffer size " + size, () => {
        assert.deepEqual(run(first, count, size), { sizes: 1, reads: 0, result: 0 });
    });
}

test("a negative index needs no host call", () => {
    assert.deepEqual(run(negative, 1, 2), { sizes: 0, reads: 0, result: 0 });
});

test("an index equal to argc never requests argv", () => {
    assert.deepEqual(run(second, 1, 2), { sizes: 1, reads: 0, result: 0 });
});

test("counting arguments requires no pointer array", () => {
    for (const count of [1, 0x1fff_ffff, 0x2000_0000, 0x4000_0001]) {
        assert.deepEqual(run(countArgs, count, count), { sizes: 1, reads: 0, result: count });
    }
    assert.deepEqual(run(countArgs, 3, 2), { sizes: 1, reads: 0, result: 0 });
});

for (const [reason, host] of Object.entries<HostOptions>({
    "host error": { readError: 1 },
    "pointer before the buffer": { offset: -1 },
    "pointer past the last byte": { offset: 2 },
    "incomplete UTF-8 sequence": { bytes: [0xe3, 0] },
    "missing terminator": { bytes: [65, 66] },
})) {
    test("discard invalid argument on " + reason, () => {
        assert.deepEqual(run(first, 1, 2, host), { sizes: 1, reads: 1, result: 0 });
    });
}
