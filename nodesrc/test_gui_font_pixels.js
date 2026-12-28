#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const { createHash } = require("node:crypto");
const fs = require("node:fs");
const path = require("node:path");
const { loadCompilerFromCandidates } = require("./compiler_loader");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache");
const { candidateDistDirs } = require("./util_paths");

const root = path.resolve(__dirname, "..");
const file = "fonts/HackGenConsoleNF-Regular.ttf";
const font = fs.readFileSync(path.join(root, "web", "src", file));
const width = 80, height = 40, imageSize = width * height * 4;
const targets = ["core", "web", "native"];

// fontTools から得た輪郭を各標本点から直接たどって計算した、行優先の RGBA8888 列。
const reference = [
    "c9c6c4b14dd2fffabb9affb47529212bc2796157dae4c9f07ce733f1a1fa7ef5", // AあO
    "b5272a5d3352ae5ce0b194b22e658c543706ab13c1c041bbec949ff5393eba29", // A O
    "36cba329a660067cf19fe00ad71043946ae82ed4c72f94e52c38361f63fa2d12", // 上端と左端で切り取る
    "e5abe20ce07115243add932e2477601fe3684a05fc45f122f12818f1497fa8fd", // 空文字列
];
const sha256 = bytes => createHash("sha256").update(bytes).digest("hex");
function fnv1a32(bytes) {
    let hash = -2128831035;
    for (const b of bytes) hash = Math.imul(hash ^ b, 16777619);
    return hash;
}

// 試験専用に、確保した領域と ByteBuf の間で入力と結果をコピーする。
// 通常の標準ライブラリや、コンパイラの VFS キャッシュには追加しない。
const allocatorFixture = String.raw`
pub fn fixture_allocate %fn i32 i32 \size:
    alloc_raw size

pub fn fixture_release %fn i32 fn i32 unit \raw\size:
    dealloc_raw raw size
`;
const byteBufferFixture = String.raw`
pub fn fixture_read %fn i32 fn i32 ByteBuf \src\size:
    let region unwrap_ok io_bytebuf_alloc_region size
    let dst mem_ptr_addr io_bytebuf_region_ptr &region
    mem_copy dst src size
    io_bytebuf_finish_region region size

pub fn fixture_write %fn i32 fn i32 fn &ByteBuf i32 \dst\limit\buf:
    let size len buf
    if gt size limit:
        then: -50
        else:
            mem_copy dst mem_ptr_addr data_ptr buf size
            size
`;

function source(target) {
    const core = target === "core";
    const web = target === "web";
    const output = core ? font.length : imageSize;
    const effect = core ? "" : "impure ";
    const provider = core ? "" : `#import "platforms/gui/${target}/font_resource_provider" as *`;
    const surface = web ? '#import "platforms/gui/web/surface" as *' : "";
    const publish = web ? String.raw`
                    let surface unwrap_ok gui_web_video_memory_create_surface ${width} ${height} 2
                    let frame unwrap_ok gui_web_video_memory_acquire_write_frame &surface
                    unwrap_ok gui_web_video_memory_write_frame_bytes &surface frame 0 data_ptr &bytes len &bytes
                    unwrap_ok gui_web_video_memory_publish_full &surface frame
                    unwrap_ok gui_web_video_memory_close_surface &surface` : "";
    const read = core ? String.raw`
                    let bytes fixture_read slot ${font.length}
                    match gui_font_resource_validate_request_bytes_hash &request &bytes:
                        Result::Err cause:
                            free bytes
                            provider_error cause
                        Result::Ok _:
                            render gui_font_resource_bytes_new request GuiFontResourceSource::EmbeddedBlob bytes slot mode` : String.raw`
                    match gui_${target}_font_resource_request_bytes &request:
                        Result::Err cause: provider_error cause
                        Result::Ok resource: render resource slot mode`;
    return String.raw`#entry main
#target core
#indent 4
#import "alloc/gui/font/registered_face" as *
#import "alloc/gui/font/resource" as *
#import "alloc/gui/font/raster" as *
#import "alloc/gui/font/sfnt" as *
#import "alloc/io/bytebuf" as *
#import "core/gui/color" as *
#import "core/math" as *
#import "core/cast" as *
#import "core/mem/allocator" as allocator
#import "core/result" as *
#import "core/option" as *
${provider}
${surface}

fn provider_error %fn GuiFontResourceProviderErrorKind i32 \cause:
    match cause:
        GuiFontResourceProviderErrorKind::HashMismatch: -1
        GuiFontResourceProviderErrorKind::BackendFailure: -9
        _: -10

fn style %fn i32 GuiFontRasterStyle \mode:
    let fg rgba8888_new %u8 cast 243 %u8 cast 123 %u8 cast 29 %u8 cast 219
    let bg rgba8888_new %u8 cast 5 %u8 cast 15 %u8 cast 44 %u8 cast 255
    let width if eq mode 4 0 ${width}
    let left if eq mode 2 -7 4
    let baseline if eq mode 2 17 31
    GuiFontRasterStyle width ${height} left baseline 28 fg bg

fn text %fn i32 str \mode:
    if eq mode 1:
        then: "A O"
        else:
            if eq mode 3:
                then: ""
                else:
                    if eq mode 5:
                        then: "A${String.fromCodePoint(0x0378)}"
                        else: if eq mode 9 "A${String.fromCodePoint(0x10ffff)}" "AあO"

fn render %${effect}fn GuiFontResourceBytes ${effect}fn i32 ${effect}fn i32 i32 \font\slot\mode:
    let request unwrap_ok gui_font_registered_face_request_from_raw 1 1
    match gui_font_registered_face_register_bytes request font:
        Result::Err e:
            gui_font_registered_face_error_free e
            -2
        Result::Ok face:
            let settings style mode
            let pixels rasterize &face text mode &settings
            gui_font_registered_face_free face
            match pixels:
                Result::Err e:
                    match e:
                        GuiFontRasterError::InvalidStyle: -3
                        GuiFontRasterError::Font error:
                            match gui_sfnt_parse_error_kind &error:
                                GuiSfntParseErrorKind::MissingGlyphMapping: -4
                                GuiSfntParseErrorKind::UnsupportedGlyphOutlineFormat: -5
                                GuiSfntParseErrorKind::UnsupportedCmapEncoding: -8
                                _: -6
                        _: -7
                Result::Ok bytes:${publish}
                    let count fixture_write slot ${output} &bytes
                    free bytes
                    count

fn main %${effect}fn i32 ${effect}fn i32 i32 \slot\mode:
    if eq slot 0:
        then: allocator::fixture_allocate ${output}
        else:
            if lt slot 0:
                then:
                    allocator::fixture_release sub 0 slot ${output}
                    0
                else:
                    let path unwrap_ok gui_font_resource_path_result "${file}"
                    let hash gui_resource_hash ${fnv1a32(font)}
                    let expected if eq mode 6 Option::None Option::Some hash
                    let request unwrap_ok gui_font_resource_request path Option::None expected GuiFontDecodePolicy::SfntOnly${read}
`;
}

// 配布フォントの字形のうち、空でない輪郭の種別を複合に変える。
// このモードだけは整合性の照合を要求せず、描画器が未対応の形式を拒否することを確かめる。
function compositeFont() {
    const bytes = Buffer.from(font);
    const tables = new Map();
    for (let i = 0; i < bytes.readUInt16BE(4); i++) {
        const p = 12 + i * 16;
        tables.set(bytes.toString("ascii", p, p + 4), bytes.readUInt32BE(p + 8));
    }
    const long = bytes.readInt16BE(tables.get("head") + 50);
    const loca = tables.get("loca"), glyf = tables.get("glyf");
    const offset = i => long ? bytes.readUInt32BE(loca + i * 4) : 2 * bytes.readUInt16BE(loca + i * 2);
    for (let i = 0; i < bytes.readUInt16BE(tables.get("maxp") + 4); i++) {
        if (offset(i + 1) > offset(i)) bytes.writeInt16BE(-1, glyf + offset(i));
    }
    return bytes;
}

function render(module, target, mode, bytes) {
    let memory, published;
    const calls = [];
    function input(ptr, len, policy) {
        assert.equal(Buffer.from(memory.buffer, ptr, len).toString("utf8"), file);
        assert.equal(policy, 1);
    }
    function copy(ptr, len) {
        assert.equal(len, bytes.length);
        new Uint8Array(memory.buffer, ptr, len).set(bytes);
        calls.push("read");
    }
    const web = {
        font_resource_byte_len(p, n, policy) {
            input(p, n, policy);
            calls.push("length");
            return bytes.length;
        },
        font_resource_read_bytes(p, n, policy, dst, len) {
            input(p, n, policy);
            copy(dst, len);
            return mode === 8 ? -99 : 0;
        },
        video_memory_create_surface(w, h, slots) {
            assert.deepEqual([w, h, slots], [width, height, 2]);
            calls.push("surface");
            return 3;
        },
        video_memory_acquire_write_slot(id) {
            assert.equal(id, 3);
            calls.push("acquire");
            return 9;
        },
        video_memory_write_slot_bytes(id, frame, offset, p, n) {
            assert.deepEqual([id, frame, offset, n], [3, 9, 0, imageSize]);
            published = Buffer.from(new Uint8Array(memory.buffer, p, n));
            calls.push("write");
            return 0;
        },
        video_memory_publish_slot(...args) {
            assert.deepEqual(args, [3, 9, 1, 0, 0, 0, 0]);
            calls.push("publish");
            return 0;
        },
        video_memory_close_surface(id) {
            assert.equal(id, 3);
            calls.push("close");
            return 0;
        },
    };
    const native = {
        font_resource_open(p, n, policy) {
            input(p, n, policy);
            calls.push("open");
            return 11;
        },
        font_resource_byte_len(id) {
            assert.equal(id, 11);
            calls.push("length");
            return bytes.length;
        },
        font_resource_read_bytes(id, dst, len) {
            assert.equal(id, 11);
            copy(dst, len);
            return mode === 8 ? len - 1 : len;
        },
        font_resource_close(id) {
            assert.equal(id, 11);
            calls.push("close");
            return 0;
        },
    };
    const imports = target === "core" ? {} : { ["nepl_gui_" + target]: target === "native" ? native : web };
    if (target === "core") assert.deepEqual(WebAssembly.Module.imports(module), []);
    for (const item of WebAssembly.Module.imports(module)) {
        assert.equal(item.kind, "function");
        const group = imports[item.module];
        assert.ok(group, item.module);
        group[item.name] ??= () => assert.fail(`unexpected import ${item.module}.${item.name}`);
    }
    const instance = new WebAssembly.Instance(module, imports);
    const { main } = instance.exports;
    memory = instance.exports.memory;
    const slot = main(0, mode);
    assert.ok(slot > 0);
    try {
        if (target === "core") new Uint8Array(memory.buffer, slot, bytes.length).set(bytes);
        const status = main(slot, mode);
        const expected = [imageSize, imageSize, imageSize, imageSize, -3, -4, -5, -1, -9, -8][mode];
        assert.equal(status, expected, `${target} mode ${mode}`);
        const expectedCalls = target === "core" ? [] : target === "web"
            ? ["length", "read"] : ["open", "length", "read", "close"];
        if (target === "web" && mode < reference.length) {
            expectedCalls.push("surface", "acquire", "write", "publish", "close");
        }
        assert.deepEqual(calls, expectedCalls);
        if (status < 0) return;
        const pixels = Buffer.from(new Uint8Array(memory.buffer, slot, status));
        assert.equal(sha256(pixels), reference[mode]);
        if (target === "web") assert.deepEqual(published, pixels);
        return pixels;
    } finally {
        assert.equal(main(-slot, mode), 0);
    }
}

function check(modules) {
    const composite = compositeFont();
    const corrupted = Buffer.from(font);
    corrupted[corrupted.length - 1] ^= 1;
    let compared = 0, cases = 0;
    for (let mode = 0; mode <= 9; mode++) {
        const bytes = mode === 6 ? composite : mode === 7 ? corrupted : font;
        let expected;
        for (const target of targets) {
            if (mode === 8 && target === "core") continue;
            const pixels = render(modules[target], target, mode, bytes);
            cases++;
            if (!pixels) continue;
            if (target === "core") expected = pixels;
            else {
                assert.deepEqual(pixels, expected);
                compared += pixels.length;
            }
        }
    }
    assert.equal(compared, imageSize * reference.length * 2);
    return { ok: true, cases, compared };
}

async function run() {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const stdlib = { ...loadStdlibVfsFromFs(path.join(root, "stdlib")) };
    stdlib["/stdlib/core/mem/allocator.nepl"] += allocatorFixture;
    stdlib["/stdlib/alloc/io/bytebuf.nepl"] += byteBufferFixture;
    const session = new api.CompilerSession();
    const modules = {};
    try {
        for (const target of targets) {
            modules[target] = new WebAssembly.Module(session.compile_source_with_vfs_stdlib_and_profile_test_mode(
                `/virtual/${target}.nepl`, source(target), {}, stdlib, "release", false,
            ));
        }
    } finally {
        session.free();
    }
    return check(modules);
}

if (require.main === module) {
    run().then(result => console.log(JSON.stringify(result))).catch(error => {
        console.error(error.stack || error);
        process.exitCode = 1;
    });
}
module.exports = { run };
