// WASI が通知したバイト数と、次の呼び出しで渡す範囲を照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { before, test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromDist } = require("./compiler_loader.js");

type Program = WebAssembly.Module;
type Request = { fd: number, data: Uint8Array };
type Host = (request: Request) => number;

const writer = String.raw`#entry main
#indent 4
#target std
#import "std/streamio/writer" as *
#import "std/iotarget" as *
#import "core/result" as *
#import "core/option" as *
#import "alloc/io" as *

fn main %impure fn void i32 \void:
    let sent:
        open WriteStream::Stdio
        |> write "AあB"
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::WriteFailed:
                    match recover e:
                        Option::None: 3
                        Option::Some retry:
                            match close retry:
                                Result::Ok _: 1
                                Result::Err last:
                                    discard last
                                    2
                _:
                    discard e
                    4
`;

// flush が失敗した場合は、評価済みの bytes も後続の改行も再試行に含めない。
const chained = writer
    .replace("    let sent:", '    let bytes unwrap_ok from_str "追加"\n    let sent:')
    .replace("WriteStream::Stdio", "WriteStream::Stderr")
    .replace("        |> close", `        |> flush
        |> writeln bytes
        |> write "末尾"
        |> flush
        |> close`);
const sample = fs.readFileSync(path.join(__dirname, "../examples/stream_writer_retry.nepl"), "utf8");
const fileWriter = String.raw`#entry main
#indent 4
#target std
#import "std/fs/write/fd" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match fs_write_fd_bytes_raw_errno 3 unwrap_ok from_str "AあB":
        Result::Ok _:
            0
        Result::Err code:
            code`;
const reader = String.raw`#entry main
#indent 4
#target std
#import "std/fs/read/fd" as *
#import "std/stdio/read/buffer" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/math" as *

fn main %impure fn void i32 \void:
    let file unwrap_err fs_read_fd_bytes_raw_errno 3
    let _ unwrap_err stdio_read_all_buffer_result
    let _ unwrap_err stdio_read_line_buffer_result
    file`;

let stdout: Program, stderr: Program, afterFailure: Program, example: Program, file: Program, input: Program;

before(async () => {
    const dist = process.argv[2] ?? process.env.NEPL_DIST ?? path.join(__dirname, "../dist");
    const { api } = await loadCompilerFromDist(path.resolve(dist));
    function compile(source: string): Program {
        const session = new api.CompilerSession();
        try {
            const bytes = session.compile_source_with_vfs_and_profile("/virtual/entry.nepl", source, {}, "release");
            return new WebAssembly.Module(Uint8Array.from(bytes));
        } finally {
            session.free();
        }
    }
    stdout = compile(writer);
    stderr = compile(writer.replace("WriteStream::Stdio", "WriteStream::Stderr"));
    afterFailure = compile(chained);
    example = compile(sample);
    file = compile(fileWriter);
    input = compile(reader);
});

function run(program: Program, host: { read?: Host, write?: Host }): number {
    let calls = 0;
    function transfer(method: "read" | "write") {
        return (fd: number, vectors: number, count: number, out: number) => {
            assert.ok(++calls <= 16, "I/O failed to make progress");
            assert.equal(count, 1);
            const io = host[method];
            assert.ok(io, "unexpected fd_" + method);
            const memory = instance.exports.memory as WebAssembly.Memory;
            const view = new DataView(memory.buffer);
            const start = view.getUint32(vectors, true);
            const size = view.getUint32(vectors + 4, true);
            assert.ok(size > 0);
            const result = io({ fd, data: new Uint8Array(memory.buffer, start, size) });
            // エラー時は、誤って出力欄を参照すると全量を送信済みとみなす値を入れる。
            view.setUint32(out, result < 0 ? size : result, true);
            return result < 0 ? -result : 0;
        };
    }
    const unused = () => assert.fail("unexpected file operation");
    const instance: WebAssembly.Instance = new WebAssembly.Instance(program, {
        wasi_snapshot_preview1: {
            fd_read: transfer("read"), fd_write: transfer("write"), proc_exit: unused,
            path_open: unused, path_filestat_get: unused, fd_readdir: unused, fd_close: unused,
        },
    });
    return (instance.exports.main as () => number)();
}

const bytes = Buffer.from("AあB");

function checkOutput(program: Program, fd: number, plan: number[], status: number, lengths: number[], accepted = bytes.length) {
    let offset = 0;
    const requested: number[] = [];
    const result = run(program, {
        write({ fd: actual, data }) {
            assert.equal(actual, fd);
            assert.deepEqual(Buffer.from(data), bytes.subarray(offset), "the host must see only the pending suffix");
            const count = plan[requested.length] ?? data.length;
            requested.push(data.length);
            if (count > 0 && count <= data.length) offset += count;
            return count;
        },
    });
    assert.equal(result, status);
    assert.deepEqual(requested, lengths);
    assert.equal(offset, accepted);
}

for (const fd of [1, 2]) {
    test("fd " + fd + " resumes at the first unacknowledged byte", () => {
        const output = fd === 1 ? stdout : stderr;
        checkOutput(output, fd, [], 0, [5]);
        checkOutput(output, fd, [1, 1, 1, 1, 1], 0, [5, 4, 3, 2, 1]);
        for (let split = 1; split < bytes.length; split++) {
            checkOutput(output, fd, [split, -29], 1, [5, 5 - split, 5 - split]);
        }
        checkOutput(output, fd, [-29], 1, [5, 5]);
        checkOutput(output, fd, [2, -29, -29], 2, [5, 3, 3], 2);
        checkOutput(output, fd, [2, -29, 1, -29], 2, [5, 3, 3, 2], 3);
        for (const count of [0, 6, 0xffffffff]) {
            checkOutput(output, fd, [count], 1, [5, 5]);
            checkOutput(output, fd, [2, count], 1, [5, 3, 3]);
        }
        checkOutput(output, fd, [2, 4], 1, [5, 3, 3]);
    });
}

test("a failed pipeline preserves only the unacknowledged bytes on stderr", () => {
    for (let split = 1; split < bytes.length; ++split) {
        checkOutput(afterFailure, 2, [split, -29], 1, [5, 5 - split, 5 - split]);
    }
    checkOutput(afterFailure, 2, [2, -29, -29], 2, [5, 3, 3], 2);
    const accepted: Buffer[] = [];
    const result = run(afterFailure, {
        write({ fd, data }) {
            assert.equal(fd, 2);
            accepted.push(Buffer.from(data));
            return data.length;
        },
    });
    assert.equal(result, 0);
    assert.deepEqual(accepted, [bytes, Buffer.from("追加\n末尾")]);
});

test("the example retries a failed close once and reports a second failure", () => {
    checkOutput(example, 1, [], 0, [5]);
    checkOutput(example, 1, [2, -29], 0, [5, 3, 3]);
    checkOutput(example, 1, [2, -29, 1, -29], 2, [5, 3, 3, 2], 3);
});

test("file writes propagate errno and reject invalid byte counts", () => {
    checkOutput(file, 3, [1, 2, 2], 0, [5, 4, 2]);
    checkOutput(file, 3, [2, -63], 63, [5, 3], 2);
    for (const count of [0, 4, 0xffffffff]) {
        checkOutput(file, 3, [2, count], 5, [5, 3], 2);
    }
});

test("file and standard input reject a count outside the requested buffer", () => {
    for (const excessive of [false, true]) {
        const fds: number[] = [];
        const result = run(input, {
            read({ fd, data }) {
                fds.push(fd);
                return excessive ? data.length + 1 : 0xffffffff;
            },
        });
        assert.deepEqual(fds, [3, 0, 0]);
        assert.equal(result, 28);
    }
});
