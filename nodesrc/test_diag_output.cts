#!/usr/bin/env node
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile, run }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const input = `    let d:
        diag_warn "入力を確認"
        |> diag_with_span Span 4 5 6
        |> diag_add_note "補足"
        |> diag_add_help "修正案"
        |> diag_with_source "parser"
    let ds diags_push diags_one d diag_info "完了"`;
const expected = "warn[warn]: 入力を確認\nat 4:5-6\n補足\nhelp: 修正案\nsource: parser\ninfo[info]: 完了\n";

test("ホストなしで生成した診断文と標準出力の UTF-8 表現が一致する", () => {
    const core = compile(String.raw`#entry main
#target core
#import "alloc/diag/error" as *
#import "alloc/diag/diag" as *
#import "alloc/string/integer/format" as { format }
#import "core/str" as *
#import "core/test" as *
fn main %impure fn void i32 \void:
${input}
    let position %fn Span str @format
    let display %fn &Diag str @format
    let preview %fn &Diags str @format
    let finish %impure fn Diags str @format
    assert eq "42" format 42
    assert eq "4:5-6" position Span 4 5 6
    assert eq format d display &d
    let before preview &ds
    assert_eq 2 diags_len &ds
    let text finish ds
    assert eq before text
    assert eq text ${JSON.stringify(expected)}
    let empty diags_new
    assert eq "" format &empty
    assert eq "" format empty
    len text
`);
    assert.deepEqual(WebAssembly.Module.imports(core), []);
    const { main } = new WebAssembly.Instance(core, {}).exports;
    assert.equal((main as () => number)(), Buffer.byteLength(expected));

    const std = compile(String.raw`#entry main
#target std
#import "alloc/diag/error" as *
#import "std/diag" as *
fn main %impure fn void i32 \void:
${input}
    diags_print ds
    0
`);
    const { result, output, requests } = run(std, ({ bytes }) => ({ count: bytes.length }));
    assert.equal(result, 0);
    assert.equal(output, expected);
    assert.ok(requests.every(({ fd }) => fd === 1));
});

// 先頭だけ異なる等長の診断を使う。負の件数では単独の診断を整形し、1 件分の確保要求を取得する。
const rangeSource = String.raw`#entry main
#target core
#no_prelude
#import "alloc/diag/error" as *
#import "alloc/diag/diag" as *
#import "alloc/collections/vec/storage/fill" as v
#import "alloc/collections/vec/mutation/replace" as v
#import "alloc/collections/vec/mutation/cleanup" as v
#import "core/result" as *
#import "core/math/i32/compare" as { lt, gt }
#extern "range" "bound" fn bound %fn i32 i32

fn main %impure fn i32 str \count:
    let d diag_info "雪🌏"
    if lt count 0:
        then: format d
        else:
            let items unwrap_ok v::filled count d
            if gt count 0:
                then: v::replace &items 0 diag_info "海🌏"
                else: unit
            let text diags_to_string_loop &items bound 1 bound 0 "先頭|"
            v::free items
            text
`;

function outputBytes(run: ReturnType<typeof observe>) {
    const size = new DataView(run.memory.buffer).getUint32(run.result, true);
    return Buffer.from(run.memory.buffer, run.result + 4, size);
}

test("診断の区間を先頭文字列に続けて連結し、範囲外と確保失敗の後も所有領域を解放する", t => {
    const module = compile(rangeSource, allocatorFiles());
    function render(count: number, start = 0, end = count, failAt = 0) {
        return observe(module, count, failAt, {
            range: { bound(index: number) { return index === 0 ? start : end; } },
        });
    }
    const prefix = "先頭|";
    const first = "info[info]: 海🌏\n";
    const rest = "info[info]: 雪🌏\n";
    const row = render(-1);
    assert.deepEqual(outputBytes(row), Buffer.from(rest));
    assert.ok(row.requests.length > 0);
    for (const [count, start, end, rows] of [
        [0, 0, 0, ""], [3, 2, 2, ""], [3, 2, 1, ""], [3, -1, 2, ""], [3, 3, 4, ""],
        [3, 0, 1, first], [3, 1, 2, rest], [3, 0, 2, first + rest],
        [3, 1, 3, rest.repeat(2)], [3, 1, 99, rest.repeat(2)],
    ] as const) {
        const actual = render(count, start, end);
        assert.deepEqual(outputBytes(actual), Buffer.from(prefix + rows), JSON.stringify({ count, start, end }));
        if (!rows) {
            // 空区間では入力の Vec 以外の確保を行わない。
            assert.equal(actual.requests.length, count === 0 ? 0 : 1);
            assert.equal(actual.live.size, 0);
        }
    }

    function checkStorage(actual: ReturnType<typeof observe>, count: number, expected: string) {
        assert.deepEqual(outputBytes(actual), Buffer.from(expected));
        // 単独の診断で生成する永続文字列と最終結果だけが残る。途中のビルダーと Vec は解放される。
        const sizes = Array.from({ length: count }, () => [...row.live.values()]).flat();
        if (expected) sizes.push(Buffer.byteLength(expected) + 4);
        assert.deepEqual([...actual.live.values()].sort((a, b) => a - b), sizes.sort((a, b) => a - b));
    }

    const count = 4;
    const normal = render(count);
    checkStorage(normal, count, prefix + first + rest.repeat(count - 1));
    // 1 件ずつの整形に必要な要求を照合し、その間の追記と最後の文字列生成だけに失敗を注入する。
    const starts = normal.requests.flatMap((_, offset) =>
        row.requests.every((size, i) => normal.requests[offset + i] === size) ? [offset] : []);
    assert.equal(starts.length, count);
    let failures = 0;
    for (let index = 0; index < count; index++) {
        const begin = starts[index] + row.requests.length;
        const end = starts[index + 1] ?? normal.requests.length;
        if (index === 0 || index === 1 || index === count - 1) assert.ok(begin < end);
        for (let request = begin; request < end; request++) {
            const failed = render(count, 0, count, request + 1);
            checkStorage(failed, count, rest.repeat(count - index - 1));
            failures++;
        }
    }

    // 件数を 4 倍にした場合も、領域の倍増による余裕を含めて確保要求量は 5 倍以内に収まる。
    function requested(records: number) {
        const actual = render(records);
        checkStorage(actual, records, prefix + first + rest.repeat(records - 1));
        return actual.requests.reduce((total, size) => total + size, 0);
    }
    const small = requested(64);
    const large = requested(256);
    t.diagnostic(`確保失敗 ${failures} 箇所。ライブラリの確保要求は 64 件で ${small} バイト、256 件で ${large} バイト`);
    assert.ok(large <= small * 5, `64 件で ${small} バイト、256 件で ${large} バイトを要求した`);
});
