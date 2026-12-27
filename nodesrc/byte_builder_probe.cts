// テスト専用の仮想ファイルで 1 バイトの書き込みを止め、失敗後の解放と再試行を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

// 1 はエラーとともにバッファを返す。2 は成功を返すが、長さを増やさずに 1 バイトを落とす。
function builderFiles() {
    const file = "stdlib/alloc/io/bytebuilder/append.nepl";
    const original = fs.readFileSync(path.resolve(__dirname, "..", file), "utf8");
    const signature = String.raw`pub fn byte_builder_push_u8 %fn ByteBuilder fn i32 Result ByteBuilder ByteBuilderError \builder\byte:`;
    assert.equal(original.split(signature).length, 2, "バイト追加の入口を一意に特定できない");
    const injected = original.replace(signature, `#extern "test" "inject" fn inject %fn i32 i32
${signature}
    match inject (len &builder):
        1: Result::Err ByteBuilderError builder StdErrorKind::InvalidOperation
        2: Result::Ok builder
        _: push_checked builder byte

${signature.replace("pub fn byte_builder_push_u8", "fn push_checked")}`);
    return { ["/" + file]: injected };
}

// main は同じ関数から 2 回出力し、2 回目の成功を確認した上で 1 回目の結果を返す。
function checkWriteFailures(source: string, files: Record<string, string>, input: number, offsets: Iterable<number>,
                            expected: { invalidOperation: number; lengthMismatch: number }) {
    const module = compile(source, { ...files, ...allocatorFiles(), ...builderFiles() });
    for (const offset of offsets) {
        for (const [mode, status] of [[1, expected.invalidOperation], [2, expected.lengthMismatch]]) {
            let sent = false;
            const run = observe(module, input, 0, {
                test: {
                    inject(n: number) {
                        if (sent || n !== offset) return 0;
                        sent = true;
                        return mode;
                    },
                },
            });
            const location = `位置 ${offset}、障害 ${mode}`;
            assert.ok(sent, location);
            assert.equal(run.result, status, location);
            assert.equal(run.live.size, 0, location);
        }
    }
}

const probe = { checkWriteFailures };
export type ByteBuilderProbe = typeof probe;
module.exports = probe;
