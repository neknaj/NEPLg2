#!/usr/bin/env node
// 長さ、論理容量、実際の確保量を独立に指定し、失敗時の所有権と解放を観測する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/math/bool" as *
#import "core/math/i32" as *
#import "core/mem" as *
#import "core/option" as *
#import "core/result" as *
#extern "sample" "arg" fn arg %fn i32 i32

fn code %fn StdErrorKind i32 \kind:
    match kind:
        StdErrorKind::InvalidOperation: -1
        StdErrorKind::CapacityExceeded: -2
        StdErrorKind::OutOfMemory: -3
        _: -4

// 低水準の構築関数に不正な長さや容量を指定した場合も読み書きの前に拒否する。
fn seed %impure fn void ByteBuilder \void:
    if eq arg 2 0:
        then: byte_builder_with_len byte_builder_empty arg 0
        else:
            let region %RegionToken u8 unwrap_ok alloc_region_bytes 4
            unwrap_ok store region_ptr &region 65
            let builder byte_builder_from_owned_region region 0 arg 1
            byte_builder_with_len builder arg 0

fn recover %fn ByteBuilderError i32 \error:
    let reason error_kind &error
    let original byte_builder_error_builder error
    let preserved and eq len &original arg 0 eq cap &original arg 1
    let valid if eq arg 3 2:
        then:
            let allocated is_some ptr &original
            free original
            allocated
        else if:
            eq arg 3 1
            then:
                match finish original:
                    Result::Err failure:
                        free failure
                        false
                    Result::Ok bytes:
                        let same eq &bytes "A"
                        free bytes
                        same
            else:
                let hidden and is_none ptr &original is_null data_ptr &original
                free original
                hidden
    if and preserved valid code reason -5

fn changed %fn Result ByteBuilder ByteBuilderError i32 \result:
    match result:
        Result::Err error: recover error
        Result::Ok next:
            free next
            0

fn consume %fn ByteBuilder fn ByteBuf i32 \builder\bytes:
    match push builder bytes:
        Result::Ok next:
            free next
            0
        Result::Err error:
            let reason error_kind &error
            free error
            code reason

fn complete %fn ByteBuilder i32 \builder:
    match finish builder:
        Result::Err error: recover error
        Result::Ok bytes:
            let correct eq &bytes "A"
            free bytes
            if correct 0 -6

fn run %impure fn ByteBuilder impure fn i32 i32 \builder\op:
    match op:
        0: changed reserve builder arg 4
        1: changed remove_prefix builder arg 4
        2: changed push builder 42
        3: changed push builder %char '雪'
        4: changed push_decimal builder -42
        5: changed push builder ""
        6: changed push builder "A"
        7: changed push_slice builder "AB" 1 1
        8: changed push_slice builder "AB" 0 1
        9: complete builder
        10: consume builder empty
        11: consume builder unwrap_ok from_str "A"
        12:
            let input empty
            let result push_slice builder &input 0 0
            free input
            changed result
        _:
            let storage %RegionToken u8 unwrap_ok alloc_region_bytes 1
            unwrap_ok store region_ptr &storage 66
            let input io_bytebuf_finish_region storage 2
            if eq op 13:
                then: consume builder input
                else:
                    let result push_slice builder &input 0 arg 4
                    free input
                    changed result

fn main %impure fn i32 i32 \op:
    match op:
        20:
            match byte_builder_next_capacity arg 0 arg 1:
                Result::Err reason: code reason
                Result::Ok capacity: capacity
        21:
            match byte_builder_with_capacity arg 0:
                Result::Err reason: code reason
                Result::Ok builder:
                    free builder
                    0
        _: run seed op
`;

test("長さと容量が不正な場合は追記・確定・先頭除去の前に拒否し、すべての領域を回収する", () => {
    const module = compile(source, allocatorFiles());
    const limit = 2 ** 31 - 16;
    const invalid = -1, exceeded = -2, outOfMemory = -3;
    function check(op: number, args: number[], expected: number, requests: number[], failAt = 0) {
        const label = JSON.stringify({ op, args, failAt });
        const run = observe(module, op, failAt, { sample: { arg: (i: number) => args[i] } });
        assert.equal(run.result, expected, label);
        assert.deepEqual(run.requests, requests, label);
        assert.equal(run.live.size, 0, label);
        assert.equal(run.frees, requests.length - Number(failAt > 0 && failAt <= requests.length), label);
    }

    // 領域なし、負の長さ、長さが容量を超える場合、容量が領域を超える場合を区別する。
    for (const [length, cap, owned] of [
        [1, 0, 0], [-1, 0, 0], [-1, 4, 1], [5, 4, 1], [0, 0, 1], [0, -1, 1], [1, 5, 1],
    ]) {
        for (let op = 0; op <= 12; ++op) {
            const requests = owned ? [4] : [];
            if (op === 11) requests.push(1);
            check(op, [length, cap, owned, 0, 0], invalid, requests);
        }
    }
    check(1, [1, 5, 1, 0, 1], invalid, [4]);
    for (const length of [-(2 ** 31), 2 ** 31 - 1]) {
        check(0, [length, 4, 1, 0, 1], invalid, [4]);
    }

    // 有効なビルダーは失敗後に再度確定し、返却されたデータも確認する。最後の 1 バイトは縮小時の要求である。
    check(13, [1, 4, 1, 1], invalid, [4, 1]);
    for (const end of [0, 1]) check(14, [1, 4, 1, 1, end], invalid, [4, 1, 1]);

    // 大きな要求はアロケータに渡さない。誤って到達した場合にも実際の巨大な領域確保を防ぐ。
    check(20, [limit / 2, limit], limit, []);
    check(20, [limit / 2 + 1, limit], exceeded, []);
    check(20, [0, 2 ** 30], 2 ** 30, []);
    check(20, [0, 2 ** 30 + 1], exceeded, []);
    check(20, [4, -1], invalid, []);
    check(21, [-1], invalid, []);
    check(21, [limit + 1], exceeded, [], 1);
    check(0, [1, 4, 1, 1, -(2 ** 31)], invalid, [4, 1]);
    for (const additional of [2 ** 30, limit, 2 ** 31 - 1]) {
        check(0, [1, 4, 1, 2, additional], exceeded, [4], 2);
    }

    // 予約時の拡張と確定時の縮小で再確保を失敗させ、元の長さ、容量、先頭バイトを照合する。
    check(0, [1, 4, 1, 1, 4], outOfMemory, [4, 8, 1], 2);
    check(9, [1, 4, 1, 1], outOfMemory, [4, 1, 1], 2);
    check(9, [1, 4, 1, 1], 0, [4, 1]);
    check(9, [1, 1, 1, 1], 0, [4]);
});
