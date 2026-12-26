#!/usr/bin/env node
// 同じ依存先を別の位置から参照し、辺の一意性、探索順、メモリ解放を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#target core
#entry main
#no_prelude
#import "core/math" as *
#import "core/str" as text
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/module/graph" as *
#import "neplg2/core/module/vfs" as *
#import "neplg2/core/resolve/name_resolver/module_order" as *

fn diagnostic %fn SelfhostModuleOrderErrorKind i32 \kind:
    match kind:
        SelfhostModuleOrderErrorKind::Cycle: -1
        SelfhostModuleOrderErrorKind::SelfEdge: -2
        SelfhostModuleOrderErrorKind::DanglingEdgeFrom: -3
        SelfhostModuleOrderErrorKind::DanglingEdgeTo: -4
        SelfhostModuleOrderErrorKind::DuplicateExactEdge: -5
        SelfhostModuleOrderErrorKind::DuplicateNodeFile: -6
        SelfhostModuleOrderErrorKind::SourceFileIdMismatch: -7
        SelfhostModuleOrderErrorKind::SourceFileDuplicate: -8
        SelfhostModuleOrderErrorKind::SourceFileMissing: -9
        SelfhostModuleOrderErrorKind::DuplicateNodePath: -10
        SelfhostModuleOrderErrorKind::GraphInvariant: -11
        SelfhostModuleOrderErrorKind::OutOfMemory: -12

fn files %impure fn i32 SelfhostVirtualFileSystem \mode:
    let base unwrap_ok selfhost_vfs_new
    let root unwrap_ok selfhost_vfs_add base "root" ""
    let leaf unwrap_ok selfhost_vfs_add root (if eq mode -9 "other" "leaf") ""
    if eq mode -8 (unwrap_ok selfhost_vfs_add leaf "leaf" "") leaf

fn add_edge %impure fn SelfhostModuleGraph impure fn str impure fn str impure fn i32 SelfhostModuleGraph \graph\from\to\start:
    let span source_span_new_unchecked 0 start (add start 1)
    unwrap_ok selfhost_module_graph_push graph (SelfhostModuleGraphEdge from to span) span

fn graph_for %impure fn i32 SelfhostModuleGraph \mode:
    let span source_span_empty_unchecked 0 0
    let base unwrap_ok selfhost_module_graph_new
    let root SelfhostModuleGraphNode "root" 0 SelfhostModuleGraphNodeStatus::Done 1
    let file if eq mode -6 0 (if eq mode -7 5 1)
    let leaf SelfhostModuleGraphNode (if eq mode -10 "root" "leaf") file SelfhostModuleGraphNodeStatus::Done 0
    let one unwrap_ok selfhost_module_graph_push base root span
    let mut graph unwrap_ok selfhost_module_graph_push one leaf span
    let count if gt mode 0 mode 1
    let mut i 0
    while lt i count:
        do:
            set graph add_edge graph "root" "leaf" i
            set i add i 1
    match mode:
        -1: add_edge graph "leaf" "root" 2
        -2: add_edge graph "root" "root" 2
        -3: add_edge graph "other" "leaf" 2
        -4: add_edge graph "root" "other" 2
        -5: add_edge graph "root" "leaf" 0
        _: graph

fn verify %impure fn SelfhostModuleGraph impure fn &SelfhostVirtualFileSystem impure fn i32 i32 \graph\vfs\mode:
    match selfhost_module_order_build &graph vfs:
        Result::Err error:
            selfhost_module_graph_free graph
            diagnostic error
        Result::Ok order:
            let first unwrap selfhost_module_order_get &order 0
            let second unwrap selfhost_module_order_get &order 1
            let ok and (eq 2 selfhost_module_order_len &order) and (text::eq first.module_path "leaf") (text::eq second.module_path "root")
            let current match mode:
                -12: add_edge graph "leaf" "root" 2
                -13: add_edge graph "root" "leaf" 0
                -14: selfhost_module_graph_set_node graph 1 (SelfhostModuleGraphNode "leaf" 3 SelfhostModuleGraphNodeStatus::Done 0)
                _: graph
            let verified match selfhost_module_order_validate_against &current vfs &order:
                Option::None: if ok 1 0
                Option::Some e: diagnostic e
            selfhost_module_order_free order
            selfhost_module_graph_free current
            verified

fn main %impure fn i32 i32 \mode:
    let graph graph_for mode
    let vfs files mode
    let result if:
        eq mode -11
        then:
            selfhost_module_graph_free graph
            -11
        else:
            verify graph &vfs mode
    selfhost_vfs_free vfs
    result
`;

let compiled: WebAssembly.Module | undefined;
function moduleForTests() {
    return compiled ??= compile(source, allocatorFiles());
}

test("同じ依存先を異なる位置から参照した場合は各辺を区別し、依存先を一度だけ登録する", () => {
    for (const count of [1, 192]) {
        const run = observe(moduleForTests(), count);
        assert.equal(run.result, 1);
        assert.equal(run.live.size, 0);
    }
});

test("モジュールの循環、自己参照、端点の欠落、重複、VFS の不整合を区別する", () => {
    for (let mode = -1; mode >= -10; --mode) {
        const run = observe(moduleForTests(), mode);
        assert.equal(run.result, mode);
        assert.equal(run.live.size, 0);
    }
});

test("検査順序の構築後に追加された逆向きの辺、重複した辺、ファイル ID の変更を検出する", () => {
    for (const [mode, error] of [[-12, -1], [-13, -5], [-14, -7]]) {
        const run = observe(moduleForTests(), mode);
        assert.equal(run.result, error);
        assert.equal(run.live.size, 0);
    }
});

test("検査順序の構築中に確保が失敗しても、探索中の配列と確定済みの配列を解放する", () => {
    const setup = observe(moduleForTests(), -11);
    const complete = observe(moduleForTests(), 1);
    assert.equal(setup.result, -11);
    assert.equal(setup.live.size, 0);
    assert.ok(complete.requests.length > setup.requests.length);
    for (let i = setup.requests.length + 1; i <= complete.requests.length; ++i) {
        const run = observe(moduleForTests(), 1, i);
        assert.equal(run.result, -12);
        assert.equal(run.live.size, 0);
    }
});
