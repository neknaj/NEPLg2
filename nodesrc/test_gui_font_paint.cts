// 同梱の書体で、ラベルを合成した画素面と基準線を直接指定した画像を比較する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const file = "fonts/HackGenConsoleNF-Regular.ttf";
const missingGlyph = "\u0378";
const source = String.raw`#entry main
#target core
#indent 4
#no_prelude
#import "alloc/gui/font/paint" as *
#import "alloc/gui/font/raster" as { GuiFontRasterText, GuiFontRasterStyle, rasterize }
#import "alloc/gui/font/registered_face" as *
#import "alloc/gui/font/resource" as *
#import "alloc/gui/render2d/software_surface" as *
#import "alloc/io/bytebuf" as *
#import "core/cast" as *
#import "core/gui/color" as *
#import "core/gui/error" as { GuiError }
#import "core/gui/font" as *
#import "core/gui/geometry" as { gui_point_new, gui_rect_new }
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "platforms/gui/web/font_resource_provider" as *

fn foreground %fn void Rgba8888 \void:
    //: 1 標本の alpha は 32 である。8 ビットに丸めた 63 に再度乗じると 31 になる。
    rgba8888_new %u8 cast 243 %u8 cast 123 %u8 cast 29 %u8 cast 128

fn background %fn void Rgba8888 \void:
    rgba8888_new %u8 cast 5 %u8 cast 15 %u8 cast 44 %u8 cast 255

//: 同梱書体では 1 em を 28 画素とすると、AあO の送り幅を切り上げた値は 60 画素である。
//: 縦書きの各列には 16 画素角の文字を 2 文字ずつ置く。
fn sample %fn i32 Label \index:
    let horizontal GuiWritingMode::HorizontalLtr
    let vertical GuiWritingMode::VerticalRl
    match index:
        0: Label gui_point_new 4 7 "AあO" 28 TextAlign::Left horizontal foreground
        1: Label gui_point_new 34 7 "AあO" 28 TextAlign::Center horizontal foreground
        2: Label gui_point_new 64 7 "AあO" 28 TextAlign::Right horizontal foreground
        3: Label gui_point_new -7 -7 "AあO" 28 TextAlign::Left horizontal foreground
        4: Label gui_point_new 48 1 "A1\r\nあO" 16 TextAlign::Left vertical foreground
        5: Label gui_point_new 48 17 "A1\r\nあO" 16 TextAlign::Center vertical foreground
        6: Label gui_point_new 48 33 "A1\r\nあO" 16 TextAlign::Right vertical foreground
        7: Label gui_point_new 48 1 "A1\r\nあO" 16 TextAlign::Left horizontal foreground
        8: Label gui_point_new 0 0 "" 28 TextAlign::Center horizontal foreground
        9: Label gui_point_new 2147483647 -2147483648 "A" 28 TextAlign::Right horizontal foreground
        10: Label gui_point_new 0 0 "A" 0 TextAlign::Left horizontal foreground
        11: Label gui_point_new 0 0 "A" 28 TextAlign::Left GuiWritingMode::HorizontalRtl foreground
        _: Label gui_point_new 0 0 "A${missingGlyph}" 16 TextAlign::Left vertical foreground

//: em が 28 なら上端から基準線までの距離は 24 画素、16 なら 14 画素である。
//: 表示面と同じ大きさの画像を作成し、ラベルの配置と切り取りを独立に検査する。
fn matches %fn &GuiFontRegisteredFace fn &ByteBuf fn i32 bool \face\actual\index:
    let horizontal GuiWritingMode::HorizontalLtr
    let settings if eq index 3:
        then: GuiFontRasterStyle 80 40 -7 17 28 foreground background
        else:
            if lt index 3:
                then: GuiFontRasterStyle 80 40 4 31 28 foreground background
                else: GuiFontRasterStyle 80 40 48 15 16 foreground background
    let run if lt index 4:
        then: GuiFontRasterText "AあO" horizontal
        else:
            if lt index 8:
                then: GuiFontRasterText "A1\r\nあO" if eq index 7 horizontal GuiWritingMode::VerticalRl
                else: GuiFontRasterText "" horizontal
    match rasterize face run &settings:
        Result::Err _: false
        Result::Ok expected:
            let same eq actual &expected
            free expected
            same

fn check %fn &GuiFontRegisteredFace fn i32 i32 \face\index:
    match gui_rgba8888_software_surface_create 80 40:
        Result::Err _: -2
        Result::Ok surface:
            match fill surface gui_rect_new 0 0 80 40 background:
                Result::Err _: -3
                Result::Ok initialized:
                    match draw initialized face sample index:
                        Result::Err e:
                            match e:
                                GuiError::ResourceExhausted: -4
                                GuiError::InvalidGeometry: if eq index 10 0 -5
                                GuiError::Unsupported: if or eq index 11 eq index 12 0 -6
                                _: -7
                        Result::Ok painted:
                            let pixels finish painted
                            let valid if lt index 10 matches face &pixels index false
                            free pixels
                            if valid 0 add index 1

fn inspect %fn &GuiFontRegisteredFace fn i32 i32 \face\count:
    let mut i 0
    let mut status 0
    while and lt i count eq status 0:
        do:
            set status check face i
            set i add i 1
    status

fn main %impure fn i32 i32 \count:
    let path unwrap_ok gui_font_resource_path_result "${file}"
    let request unwrap_ok gui_font_resource_request path Option::None Option::None GuiFontDecodePolicy::SfntOnly
    match gui_web_font_resource_request_bytes &request:
        Result::Err _: -8
        Result::Ok bytes:
            let registration unwrap_ok gui_font_registered_face_request_from_raw 1 1
            match gui_font_registered_face_register_bytes registration bytes:
                Result::Err e:
                    gui_font_registered_face_error_free e
                    -9
                Result::Ok face:
                    let status inspect &face count
                    gui_font_registered_face_free face
                    status
`;

test("文字の配置、白マスクの合成と画素面の所有権", () => {
    const font = fs.readFileSync(path.join(__dirname, "../web/src", file));
    const module = compile(source, allocatorFiles());
    let memory: WebAssembly.Memory;
    function run(count: number, failAt = 0) {
        return observe(module, count, failAt, {
            nepl_gui_web: {
                font_resource_byte_len(ptr: number, size: number, policy: number) {
                    assert.equal(Buffer.from(memory.buffer, ptr, size).toString("utf8"), file);
                    assert.equal(policy, 1);
                    return font.length;
                },
                font_resource_read_bytes(_ptr: number, _size: number, _policy: number, dst: number, len: number) {
                    assert.equal(len, font.length);
                    new Uint8Array(memory.buffer, dst, len).set(font);
                    return 0;
                },
            },
        }, attached => { memory = attached; });
    }

    const all = run(13);
    assert.equal(all.result, 0);
    assert.equal(all.live.size, 0);
    // 先頭 3 件のマスクは同じ幅と高さである。半角分の余白を含み、画面外を除く。
    const maskBytes = 78 * 40 * 4;
    assert.equal(all.requests.filter(n => n === maskBytes).length, 3);
    // 縦書きで 2 字目が書体にない場合も、既に確保したマスクと画素面を解放する。
    assert.ok(all.requests.includes(24 * 40 * 4));
    const exhausted = run(1, all.requests.indexOf(maskBytes) + 1);
    assert.equal(exhausted.result, -4);
    assert.equal(exhausted.live.size, 0);
});
