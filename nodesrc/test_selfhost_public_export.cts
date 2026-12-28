#!/usr/bin/env node
// 同名の公開関数を複数経路から参照し、署名、定義元、公開先に基づく候補の選択を検査する。
const path: typeof import("node:path") = require("node:path");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#target core
#entry main
#no_prelude
#import "core/math" as *
#import "core/traits/eq" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/module/graph" as *
#import "neplg2/core/module/vfs" as *
#import "neplg2/core/resolve/name_resolver" as *

fn leaf_source %fn i32 str \mode:
    match mode:
        1: "pub fn pick %fn i32 i32 \\x: x\npub fn pick %fn bool bool \\x: x\nfn pick %fn str str \\x: x\n"
        2: "pub fn pick %fn bool bool \\x: x\npub fn pick %fn i32 i32 \\x: x\n"
        3: "pub fn pick %fn i32 i32 \\x: x\npub fn pick %fn i32 bool \\x: true\npub fn pick %impure fn i32 i32 \\x: x\n"
        4: "pub fn pick <.T: Copy> %fn .T .T \\x: x\npub fn pick <.U: Clone> %fn .U .U \\x: x\n"
        5: "pub fn pick <.S, .T> %fn .S .S \\x: x\npub fn pick <.T, .S> %fn .S .S \\x: x\n"
        8: "fn identity %fn i32 i32 \\value: value\npub fn pick %fn i32 fn i32 i32 \\x: @identity\npub fn pick %fn i32 fn i32 i32 \\x\\y: x\n"
        9: "pub fn pick <.T: Eq&Copy> %fn .T .T \\x: x\npub fn pick <.U: Clone&Copy> %fn .U .U \\y: y\n"
        -1: "pub fn pick %fn i32 i32 \\x: x\npub fn pick %fn   i32  i32 \\different: 1\n"
        -2: "pub fn pick <.T: Copy> %fn &.T .T \\x: *x\npub fn pick <.U: Copy> %fn &.U .U \\y: *y\n"
        -6: "pub fn pick <.T: Clone&Copy> %fn .T .T \\x: x\npub fn pick <.U: Copy&Clone> %fn .U .U \\y: y\n"
        -7: "pub fn pick %fn i32 i32 \\x: x\npub fn pick %fn i32 i32 \\_: 1\n"
        -8: "pub fn pick %fn &i32 i32 \\x: *x\npub fn pick %fn & i32 i32 \\y: *y\n"
        -3: "pub fn pick %fn i32 i32 \\x: x\npub enum pick:\n    A\n"
        _: "pub fn pick %fn i32 i32 \\x: x\n"

fn root_source %fn i32 str \mode:
    match mode:
        6: "pub #import \"left\" as *\npub fn pick %fn bool bool \\x: x\n"
        7: "#import \"left\" as not_public\n"
        -4: "pub #import \"left\" as *\npub fn pick %fn i32 i32 \\y: y\n"
        -5: "pub #import \"left\" as *\npub struct pick:\n    value %i32\n"
        _: "pub #import \"left\" as *\npub #import \"right\" as @merge\n"

fn candidates %fn &SelfhostPublicExportTable fn i32 i32 \table\root:
    let mut position 0
    let mut count 0
    let mut valid true
    let mut previous %Option SelfhostPublicExportEntry none
    let name SelfhostExportName "名前pick終" 6 10
    let n selfhost_public_export_table_count table
    while lt position n:
        do:
            match selfhost_public_export_table_next table root "pick" position:
                Option::None:
                    set valid and valid is_none selfhost_public_export_table_next table root name position
                    set position n
                Option::Some idx:
                    match selfhost_public_export_table_next table root name position:
                        Option::None: set valid false
                        Option::Some same: set valid and valid eq idx same
                    let entry unwrap selfhost_public_export_table_get table idx
                    match previous:
                        Option::None: unit
                        Option::Some other:
                            let different or ne entry.origin_module_node_index other.origin_module_node_index not eq entry.origin_def_id other.origin_def_id
                            set valid and valid different
                    set previous some entry
                    set count add count 1
                    set position add idx 1
    let unique is_some selfhost_public_export_table_lookup table root "pick"
    let unique_range is_some selfhost_public_export_table_lookup table root name
    let split is_none selfhost_public_export_table_next table root SelfhostExportName "名pick" 2 7 0
    let reversed is_none selfhost_public_export_table_next table root SelfhostExportName "pick" 4 0 0
    let outside is_none selfhost_public_export_table_next table root SelfhostExportName "pick" 0 5 0
    let stable and valid and eq unique unique_range eq unique eq count 1
    if and stable and split and reversed outside count -98

fn main %impure fn i32 i32 \mode:
    let empty unwrap_ok selfhost_vfs_new
    let one unwrap_ok selfhost_vfs_add empty "leaf" leaf_source mode
    let two unwrap_ok selfhost_vfs_add one "left" "pub #import \"leaf\" as *\n"
    let three unwrap_ok selfhost_vfs_add two "right" "pub #import \"leaf\" as other\n"
    let vfs unwrap_ok selfhost_vfs_add three "root" root_source mode
    let graph unwrap_ok selfhost_build_module_graph &vfs "root"
    let order unwrap_ok selfhost_module_order_build &graph &vfs
    let root unwrap selfhost_module_graph_find_node &graph "root"
    let result if:
        eq mode -9
        then: -9
        else:
            match selfhost_public_export_table_build &graph &vfs &order:
                    Result::Err e:
                        match e:
                            SelfhostPublicExportTableErrorKind::DuplicateVisibleName: -1
                            SelfhostPublicExportTableErrorKind::OutOfMemory: -2
                            _: -99
                    Result::Ok table:
                        let count candidates &table root
                        selfhost_public_export_table_free table
                        count
    selfhost_module_order_free order
    selfhost_module_graph_free graph
    selfhost_vfs_free vfs
    result
`;

let compiled: WebAssembly.Module | undefined;
function exported(mode: number, failAt = 0) {
    compiled ??= compile(source, {
        ...loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib")),
        ...allocatorFiles(),
    });
    return observe(compiled, mode, failAt);
}

test("宣言順と再公開の経路にかかわらず、異なる署名の公開関数を一度ずつ保持する", () => {
    for (const [mode, expected] of [[0, 1], [1, 2], [2, 2], [3, 3], [4, 2], [5, 2], [6, 2], [7, 0], [8, 2], [9, 2]]) {
        const run = exported(mode);
        assert.equal(run.result, expected, `mode ${mode}`);
    }
});

test("同じ署名の関数、同名の列挙型または構造体との衝突を検出する", () => {
    for (let mode = -1; mode >= -8; --mode) {
        const run = exported(mode);
        assert.equal(run.result, -1, `mode ${mode}`);
    }
});

test("表の構築中に確保が失敗すると、宣言名や別名の欠落を成功とせず OutOfMemory を返す", () => {
    const setup = exported(-9);
    const complete = exported(0);
    assert.equal(setup.result, -9);
    assert.equal(complete.result, 1);
    assert.ok(setup.requests.length < complete.requests.length);
    for (let i = setup.requests.length + 1; i <= complete.requests.length; ++i) {
        const failed = exported(0, i);
        assert.equal(failed.result, -2, `allocation ${i}`);
    }
});
