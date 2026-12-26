#!/usr/bin/env node
// インポートの原文位置、確保失敗の伝搬、長い行と多数の行での呼び出し深度を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const prefix = "//" + "x".repeat(32_768) + "\r\n" + "\n".repeat(8192) + "#important\r";
const directive = 'pub\t#import "辞書" as 検索';
const source = String.raw`#target core
#entry main
#no_prelude
#import "core/math" as *
#import "core/traits/eq" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as text
#import "alloc/collections/vec" as v
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/module/import_scan" as *
#import "neplg2/core/module/stdlib_map" as *
#import "neplg2/core/infra/span" as *

fn path_test %impure fn i32 i32 \mode:
    let map selfhost_module_path_map_new "user" "stdlib"
    let spec match mode:
        1: "/stdlib/core/name"
        2: "core/name"
        3: "../name"
        4: "./././name"
        5: ${JSON.stringify("./".repeat(8192) + "name")}
        6: "/stdlib_local/name"
        7: "../../outside"
        _: "./name"
    match selfhost_module_path_resolve_import &map "user/app/main.nepl" (source_span_empty_unchecked 0 0) spec:
        Result::Ok resolved:
            let from_stdlib or (eq mode 1) (eq mode 2)
            let expected match mode:
                1: "stdlib/core/name.nepl"
                2: "stdlib/core/name.nepl"
                3: "user/name.nepl"
                6: "stdlib_local/name.nepl"
                _: "user/app/name.nepl"
            let valid and (eq from_stdlib (selfhost_resolved_module_path_is_stdlib resolved)) (text::eq expected resolved.path)
            if valid 1 0
        Result::Err diag:
            match diag.code:
                SelfhostDiagnosticCode::Resolve code:
                    match code:
                        SelfhostResolveDiagnosticCode::ModulePathOutOfMemory: -1
                        SelfhostResolveDiagnosticCode::ModulePathEscapeRoot: -4
                        _: -2
                _: -3

fn scan_test %impure fn i32 i32 \mode:
    let source %str match mode:
        1: ${JSON.stringify(prefix + directive + "\r\n")}
        2: "#import\n#import \"valid\" as valid\n"
        3: "pub #import \"a\" as *\r#import \"b\" as @merge\n#import \"c\" as c"
        _: "pub #import \"辞書\" as 検索\n"
    match selfhost_scan_module_imports_with_file_id source 7:
        Result::Err diag:
            match diag.code:
                SelfhostDiagnosticCode::Parser code:
                    match code:
                        SelfhostParserDiagnosticCode::OutOfMemory:
                            match diag.primary_label:
                                Option::Some label: if (eq label.span.file_id 7) -1 -99
                                Option::None: -98
                        SelfhostParserDiagnosticCode::ImportPathQuoteExpected: -2
                        _: -97
                _: -96
        Result::Ok entries:
            let count v::len &entries
            let result if:
                eq mode 3
                then: count
                else:
                    match v::get &entries 0:
                        Option::None: -95
                        Option::Some entry:
                            let valid and (eq count 1) and (eq entry.span.file_id 7) (selfhost_import_record_is_public &entry)
                            let names and (text::eq entry.path "辞書") (text::eq entry.alias "検索")
                            let position eq entry.import_span.start (add entry.span.start 4)
                            let alias text::range_eq source entry.alias_span.start entry.alias_span.end "検索"
                            if (and (and valid names) (and position alias)) entry.span.start -94
            v::free entries
            result

fn main %impure fn i32 i32 \mode:
    if (lt mode 10) (scan_test mode) (path_test (sub mode 10))
`;

let compiled: WebAssembly.Module | undefined;
function scan(mode: number, failAt = 0) {
    compiled ??= compile(source, allocatorFiles());
    return observe(compiled, mode, failAt);
}

test("長い行と多数の空行を含むソースから公開指令と UTF-8 の別名の位置を取得する", () => {
    const short = scan(0);
    const long = scan(1);
    assert.equal(short.result, 0);
    assert.equal(long.result, Buffer.byteLength(prefix));
    assert.deepEqual(short.requests, long.requests);
    assert.equal(short.requests.length, 3, "記録用の配列、パス、別名を各 1 回確保する");
});

test("引数の欠落を次の行の引用符で補わず、CR と LF を個別に認識する", () => {
    assert.equal(scan(2).result, -2);
    assert.equal(scan(3).result, 3);
});

test("配列、パス、別名の確保が失敗したときに指令のファイル ID を診断に保持する", () => {
    for (let i = 1; i <= scan(0).requests.length; ++i) {
        assert.equal(scan(0, i).result, -1, `allocation ${i}`);
    }
});

test("基準パス、相対パス、絶対パスの確保失敗を別のモジュールの成功と混同しない", () => {
    for (let mode = 10; mode <= 16; ++mode) {
        const complete = scan(mode);
        assert.equal(complete.result, 1, `mode ${mode}`);
        assert.equal(complete.live.size, 1, "確定したパスの文字列だけが残る");
        for (let i = 1; i <= complete.requests.length; ++i) {
            const failed = scan(mode, i);
            assert.equal(failed.result, -1, `mode ${mode}, allocation ${i}`);
            assert.equal(failed.live.size, 0);
        }
    }
    assert.deepEqual(scan(10).requests, scan(15).requests, "先頭の ./ を 8192 回繰り返しても確保量は一定である");
    assert.equal(scan(17).result, -4, "ルートを越える相対パスを拒否する");
});
