#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { readModuleParserSource } = require("./selfhost_module_parser_sources");
const { readTokenSource } = require("./selfhost_token_sources");

const repoRoot = path.resolve(__dirname, "..");

function read(relPath) {
    return fs.readFileSync(path.join(repoRoot, relPath), "utf8").replace(/\r\n/g, "\n");
}

function functionBlock(src, name) {
    const lines = src.split("\n");
    const declaration = new RegExp(`^(?:pub\\s+)?fn\\s+${name}\\s+`);
    const start = lines.findIndex((line) => declaration.test(line));
    assert.notEqual(start, -1, `${name} not found`);
    const topLevel = /^(?:pub\s+)?(?:fn|struct|enum|impl)\s+/;
    let end = lines.length;
    for (let i = start + 1; i < lines.length; i += 1) {
        if (topLevel.test(lines[i])) {
            end = i;
            break;
        }
    }
    return lines.slice(start, end).join("\n");
}

const diag = read("stdlib/neplg2/core/infra/diag/code.nepl");
const ast = read("stdlib/neplg2/core/syntax/ast/module_ast.nepl");
const parser = readModuleParserSource(repoRoot);
const token = readTokenSource(repoRoot);
const parserFixture = read("tests/stdlib/neplg2_parser.n.md");

assert.match(
    diag,
    /pub enum SelfhostParserDiagnosticCode:[\s\S]*LegacySyntaxToken/,
    "legacy current-syntax boundary must use a typed parser diagnostic code",
);
assert.match(
    functionBlock(diag, "selfhost_parser_diag_code_name"),
    /SelfhostParserDiagnosticCode::LegacySyntaxToken:[\s\S]*"parser\.syntax\.legacy_token"/,
    "legacy syntax diagnostic must have a stable reporter code",
);
// 括弧の妥当性は test_selfhost_delimiter_parity.cts と neplg2_parser.n.md で実行検査する。
const starts = functionBlock(token, "selfhost_token_is_expr_start");
for (const [kind, valid] of [["LParen", true], ["RParen", false], ["DirIntrinsic", true], ["Percent", true]]) {
    const cases = new RegExp(`TokenKind::${kind}:\\s*(true|false)`);
    assert.equal(cases.exec(starts)?.[1], String(valid), `unexpected expression start classification for ${kind}`);
}
assert.doesNotMatch(
    ast,
    /\bGenericParams\b/,
    "module declaration head evidence must not keep legacy angle-bracket generic parameters",
);
assert.match(
    ast,
    /pub enum SelfhostSyntaxRange:[\s\S]*Empty[\s\S]*Range %SelfhostSyntaxRangeItems/,
    "module AST must model parser-provided prefix/type ranges without raw sentinel pairs",
);
assert.match(
    ast,
    /pub struct SelfhostModuleDeclarationHeader:[\s\S]*type_annotation %SelfhostSyntaxRange[\s\S]*lambda_header %SelfhostSyntaxRange/,
    "declaration header evidence must keep % type annotation and lambda header ranges",
);
assert.match(
    parser,
    /pub enum SelfhostParserPrefixRangeTokenRole:[\s\S]*TypeAnnotationMarker[\s\S]*LambdaMarker[\s\S]*HeaderTerminator/,
    "module parser must classify tokens for prefix range extraction with a typed role enum",
);
assert.match(
    parserFixture,
    /fn add %fn i32 fn i32 i32 \\\\a\\\\b:/,
    "parser fixture must exercise current % type annotation and backslash lambda syntax",
);
assert.doesNotMatch(
    parserFixture,
    /"FunctionDecl"\s+"fn add <\(i32,i32\)->i32> \(a,b\):"/,
    "parser fixture must not use old angle type annotations as the successful FunctionDecl example",
);

console.log("selfhost parser current syntax boundary contract passed");
