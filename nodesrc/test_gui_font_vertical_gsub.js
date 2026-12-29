#!/usr/bin/env node
"use strict";

// 置換順、言語の選択とエラー位置を、配布書体の内容に依存しない最小の SFNT で検査する。
const assert = require("node:assert/strict");
const { verifyChild, runGuiTest } = require("./gui_test_runtime");

const source = String.raw`#entry main
#target core
#indent 4
#no_prelude
#import "alloc/gui/font/sfnt/metadata" as *
#import "alloc/gui/font/sfnt/gsub" as *
#import "alloc/gui/font/sfnt/hmtx" as *
#import "alloc/gui/font/selection" as *
#import "alloc/io/bytebuf" as *
#import "core/option" as *
#import "core/result" as *
#import "core/gui/font" as *
#import "core/field" as field
#import "core/mem" as *
#import "core/math" as *

#extern "fixture" "byte" fn input_byte %impure fn i32 i32
#extern "fixture" "arg" fn input_arg %impure fn i32 impure fn i32 i32
#extern "fixture" "emit" fn emit %impure fn i32 impure fn i32 i32

fn failure_code %fn GuiSfntParseError i32 \cause:
    let pos gui_sfnt_parse_error_offset &cause
    match gui_sfnt_parse_error_kind &cause:
        GuiSfntParseErrorKind::UnsupportedGsubFeature: sub -100000000 pos
        GuiSfntParseErrorKind::MalformedGsubRecord: sub -1 pos
        _: sub -200000000 pos

fn evaluate %fn &ByteBuf fn &GuiSfntMetadata fn i32 fn i32 fn i32 fn i32 i32 \bytes\meta\operation\code\script\language:
    let selected if eq operation 3 Result::Ok none vertical_feature bytes meta script language
    if eq operation 1:
        then:
            match selected:
                Result::Err e: failure_code e
                Result::Ok feature:
                    match feature:
                        Option::None: -300000000
                        Option::Some plan:
                            let base unwrap_ok gui_glyph_id_result code
                            match vertical_glyph bytes &plan base:
                                Result::Err e: failure_code e
                                Result::Ok replacement:
                                    match replacement:
                                        Option::None: 0
                                        Option::Some glyph: gui_glyph_id_raw &glyph
        else:
            let vertical eq operation 2
            let request if and vertical vertical_candidate code selected Result::Ok none
            match select_glyph bytes meta code vertical request:
                Result::Err e: failure_code e
                Result::Ok value:
                    let metric *field::get_ref &value "metric"
                    let glyph gui_sfnt_horizontal_metric_glyph &metric
                    let placement match field::get value "placement":
                        GlyphPlacement::Horizontal: 0
                        GlyphPlacement::Upright: 1
                        GlyphPlacement::Clockwise: 2
                        GlyphPlacement::UpperRight: 3
                    add mul 65536 placement gui_glyph_id_raw &glyph

fn main %impure fn i32 impure fn i32 i32 \size\count:
    if eq size 0:
        then: if vertical_candidate count 1 0
        else:
            let region unwrap_ok io_bytebuf_alloc_region size
            let mut i 0
            while lt i size:
                do:
                    let target %MemPtr u8 unwrap_ok region_ptr_at &region i
                    unwrap_ok store target input_byte i
                    set i add i 1
            let bytes io_bytebuf_finish_region region size
            let status match gui_sfnt_parse_metadata &bytes none:
                Result::Err e: failure_code e
                Result::Ok metadata:
                    let mut k 0
                    while lt k count:
                        do:
                            let op input_arg k 0
                            let value input_arg k 1
                            let script input_arg k 2
                            let language input_arg k 3
                            let _ emit k evaluate &bytes &metadata op value script language
                            set k add k 1
                    0
            free bytes
            status
`;

const pack = (...items) => Buffer.concat(items.map(x =>
    typeof x === "number" ? Buffer.from([(x >>> 8) & 255, x & 255]) :
        typeof x === "string" ? Buffer.from(x, "ascii") : x));
const dword = n => pack(n >>> 16, n & 0xffff);
const tag = text => Buffer.from(text, "ascii").readUInt32BE();
const dflt = tag("DFLT"), kana = tag("kana"), jan = tag("JAN ");
const direct = 1, vertical = 2, horizontal = 3;
const upright = 65536, clockwise = 2 * upright;
const prolonged = 0x30fc;
const absent = -300000000;
const malformed = offset => -1 - offset;
const unsupported = offset => -100000000 - offset;

// 配列本体の後ろに各子表を置き、親表の先頭からの相対位置を記録する。
function list(children, named = false, prefix = Buffer.alloc(0)) {
    let cursor = prefix.length + 2 + children.length * (named ? 6 : 2);
    const records = [], bodies = [];
    for (const item of children) {
        const body = named ? item[1] : item;
        if (named) records.push(item[0]);
        records.push(cursor);
        bodies.push(body);
        cursor += body.length;
    }
    return pack(prefix, children.length, ...records, ...bodies);
}

const delta = (first, shift) => pack(1, 6, shift, 1, 1, first);
const replace = () => pack(2, 14, 4, 16, 17, 18, 19, 2, 2, 3, 3, 0, 6, 8, 1);
const lookup = (parts, type = 1, flags = 0) => list(parts, false, pack(type, flags));
const only = part => lookup([part]);
const extension = part => lookup([pack(1, 1, 0, 8, part)], 7);
const lang = id => pack(0, 0xffff, 1, id);
const required = id => pack(0, id, 0);
const defaultScript = id => pack(4, 0, lang(id));

// 完全な SFNT の先頭からのみ参照する。hmtx は全字形に同じ送り幅を指定する。
function font(gsub) {
    const cmap = pack(0, 1, 3, 1, 0, 12, 4, 32, 0, 4, 4, 1, 0,
        prolonged, 0xffff, 0, prolonged, 0xffff, 7 - prolonged, 1, 0, 0);
    const tables = {
        ...(gsub ? { GSUB: gsub } : {}), cmap,
        head: pack(Buffer.alloc(18), 1024, Buffer.alloc(34)),
        hhea: pack(1, 0, 900, -124, 0, Buffer.alloc(24), 1),
        hmtx: pack(1024, 0, Buffer.alloc(126)),
        maxp: pack(1, 0, 64, Buffer.alloc(26)),
    };
    const count = Object.keys(tables).length;
    const start = 12 + 16 * count;
    let cursor = start;
    const records = [], bodies = [];
    for (const [key, data] of Object.entries(tables)) {
        records.push(pack(key, 0, 0, dword(cursor), dword(data.length)));
        const body = pack(data, Buffer.alloc((4 - data.length % 4) % 4));
        bodies.push(body);
        cursor += body.length;
    }
    return { bytes: pack(1, 0, count, 64, 2, count * 16 - 64, ...records, ...bodies), start };
}

function build(lookups, {
    scripts = [["DFLT", defaultScript(0)]],
    features = [["vert", [0]]],
    minor = 0, variations = false,
} = {}) {
    const sc = list(scripts, true);
    const ft = list(features.map(([name, ids]) => [name, pack(0, ids.length, ...ids)]), true);
    const header = minor === 1 ? 14 : 10;
    const lookupStart = header + sc.length + ft.length;
    const ls = list(lookups);
    const varOffset = variations ? lookupStart + ls.length : 0;
    const file = font(pack(1, minor, header, header + sc.length, lookupStart,
        minor === 1 ? dword(varOffset) : Buffer.alloc(0), sc, ft, ls,
        variations ? pack(1, 0, 0, 0) : Buffer.alloc(0)));
    const firstLookup = file.start + lookupStart + 2 + lookups.length * 2;
    return { ...file, firstLookup, firstSubtable: firstLookup + 8 };
}

function runCases(module) {
    let assertions = 0;
    function check(name, file, ...rows) {
        const results = [];
        const { main } = new WebAssembly.Instance(module, { fixture: {
            byte: i => file.bytes[i],
            arg: (k, j) => rows[k][j],
            emit(k, value) {
                assert.equal(k, results.length);
                results.push(value);
                return 0;
            },
        } }).exports;
        assert.equal(main(file.bytes.length, rows.length), 0, name);
        assert.deepEqual(results, rows.map(row => row[4]), name);
        assertions += rows.length;
    }
    const single = only(delta(7, -2));
    const replacement = only(replace());
    check("符号付き変位と組方向", build([single]),
        [direct, 7, dflt, 0, 5], [direct, 6, dflt, 0, 0],
        [vertical, prolonged, kana, 0, upright + 5], [horizontal, prolonged, kana, 0, 7]);
    check("Coverage 形式 2 の閉区間と添字", build([replacement]),
        ...[0, 16, 0, 0, 17, 18, 19, 0].map((result, i) => [direct, i + 2, dflt, 0, result]));
    check("拡張表と GSUB 1.1", build([extension(replace())], { minor: 1 }),
        [direct, 7, dflt, 0, 18]);
    check("最初に一致した部分表だけを使う", build([lookup([delta(3, 2), delta(7, 1), delta(8, 1)])]),
        [direct, 7, dflt, 0, 8], [direct, 3, dflt, 0, 5]);
    const chain = [only(delta(7, 1)), only(delta(8, 1)), only(delta(9, 1))];
    check("LookupList の順で重複を除いて適用", build(chain, { features: [["vert", [2, 1, 1, 0]]] }),
        [direct, 7, dflt, 0, 10]);
    const japanese = pack(10, 1, "JAN ", 18, lang(1), required(2));
    const multilingual = build([single, replacement, only(delta(7, 3))], {
        scripts: [["DFLT", defaultScript(0)], ["kana", japanese]],
        features: [["vert", [0]], ["vert", [1]], ["vert", [2]]],
    });
    check("言語指定、既定言語、必須機能、DFLT", multilingual,
        [direct, 7, kana, jan, 10], [direct, 7, kana, 0, 18],
        [direct, 7, kana, tag("ENG "), 18], [direct, 7, tag("hani"), jan, 5]);
    for (const [reason, file] of [
        ["GSUB なし", font(null)],
        ["vrt2 だけを持つ", build([single], { features: [["vrt2", [0]]] })],
        ["Script が一致せず DFLT もない", build([single], { scripts: [["hani", defaultScript(0)]] })],
        ["既定の LangSys なし", build([single], { scripts: [["kana", pack(0, 0)]] })],
    ]) {
        check(reason, file, [direct, 7, kana, 0, absent], [vertical, prolonged, kana, 0, clockwise + 7]);
    }
    const ignored = build([lookup([delta(7, 3)], 1, 8)]);
    check("GDEF を必要とする除外指定", ignored,
        [direct, 7, dflt, 0, unsupported(ignored.firstLookup)],
        [vertical, prolonged, dflt, 0, clockwise + 7]);
    const variations = build([single], { minor: 1, variations: true });
    check("可変書体の条件付き置換", variations,
        [direct, 7, dflt, 0, unsupported(variations.start + 10)],
        [vertical, prolonged, dflt, 0, clockwise + 7]);
    const invalid = build([only(delta(7, 57))]);
    check("maxp の範囲外の字形", invalid,
        [direct, 7, dflt, 0, malformed(invalid.firstSubtable + 4)],
        [vertical, prolonged, dflt, 0, malformed(invalid.firstSubtable + 4)],
        [horizontal, prolonged, dflt, 0, 7]);
    const outside = build([single]);
    outside.bytes.writeUInt16BE(0xffff, outside.firstSubtable + 2);
    check("GSUB の外を指す Coverage", outside,
        [direct, 7, dflt, 0, malformed(outside.firstSubtable + 2)]);
    const wrongCount = build([replacement]);
    wrongCount.bytes.writeUInt16BE(3, wrongCount.firstSubtable + 4);
    check("対応表と置換先の件数不一致", wrongCount,
        [direct, 7, dflt, 0, malformed(wrongCount.firstSubtable + 16)]);
    const distinct = build([lookup([delta(7, 1), delta(8, 1)])], { features: [["vert", [0, 0]]] });
    check("同じ番号を二度適用しない", distinct, [direct, 7, dflt, 0, 8]);
    const far = lookup([pack(1, 1, dword(65536), Buffer.alloc(65528), delta(7, 5))], 7);
    check("16 ビットを超える拡張表の相対位置", build([far]), [direct, 7, dflt, 0, 12]);
    check("置換なしの回転", build([only(delta(8, 4))]), [vertical, prolonged, kana, 0, clockwise + 7]);
    const partial = build([single, lookup([delta(5, 2)], 1, 8)], { features: [["vert", [0, 1]]] });
    check("未対応の Lookup までの部分置換を残さない", partial, [vertical, prolonged, kana, 0, clockwise + 7]);
    const unknown = build([only(pack(1, 6, 1, 3, 0xffff))]);
    check("未知の Coverage の内容を既知の配列として解釈しない", unknown,
        [direct, 7, dflt, 0, unsupported(unknown.firstSubtable + 6)],
        [vertical, prolonged, kana, 0, clockwise + 7]);
    const zero = build([only(delta(7, -7))]);
    check("字形 ID 0 への置換を拒否する", zero, [direct, 7, dflt, 0, malformed(zero.firstSubtable + 4)]);
    const badExt = build([lookup([pack(1, 7, 0, 8, delta(7, 5))], 7)]);
    check("拡張表から拡張表への参照を拒否する", badExt, [direct, 7, dflt, 0, malformed(badExt.firstSubtable + 2)]);
    return { assertions };
}

async function run() {
    return verifyChild([__filename, "--child"], { assertions: 45 });
}
if (require.main === module) runGuiTest(source, runCases, run);
module.exports = { run, runCases };
