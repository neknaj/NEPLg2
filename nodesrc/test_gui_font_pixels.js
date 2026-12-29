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

// 字送りの計算を描画器から独立させるため、各字の原点を画素単位で指定する。
// 同梱書体は 1 em が 1024 単位で、和文の送り幅は 1080、英数字は 540 である。
// 左端 48、列幅 16 の第 1 列で両者の中央を x = 56 にそろえる。
const matrix = [
    ["A", 51.78125, 15], ["1", 51.78125, 31],
    ["あ", 31.5625, 15], ["O", 35.78125, 31],
];
// 横書きは改行のたびに x = 48 に戻る。英数字は 8.4375 px、和文は 16.875 px 進む。
// 送り幅を丸めずに加算した第 2 行の長さは 25.3125 px になる。
const rows = [
    ["A", 48, 15], ["1", 56.4375, 15],
    ["あ", 48, 31], ["O", 64.875, 31],
];
const directed = [
    { text: "AあO", direction: "HorizontalLtr", digest: reference[0], size: [60, 28] },
    { text: "あ", glyphs: [["あ", 47.5625, 15]] },
    ...["\n", "\r\n", "\r"].flatMap(separator => [
        { text: `A1${separator}あO`, glyphs: matrix, size: [32, 32] },
        { text: `A1${separator}あO`, direction: "HorizontalLtr", glyphs: rows, size: [26, 32] },
    ]),
    // 最長行が先頭にあり、空行と末尾の改行が続く。第 3 行は画像の下端で切り取る。
    { text: "あO\r\n\rA\n", direction: "HorizontalLtr", size: [26, 64], glyphs: [
        ["あ", 48, 15], ["O", 64.875, 15], ["A", 48, 47],
    ] },
    { text: "\r\nA", direction: "HorizontalLtr", glyphs: [["A", 48, 31]], size: [9, 32] },
    { text: "\n\r\n", direction: "HorizontalLtr", digest: reference[3], size: [0, 48] },
    { text: "\n\r\n", digest: reference[3], size: [48, 0] },
    { text: "、。\n「」", glyphs: [
        ["\uFE11", 47.5625, 15], ["\uFE12", 47.5625, 31],
        ["\uFE41", 31.5625, 15], ["\uFE42", 31.5625, 31],
    ] },
    // hhea の上下の中点 364 と送り幅の中央 540 を中心とする時計回りの回転。
    { text: "ー", glyphs: [["ー", 50.3125, 0.875, true]] },
    { text: "\n\nA", glyphs: [["A", 19.78125, 15]], size: [48, 16] },
    // U+3000 の可視化用の輪郭は描画しない。横書きは hmtx、縦書きは 1 em 進む。
    { text: " A", direction: "HorizontalLtr", glyphs: [["A", 56.4375, 15]], size: [17, 16] },
    { text: "\u3000A", direction: "HorizontalLtr", glyphs: [["A", 64.875, 15]], size: [26, 16] },
    { text: " A", glyphs: [["A", 51.78125, 31]], size: [16, 32] },
    { text: "\u3000A", glyphs: [["A", 51.78125, 31]], size: [16, 32] },
    { text: " \u3000", direction: "HorizontalLtr", digest: reference[3], size: [26, 16] },
    { text: " \u3000", digest: reference[3], size: [16, 32] },
    { text: "", digest: reference[3] },
    { text: "あ", direction: "HorizontalRtl", error: -11 },
    { text: "あ", direction: "VerticalLr", error: -11 },
];
const legacyStatus = [imageSize, imageSize, imageSize, imageSize, -3, -4, -5, -1, -9, -8];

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
    const runs = directed.map(({ text, direction = "VerticalRl" }, i) =>
        `        ${legacyStatus.length + i}: GuiFontRasterText ${JSON.stringify(text)} GuiWritingMode::${direction}`
    ).join("\n");
    const sizes = directed.flatMap(({ size }, i) => size ? [
        `                ${legacyStatus.length + i}: and eq w %i64 cast ${size[0]} eq h %i64 cast ${size[1]}`,
    ] : []).join("\n");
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
#import "alloc/gui/font/measure" as *
#import "alloc/gui/font/sfnt" as *
#import "alloc/io/bytebuf" as *
#import "core/field" as field
#import "core/gui/color" as *
#import "core/gui/font" as { GuiWritingMode }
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
    if gt mode ${legacyStatus.length}:
        then: GuiFontRasterStyle width ${height} 48 15 16 fg bg
        else: GuiFontRasterStyle width ${height} left baseline 28 fg bg

fn run_text %fn i32 GuiFontRasterText \mode:
    match mode:
${runs}
        _: GuiFontRasterText "" GuiWritingMode::HorizontalLtr

fn measured %fn &GuiFontRegisteredFace fn i32 fn &GuiFontRasterStyle bool \face\mode\settings:
    let run run_text mode
    match measure face &run *field::get_ref settings "em":
        Result::Err _: false
        Result::Ok extent:
            let w *field::get_ref &extent "width"
            let h *field::get_ref &extent "height"
            match mode:
${sizes}
                _: true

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
            let size_ok if lt mode ${legacyStatus.length} true measured &face mode &settings
            let pixels if lt mode ${legacyStatus.length}:
                then: rasterize &face text mode &settings
                else: rasterize &face run_text mode &settings
            gui_font_registered_face_free face
            match pixels:
                Result::Err e:
                    match e:
                        GuiFontRasterError::InvalidStyle: -3
                        GuiFontRasterError::UnsupportedWritingMode: -11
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
                    if size_ok count -12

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

const tables = new Map();
for (let i = 0; i < font.readUInt16BE(4); i++) {
    const p = 12 + i * 16;
    tables.set(font.toString("ascii", p, p + 4), font.readUInt32BE(p + 8));
}

function glyphOffset(i) {
    const loca = tables.get("loca");
    const long = font.readInt16BE(tables.get("head") + 50);
    const delta = long ? font.readUInt32BE(loca + i * 4) : 2 * font.readUInt16BE(loca + i * 2);
    return tables.get("glyf") + delta;
}

// 試験に使う配布フォントの cmap 形式 12 から、期待する文字の字形を引く。
function glyphId(character) {
    const cmap = tables.get("cmap"), code = character.codePointAt(0);
    for (let i = 0; i < font.readUInt16BE(cmap + 2); i++) {
        const sub = cmap + font.readUInt32BE(cmap + 8 + i * 8);
        if (font.readUInt16BE(sub) !== 12) continue;
        for (let j = 0; j < font.readUInt32BE(sub + 12); j++) {
            const group = sub + 16 + j * 12;
            const start = font.readUInt32BE(group);
            if (code >= start && code <= font.readUInt32BE(group + 4)) {
                return font.readUInt32BE(group + 8) + code - start;
            }
        }
    }
    assert.fail("配布フォントに字形がない " + character);
}

// glyf の単純グリフを輪郭ごとの点列に展開する。座標は x、y の順に差分で格納されている。
function contours(character) {
    const start = glyphOffset(glyphId(character));
    const count = font.readInt16BE(start);
    assert.ok(count > 0, character);
    const ends = Array.from({ length: count }, (_, i) => font.readUInt16BE(start + 10 + i * 2));
    let p = start + 10 + count * 2;
    p += 2 + font.readUInt16BE(p);
    const flags = [];
    while (flags.length <= ends.at(-1)) {
        const flag = font[p++];
        const repeat = flag & 8 ? font[p++] : 0;
        for (let i = 0; i <= repeat; i++) flags.push(flag);
    }
    assert.equal(flags.length, ends.at(-1) + 1);
    function axis(short, same) {
        let value = 0;
        return flags.map(flag => {
            if (flag & short) value += (flag & same ? 1 : -1) * font[p++];
            else if (!(flag & same)) {
                value += font.readInt16BE(p);
                p += 2;
            }
            return value;
        });
    }
    const x = axis(2, 16), y = axis(4, 32);
    const points = flags.map((flag, i) => ({ x: x[i], y: y[i], on: (flag & 1) !== 0 }));
    return ends.map((end, i) => points.slice(i ? ends[i - 1] + 1 : 0, end + 1));
}

// 制御点間の中点を補って閉じた輪郭を作る。曲線の 8 分割とフォント座標の精度は
// 描画の契約にそろえ、各標本点では走査線の状態を使わず全ての辺を直接調べる。
function glyphEdges([character, left, baseline, clockwise], em) {
    const units = font.readUInt16BE(tables.get("head") + 18);
    assert.equal(units, 1024);
    const scale = value => Math.trunc(value * 4 * em) / (4 * units);
    function pixel({ x, y }) {
        return clockwise ? [left + scale(y), baseline + scale(x)] : [left + scale(x), baseline - scale(y)];
    }
    const edges = [];
    for (const contour of contours(character)) {
        const points = [];
        for (let i = 0; i < contour.length; i++) {
            const a = contour[i], b = contour[(i + 1) % contour.length];
            points.push(a);
            if (!a.on && !b.on) points.push({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, on: true });
        }
        for (let i = 0; i < points.length; i++) {
            const a = points[i], b = points[(i + 1) % points.length], c = points[(i + 2) % points.length];
            if (!a.on) continue;
            let from = pixel(a);
            if (b.on) edges.push([...from, ...pixel(b)]);
            else for (let k = 1; k <= 8; k++) {
                const t = k / 8, s = 1 - t;
                const at = axis => s * s * a[axis] + 2 * t * s * b[axis] + t * t * c[axis];
                const to = pixel({ x: at("x"), y: at("y") });
                edges.push([...from, ...to]);
                from = to;
            }
        }
    }
    return edges;
}

function expectedPixels(glyphs, em = 16) {
    const outlines = glyphs.map(glyph => glyphEdges(glyph, em));
    const pixels = Buffer.alloc(imageSize);
    const foreground = [243, 123, 29], background = [5, 15, 44];
    function inside(edges, x, y) {
        let hits = 0;
        for (const [ax, ay, bx, by] of edges) {
            if ((ay > y) === (by > y)) continue;
            if (x < ax + (bx - ax) * (y - ay) / (by - ay)) hits++;
        }
        return hits % 2 === 1;
    }
    for (let y = 0; y < height; y++) {
        for (let x = 0; x < width; x++) {
            let count = 0;
            for (const dx of [0.25, 0.75]) for (const dy of [0.25, 0.75]) {
                if (outlines.some(edges => inside(edges, x + dx, y + dy))) count++;
            }
            const alpha = Math.floor(219 * count / 4);
            const p = (y * width + x) * 4;
            for (let i = 0; i < 3; i++) {
                pixels[p + i] = Math.floor((foreground[i] * alpha + background[i] * (255 - alpha)) / 255);
            }
            pixels[p + 3] = 255;
        }
    }
    return pixels;
}

// 配布フォントの字形のうち、空でない輪郭の種別を複合に変える。
// このモードだけは整合性の照合を要求せず、描画器が未対応の形式を拒否することを確かめる。
function compositeFont() {
    const bytes = Buffer.from(font);
    for (let i = 0; i < bytes.readUInt16BE(tables.get("maxp") + 4); i++) {
        if (glyphOffset(i + 1) > glyphOffset(i)) bytes.writeInt16BE(-1, glyphOffset(i));
    }
    return bytes;
}

function render(module, target, mode, bytes, expectedImage) {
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
        const test = directed[mode - legacyStatus.length];
        const expected = legacyStatus[mode] ?? test.error ?? imageSize;
        assert.equal(status, expected, `${target} mode ${mode}`);
        const expectedCalls = target === "core" ? [] : target === "web"
            ? ["length", "read"] : ["open", "length", "read", "close"];
        if (target === "web" && expected === imageSize) {
            expectedCalls.push("surface", "acquire", "write", "publish", "close");
        }
        assert.deepEqual(calls, expectedCalls);
        if (status < 0) return;
        const pixels = Buffer.from(new Uint8Array(memory.buffer, slot, status));
        if (expectedImage) {
            const first = pixels.findIndex((value, i) => value !== expectedImage[i]);
            const pixel = Math.floor(first / 4);
            assert.equal(first, -1, [
                target, JSON.stringify(test.text), "x", pixel % width, "y", Math.floor(pixel / width),
                "RGBA"[first % 4], "expected", expectedImage[first], "got", pixels[first],
            ].join(" "));
        } else {
            assert.equal(sha256(pixels), reference[mode] ?? test.digest);
        }
        if (target === "web") assert.deepEqual(published, pixels);
        return pixels;
    } finally {
        assert.equal(main(-slot, mode), 0);
    }
}

function check(modules) {
    // 独立した輪郭の展開と合成を、既知の横書き画像でも検証する。
    const horizontal = [["A", 4, 31], ["あ", 18.765625, 31], ["O", 48.296875, 31]];
    assert.equal(sha256(expectedPixels(horizontal, 28)), reference[0]);
    const composite = compositeFont();
    const corrupted = Buffer.from(font);
    corrupted[corrupted.length - 1] ^= 1;
    let compared = 0, cases = 0;
    const expectedImages = new Map();
    for (let mode = 0; mode < legacyStatus.length + directed.length; mode++) {
        const bytes = mode === 6 ? composite : mode === 7 ? corrupted : font;
        const glyphs = directed[mode - legacyStatus.length]?.glyphs;
        if (glyphs && !expectedImages.has(glyphs)) expectedImages.set(glyphs, expectedPixels(glyphs));
        let expected;
        for (const target of targets) {
            if (mode === 8 && target === "core") continue;
            const pixels = render(modules[target], target, mode, bytes, expectedImages.get(glyphs));
            cases++;
            if (!pixels) continue;
            if (target === "core") expected = pixels;
            else {
                assert.deepEqual(pixels, expected);
                compared += pixels.length;
            }
        }
    }
    const images = reference.length + directed.filter(test => !test.error).length;
    assert.equal(cases, (legacyStatus.length + directed.length) * targets.length - 1);
    assert.equal(compared, imageSize * images * (targets.length - 1));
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
