#!/usr/bin/env node
// VFS の構築境界と、ファイル ID が不整合の場合の構文解析の診断を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const files: Record<string, string> = loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib"));
const vfs = "/stdlib/neplg2/core/module/vfs.nepl";
const entry = String.raw`#target core
#entry main
#import "core/result" as *
#import "neplg2/core/module/vfs" as *
`;

test("VFS の外部から登録済みファイルの配列を直接指定すると構築を拒否する", () => {
    const source = entry + String.raw`#import "alloc/collections/vec" as v
fn main %impure fn void i32 \void:
    let files %Vec SelfhostVirtualFile v::vec_empty
    let vfs SelfhostVirtualFileSystem files
    selfhost_vfs_free vfs
    0
`;
    assert.throws(() => compile(source, files), /type\.owner_aggregate\.constructor_restricted/);
});

test("ファイル ID と登録順が一致しない場合は match の構文解析を開始する前に報告する", () => {
    // 試験用の仮想モジュール内でのみ、登録順と異なる ID を持つ入力を構築する。
    assert.ok(files[vfs]);
    const fixture = files[vfs] + String.raw`
pub fn inconsistent_file_id %impure fn void SelfhostVirtualFileSystem \void:
    let files %Vec SelfhostVirtualFile v::vec_empty
    let file SelfhostVirtualFile 7 "main.nepl" "fn f %fn void i32 \\void:\n    0\n"
    SelfhostVirtualFileSystem unwrap_ok v::push files file
`;
    const source = entry + String.raw`#import "neplg2/core/syntax/parser/match_context" as *
fn main %impure fn void i32 \void:
    let vfs inconsistent_file_id
    let status match selfhost_match_context_from_vfs &vfs "main.nepl" 0 0:
        Result::Ok context:
            selfhost_match_context_free context
            1
        Result::Err e:
            match e:
                SelfhostMatchContextErrorKind::FileIdOrdinalMismatch: 0
                _: 2
    selfhost_vfs_free vfs
    status
`;
    const mod = compile(source, { ...files, [vfs]: fixture });
    const { main } = new WebAssembly.Instance(mod).exports;
    assert.equal((main as () => number)(), 0);
});
