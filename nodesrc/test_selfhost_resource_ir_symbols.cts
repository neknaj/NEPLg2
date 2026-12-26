#!/usr/bin/env node
// シンボルの再登録と、登録時の確保失敗におけるレコード表および綴りの配列の解放を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#entry main
#target core
#indent 4
#import "core/math" as *
#import "core/result" as *
#import "alloc/diag/error" as *
#import "neplg2/core/codegen/resource_ir_place_projection" as *

fn failure %fn StdErrorKind fn i32 i32 \error\code:
    match error:
        StdErrorKind::OutOfMemory: code
        _: -1

fn failure %fn SelfhostResourceIrCanonicalSymbolErrorKind i32 \error:
    match error:
        SelfhostResourceIrCanonicalSymbolErrorKind::RecordTableAllocFailed e: failure e 1
        SelfhostResourceIrCanonicalSymbolErrorKind::ByteTableAllocFailed e: failure e 2
        SelfhostResourceIrCanonicalSymbolErrorKind::BytePushFailed e: failure e 3
        SelfhostResourceIrCanonicalSymbolErrorKind::RecordPushFailed e: failure e 4
        _: -1

fn fill %impure fn SelfhostResourceIrCanonicalSymbolTable i32 \table:
    let mut owner %Result SelfhostResourceIrCanonicalSymbolTable SelfhostResourceIrCanonicalSymbolErrorKind Result::Ok table
    let mut i 0
    while lt i 10:
        do:
            let next match i:
                0: "A"
                1: "B"
                2: "C"
                3: "D"
                4: "E"
                5: "F"
                6: "G"
                7: "H"
                8: "I"
                _: "J"
            set owner match owner:
                Result::Err e: Result::Err e
                Result::Ok current:
                    match selfhost_resource_ir_canonical_symbol_table_intern current next:
                        Result::Err e: Result::Err e
                        Result::Ok added: Result::Ok selfhost_resource_ir_interned_into_table added
            set i add i 1
    match owner:
        Result::Err e: failure e
        Result::Ok final_table:
            selfhost_resource_ir_canonical_symbol_table_free final_table
            0

fn main %impure fn i32 i32 \mode:
    let name "列挙型のバリアント名"
    match selfhost_resource_ir_canonical_symbol_table_new:
        Result::Err e: failure e
        Result::Ok empty:
            match selfhost_resource_ir_canonical_symbol_table_intern empty name:
                Result::Err e: failure e
                Result::Ok first:
                    let symbol selfhost_resource_ir_interned_symbol &first
                    let table selfhost_resource_ir_interned_into_table first
                    if eq mode 0:
                        then:
                            selfhost_resource_ir_canonical_symbol_table_free table
                            0
                        else:
                            let next if eq mode 1 name "列挙型のバリアント名の続き"
                            match selfhost_resource_ir_canonical_symbol_table_intern table next:
                                Result::Err e: failure e
                                Result::Ok second:
                                    let same same_symbol symbol selfhost_resource_ir_interned_symbol &second
                                    let updated selfhost_resource_ir_interned_into_table second
                                    if and (eq mode 2) (not same):
                                        then: fill updated
                                        else:
                                            selfhost_resource_ir_canonical_symbol_table_free updated
                                            if eq same (eq mode 1) 0 -1
`;

let compiled: WebAssembly.Module | undefined;
function register(mode: number, failAt = 0) {
    compiled ??= compile(source, {
        ...loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib")),
        ...allocatorFiles(),
    });
    const run = observe(compiled, mode, failAt);
    assert.equal(run.live.size, 0, "mode " + mode + ", allocation " + failAt);
    return run;
}

test("同じ UTF-8 の綴りを再登録すると、再確保せず同じシンボルを返す", () => {
    const first = register(0);
    const repeated = register(1);
    assert.equal(first.result, 0);
    assert.equal(repeated.result, 0);
    assert.deepEqual(repeated.requests, first.requests);
});

test("シンボルを追加する各段階で確保に失敗すると、原因を伝え、途中まで構築した表を解放する", () => {
    const kinds = new Set<number>();
    const complete = register(2);
    assert.equal(complete.result, 0);
    for (let i = 1; i <= complete.requests.length; ++i) {
        const failed = register(2, i);
        assert.ok([1, 2, 3, 4].includes(failed.result), "allocation " + i);
        kinds.add(failed.result);
    }
    assert.deepEqual(kinds, new Set([1, 2, 3, 4]));
});
