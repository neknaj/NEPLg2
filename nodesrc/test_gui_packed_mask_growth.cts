#!/usr/bin/env node
// 容量 0 からの追加と、追加時の領域確保に失敗した場合の回収を検査する。
const path: typeof import("node:path") = require("node:path");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#entry main
#target core
#indent 4
#import "alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour" as stroke with tests
fn main %impure fn i32 i32 \mode:
    match mode:
        0:
            if stroke::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_test_alpha_growth false 1 0
        1:
            if stroke::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_test_alpha_growth true 1 0
        2:
            if stroke::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_table_test_push_retry false 1 0
        3:
            if stroke::gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_table_test_push_retry true 1 0
        _:
            0
`;

test("マスクと登録表の拡張に失敗した際の所有権を検査する", () => {
    const root = path.resolve(__dirname, "..", "stdlib");
    const module = compile(source, { ...loadStdlibVfsFromFs(root), ...allocatorFiles() }, true);
    for (const mode of [0, 2]) {
        // 最後の確保は、構築した値を空の Vec に追加するための領域である。
        const success = observe(module, mode);
        assert.equal(success.result, 1);
        assert.equal(success.live.size, 0);
        const index = success.requests.length;
        assert.ok(index > 0);
        const failed = observe(module, mode + 1, index);
        assert.equal(failed.result, 1);
        assert.equal(failed.live.size, 0);
        assert.deepEqual(failed.requests.slice(0, index), success.requests);
        // 登録表で回収した予約は新しい表に登録するため、再試行で 1 回確保する。
        assert.equal(failed.requests.length, index + (mode === 2 ? 1 : 0));
    }
});
