#!/usr/bin/env node
// メモリ FS の確保要求を 1 回ずつ失敗させ、再試行後の内容と解放回数を確認する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

// 静的な名前を使い、寿命がプログラム全体に及ぶ動的な str の確保を含めない。
// 負の入力では初期状態だけを作成し、操作前に発生する確保要求の列を記録する。
const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as fs
#import "alloc/fs/memory" as { MemoryFs, MemoryLimits, UpdateError, VfsError, VfsOperation, VfsErrorKind }
#import "alloc/collections/vec/access/header" as header
#import "alloc/collections/vec/mutation/cleanup" as cleanup
#import "alloc/collections/vec/query/get" as items
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/math/bool" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as text
#import "core/test" as *

fn initial %impure fn i32 MemoryFs \count:
    let f0 unwrap_ok fs::new MemoryLimits 3 1 11
    if eq count 0:
        then: f0
        else:
            let f1 unwrap_ok fs::write f0 "z" "Z"
            if eq count 1:
                then: f1
                else:
                    let f2 unwrap_ok fs::write f1 "a" "aaa"
                    if eq count 2 then f2 else unwrap_ok fs::write f2 "m" "mm"

fn file %impure fn &MemoryFs impure fn i32 impure fn str impure fn str unit \source\index\name\expected:
    let entry unwrap_ok fs::entry_at source index
    assert text::eq entry.path name
    assert not entry.directory
    assert eq sub entry.end entry.start text::len expected
    let bytes unwrap_ok %Result ByteBuf VfsError fs::read source name
    assert buf::eq &bytes expected
    buf::free bytes

fn check %impure fn &MemoryFs impure fn i32 impure fn str impure fn str unit \source\count\a\m:
    assert eq fs::len source count
    let total add if gt count 0 then 1 else 0 add text::len a text::len m
    assert eq fs::data_len source total
    if gt count 0:
        then: file source 0 "z" "Z"
        else: unit
    if gt text::len a 0:
        then: file source 1 "a" a
        else: assert not unwrap_ok fs::exists source "a"
    if gt text::len m 0:
        then: file source sub count 1 "m" m
        else: assert not unwrap_ok fs::exists source "m"

fn original %impure fn &MemoryFs impure fn i32 unit \source\count:
    let a if ge count 2 then "aaa" else ""
    let m if ge count 3 then "mm" else ""
    check source count a m

fn changed %impure fn &MemoryFs impure fn i32 unit \source\mode:
    match mode:
        0: original source 1
        1: original source 2
        2: check source 3 "aaa" "0123456"
        3: check source 3 "01234567" "mm"
        4: check source 3 "Q" "mm"
        5: check source 2 "" "mm"
        8: check source 3 "012" "mm"
        9: check source 3 "A\x00B" "mm"
        _: original source 3

fn listing %impure fn MemoryFs Result MemoryFs UpdateError MemoryFs \source:
    match fs::read_dir &source ".":
        Result::Err e: Result::Err fs::failure source e
        Result::Ok names:
            assert eq header::len &names 3
            assert text::eq unwrap items::get &names 0 "a"
            assert text::eq unwrap items::get &names 1 "m"
            assert text::eq unwrap items::get &names 2 "z"
            cleanup::free names
            Result::Ok source

fn contents %impure fn MemoryFs Result MemoryFs UpdateError MemoryFs \source:
    match %Result ByteBuf VfsError fs::read &source "a":
        Result::Err e: Result::Err fs::failure source e
        Result::Ok bytes:
            assert buf::eq &bytes "aaa"
            buf::free bytes
            Result::Ok source

fn apply %impure fn MemoryFs impure fn &ByteBuf impure fn i32 Result MemoryFs UpdateError MemoryFs \source\input\mode:
    match mode:
        0: fs::write source "z" "Z"
        1: fs::write source "a" "aaa"
        2: fs::write_slice source "m" input 1 8
        3: fs::write_slice source "a" input 1 9
        4: fs::write source "a" "Q"
        5: fs::remove_file source "a"
        6: listing source
        7: contents source
        8: fs::write_slice source "a" input 1 4
        _: fs::write source "a" "A\x00B"

fn allocation_failure %fn VfsError fn i32 bool \cause\mode:
    let operation match cause.operation:
        VfsOperation::Write: le mode 4
        VfsOperation::RemoveFile: eq mode 5
        VfsOperation::ReadDir: eq mode 6
        VfsOperation::Read: eq mode 7
        _: false
    let storage match cause.kind:
        VfsErrorKind::Storage: true
        _: false
    let exhausted match cause.detail:
        Option::Some kind:
            match kind:
                StdErrorKind::OutOfMemory: true
                _: false
        Option::None: false
    and operation and storage and exhausted is_none cause.errno

fn exercise %impure fn &ByteBuf impure fn i32 i32 \input\mode:
    if lt mode 0:
        then:
            fs::free initial sub -1 mode
            0
        else:
            let count if lt mode 3 then mode else 3
            let source initial count
            match apply source input mode:
                Result::Ok next:
                    changed &next mode
                    fs::free next
                    0
                Result::Err failure:
                    assert allocation_failure fs::error &failure mode
                    let recovered fs::into_owner failure
                    original &recovered count
                    let next unwrap_ok apply recovered input mode
                    changed &next mode
                    fs::free next
                    1

fn main %impure fn i32 i32 \mode:
    let input unwrap_ok buf::from_str "_01234567_"
    let result exercise &input mode
    assert buf::eq &input "_01234567_"
    buf::free input
    result
`;

test("MemoryFs の追加、置換、削除、列挙、読み取りは確保失敗後も再試行できる", () => {
    const files = loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib"));
    const module = compile(source, { ...files, ...allocatorFiles(files) });

    function run(mode: number, failAt = 0) {
        const label = JSON.stringify({ mode, failAt });
        const result = observe(module, mode, failAt);
        assert.equal(result.result, Number(failAt > 0), label);
        assert.equal(result.live.size, 0, label);
        assert.equal(result.frees, result.requests.length - Number(failAt > 0), label);
        return result.requests;
    }

    // 索引 1 件の大きさは実際のレイアウトから得る。3 件の上限を 4 件まで切り上げない。
    const setup = [run(-1), run(-2), run(-3), run(-4)];
    assert.deepEqual(setup[0], [10]);
    const entry = setup[1][2];
    assert.ok(entry > 0);
    assert.deepEqual(setup[1], [...setup[0], 8, entry]);
    assert.deepEqual(setup[2], [...setup[1], 2 * entry]);
    assert.deepEqual(setup[3], [...setup[2], 3 * entry]);

    // 内容検査は登録順に各本文の長さだけ ByteBuf を確保する。
    const previous = [[], [1], [1, 3], [1, 3, 2]];
    const cases = [
        { mode: 0, sizes: [1], allocations: [8, entry] },
        { mode: 1, sizes: [1, 3], allocations: [2 * entry] },
        { mode: 2, sizes: [1, 3, 7], allocations: [11, 3 * entry] },
        { mode: 3, sizes: [1, 8, 2], allocations: [11, 3 * entry] },
        { mode: 4, sizes: [1, 1, 2], allocations: [3 * entry] },
        { mode: 5, sizes: [1, 2], allocations: [2 * entry] },
        { mode: 6, sizes: [1, 3, 2], allocations: undefined },
        { mode: 7, sizes: [1, 3, 2], allocations: [3] },
        { mode: 8, sizes: [1, 3, 2], allocations: [] },
        { mode: 9, sizes: [1, 3, 2], allocations: [] },
    ];

    for (const { mode, sizes, allocations } of cases) {
        const count = Math.min(mode, 3);
        const prefix = setup[count];
        const normal = run(mode);
        const label = JSON.stringify({ mode });
        assert.deepEqual(normal.slice(0, prefix.length), prefix, label);
        assert.deepEqual(normal.slice(-sizes.length), sizes, label);
        const operation = normal.slice(prefix.length, -sizes.length);
        if (allocations) assert.deepEqual(operation, allocations, label);
        else assert.ok(operation.length >= 2, "列挙結果を一部構築した状態での確保失敗を検査する");

        for (let i = 1; i <= operation.length; ++i) {
            const failAt = prefix.length + i;
            // 失敗前の状態を照合した後、元の入力を再利用する。
            // 失敗時に余分な容量を保持すると、再試行の確保要求が正常時と異なる。
            assert.deepEqual(run(mode, failAt), [
                ...normal.slice(0, failAt), ...previous[count], ...operation, ...sizes,
            ], JSON.stringify({ mode, failAt }));
        }
    }
});
