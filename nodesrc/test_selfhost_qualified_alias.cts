#!/usr/bin/env node
// 参照からノードだけを求める経路と、宣言表を構築する経路に同じグラフを渡して検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#target core
#entry main
#no_prelude
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/module/graph" as *
#import "neplg2/core/module/vfs" as *
#import "neplg2/core/resolve/name_resolver/qualified_enum_import" as *

fn diagnostic %fn SelfhostQualifiedEnumImportErrorKind i32 \kind:
    match kind:
        SelfhostQualifiedEnumImportErrorKind::AliasDuplicate: -1
        SelfhostQualifiedEnumImportErrorKind::AliasWildcard: -2
        SelfhostQualifiedEnumImportErrorKind::AliasMerge: -3
        SelfhostQualifiedEnumImportErrorKind::SourceNodeDuplicate: -4
        SelfhostQualifiedEnumImportErrorKind::SourceFileIdMismatch: -5
        SelfhostQualifiedEnumImportErrorKind::EdgeDuplicate: -6
        SelfhostQualifiedEnumImportErrorKind::TargetFileIdMismatch: -7
        SelfhostQualifiedEnumImportErrorKind::TargetFileDuplicate: -8
        SelfhostQualifiedEnumImportErrorKind::AliasSpanInvalid: -9
        SelfhostQualifiedEnumImportErrorKind::AliasMissing: -10
        SelfhostQualifiedEnumImportErrorKind::TargetNodeDuplicate: -11
        _: -99

fn importer %fn i32 str \mode:
    match mode:
        -1: "#import \"leaf\" as api\n#import \"leaf\" as api\napi::Choice\n"
        -2: "#import \"leaf\" as *\n"
        -3: "#import \"leaf\" as @merge\n"
        -10: "#import \"leaf\" as api\nbad::Choice\n"
        _: "#import \"leaf\" as api\napi::Choice\n"

fn reference %fn i32 SelfhostSourceSpan \mode:
    match mode:
        -2: source_span_new_unchecked 0 18 19
        -3: source_span_new_unchecked 0 18 24
        -9: source_span_new_unchecked 1 18 21
        -10: source_span_new_unchecked 0 22 25
        1: source_span_new_unchecked 0 22 25
        _: source_span_new_unchecked 0 18 21

fn graph_for %impure fn &SelfhostVirtualFileSystem impure fn i32 SelfhostModuleGraph \vfs\mode:
    let graph unwrap_ok selfhost_build_module_graph vfs "root"
    let span source_span_new_unchecked 0 0 21
    let duplicate SelfhostModuleGraphNode "root" 0 SelfhostModuleGraphNodeStatus::Done 1
    let child SelfhostModuleGraphNode "leaf" 1 SelfhostModuleGraphNodeStatus::Done 0
    match mode:
        -4: unwrap_ok selfhost_module_graph_push graph duplicate span
        -5: selfhost_module_graph_set_node graph 0 (SelfhostModuleGraphNode "root" 1 SelfhostModuleGraphNodeStatus::Done 1)
        -6: unwrap_ok selfhost_module_graph_push graph (SelfhostModuleGraphEdge "root" "other" span) span
        -7: selfhost_module_graph_set_node graph 1 (SelfhostModuleGraphNode "leaf" 0 SelfhostModuleGraphNodeStatus::Done 0)
        -11: unwrap_ok selfhost_module_graph_push graph child span
        _: graph

fn verify %impure fn &SelfhostModuleGraph impure fn &SelfhostVirtualFileSystem impure fn i32 i32 \graph\vfs\mode:
    let span reference mode
    let direct match selfhost_qualified_enum_import_target_node_index_from_reference graph vfs "root" span:
        Result::Err e: diagnostic e
        Result::Ok idx: idx
    let table_index match selfhost_qualified_enum_import_table_build graph vfs "root" span:
        Result::Err e: diagnostic e
        Result::Ok table:
            let idx selfhost_qualified_enum_import_table_target_node_index &table
            let lookup selfhost_qualified_enum_import_lookup &table (source_span_new_unchecked 0 27 33)
            selfhost_qualified_enum_import_table_free table
            match lookup:
                Result::Err e: diagnostic e
                Result::Ok origin:
                    if (and (eq idx origin.module_node_index) (eq origin.module_file_id 1)) idx -98
    if (eq direct table_index) direct -999

fn main %impure fn i32 i32 \mode:
    let source "pub enum Choice:\n    A\n"
    let base unwrap_ok selfhost_vfs_new
    let root unwrap_ok selfhost_vfs_add base "root" (importer mode)
    let original unwrap_ok selfhost_vfs_add root "leaf" source
    let graph graph_for &original mode
    let vfs if (eq mode -8) (unwrap_ok selfhost_vfs_add original "leaf" source) original
    let result verify &graph &vfs mode
    selfhost_module_graph_free graph
    selfhost_vfs_free vfs
    result
`;

let compiled: WebAssembly.Module | undefined;
function lookup(mode: number) {
    compiled ??= compile(source, allocatorFiles());
    return observe(compiled, mode).result;
}

test("別名の宣言位置と参照位置で同じ公開列挙型の定義元を取得する", () => {
    assert.equal(lookup(0), 1);
    assert.equal(lookup(1), 1);
});

test("別名、ファイル、ノード、辺の不整合を両方の経路で同じ理由により拒否する", () => {
    for (let mode = -1; mode >= -11; --mode) {
        assert.equal(lookup(mode), mode, `mode ${mode}`);
    }
});
