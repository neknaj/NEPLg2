#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const repoRoot = path.resolve(__dirname, "..");

function source(relPath) {
    return fs.readFileSync(path.join(repoRoot, relPath), "utf8").replace(/\r\n/g, "\n");
}

function precedingDoc(code, declarationNeedle) {
    const index = code.indexOf(declarationNeedle);
    assert.notEqual(index, -1, `missing declaration: ${declarationNeedle}`);
    const before = code.slice(0, index).split("\n");
    const doc = [];
    let cursor = before.length - 1;
    while (cursor >= 0 && before[cursor].trim() === "") {
        cursor -= 1;
    }
    while (cursor >= 0 && before[cursor].trimStart().startsWith("//:")) {
        doc.push(before[cursor]);
        cursor -= 1;
    }
    return doc.reverse().join("\n");
}

function assertIncludes(code, needle, message) {
    assert.ok(code.includes(needle), message);
}

function assertReportDoc(code, declarationNeedle, reportName) {
    const doc = precedingDoc(code, declarationNeedle);
    assertIncludes(doc, "neplg2:test[stdio, normalize_newlines]", `${reportName} must use stdout-normalized doctest metadata`);
    assertIncludes(doc, `test_report_new "${reportName}"`, `${reportName} report doctest is missing`);
    assertIncludes(doc, "### [契約/けいやく]", `${reportName} must document stable contract`);
    assertIncludes(doc, "### [現在/げんざい]の[実装/じっそう]", `${reportName} must separate current implementation notes`);
    assertIncludes(doc, "### [計算量/けいさんりょう]", `${reportName} must document complexity`);
    return doc;
}

const bytebuf = source("stdlib/alloc/io/bytebuf.nepl");
const lenDeclaration = "pub fn len %fn &ByteBuf i32 \\buf:";
assert.equal(bytebuf.split(lenDeclaration).length - 1, 1, "ByteBuf must expose a single borrowed length operation");
const builderTypes = source("stdlib/alloc/io/bytebuilder/types.nepl");
const traits = source("stdlib/alloc/io/traits.nepl");

for (const [declaration, reportName] of [
    ["pub fn empty %fn void ByteBuf \\void:", "io_bytebuf_empty_doc"],
    [lenDeclaration, "io_bytebuf_len_doc"],
    [lenDeclaration, "io_bytebuf_len_ref_doc"],
    ["pub fn data_ptr %fn &ByteBuf MemPtr u8 \\buf:", "io_bytebuf_data_ptr_ref_doc"],
    ["pub fn ptr %fn &ByteBuf Option MemPtr u8 \\buf:", "io_bytebuf_ptr_ref_doc"],
    ["pub fn io_bytebuf_storage_size %fn i32 i32 \\byte_len:", "io_bytebuf_storage_size_doc"],
    ["pub fn byte_at %fn &ByteBuf fn i32 Option i32 \\buf\\idx:", "io_bytebuf_byte_at_doc"],
    ["pub fn free %fn ByteBuf unit \\buf:", "io_bytebuf_free_doc"],
]) {
    assertReportDoc(bytebuf, declaration, reportName);
}

for (const [declaration, reportName] of [
    ["pub fn data_ptr %fn &ByteBuilder MemPtr u8 \\builder:", "byte_builder_data_ptr_ref_doc"],
    ["pub fn ptr %fn &ByteBuilder Option MemPtr u8 \\builder:", "byte_builder_ptr_ref_doc"],
]) {
    assertReportDoc(builderTypes, declaration, reportName);
}

for (const [declaration, reportName] of [
    ["trait ByteReader:", "byte_reader_read_all_bytes_doc"],
    ["trait ByteWriter:", "byte_writer_write_bytes_doc"],
    ["trait TextReader:", "text_reader_read_all_text_doc"],
    ["trait TextWriter:", "text_writer_write_str_doc"],
    ["trait Flush:", "flush_trait_doc"],
    ["trait Close:", "close_trait_doc"],
    ["pub fn read <.T: ByteReader> %impure fn .T Result ByteBuf StdErrorKind \\stream:", "io_read_all_bytes_doc"],
    ["pub fn write <.T: ByteWriter> %impure fn .T impure fn ByteBuf Result .T StdErrorKind \\stream\\bytes:", "io_write_bytes_doc"],
    ["pub fn read <.T: TextReader> %impure fn .T Result str StdErrorKind \\stream:", "io_read_all_text_doc"],
    ["pub fn write <.T: TextWriter> %impure fn .T impure fn str Result .T StdErrorKind \\stream\\text:", "io_write_str_doc"],
    ["pub fn flush <.T: Flush> %impure fn .T Result .T StdErrorKind \\stream:", "io_flush_doc"],
    ["pub fn close <.T: Close> %impure fn .T Result unit StdErrorKind \\stream:", "io_close_doc"],
]) {
    assertReportDoc(traits, declaration, reportName);
}

for (const snippet of [
    "`ByteBufStorage::Empty`",
    "`ByteBufStorage::Owned region`",
    "`RegionToken u8` が領域の所有権を表す",
    "返された `MemPtr u8` は領域を所有しない",
    "`Option::None`",
    "`Option::Some ptr`",
    "`idx < 0` または `idx >= len`",
    "`dealloc_region` に所有権を移す",
]) {
    assertIncludes(bytebuf, snippet, `ByteBuf docs must pin owner and Option boundary: ${snippet}`);
}

for (const snippet of [
    "`ByteBuilderStorage::Owned region`",
    "返された `MemPtr u8` は領域を所有しない",
    "領域の所有権は `ByteBuilder` に残る",
    "`Option::None`",
    "`Option::Some ptr`",
]) {
    assertIncludes(builderTypes, snippet, `ByteBuilder pointer docs must pin borrowed pointer contract: ${snippet}`);
}

for (const [capability, operation] of [
    ["ByteReader", "read"], ["TextReader", "read"], ["ByteWriter", "write"],
    ["TextWriter", "write"], ["Flush", "flush"], ["Close", "close"],
]) {
    const declaration = traits.split(`trait ${capability}:\n`)[1].split("\n\n")[0];
    assert.match(declaration, new RegExp(`^    //: [^\\n]+\\n    fn ${operation} %impure fn Self `));
    const doc = precedingDoc(traits, `trait ${capability}:`);
    assertIncludes(doc, "`StdErrorKind`", `${capability} must document the error type`);
    assertIncludes(doc, "`Result::Err`", `${capability} must document error propagation`);
    assertIncludes(doc, `impl ${capability}`, `${capability} must describe its implementation requirement`);
}

console.log("stdlib alloc/io doc report contract passed");
