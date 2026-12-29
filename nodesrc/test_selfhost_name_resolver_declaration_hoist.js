#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const {
    NAME_RESOLVER_FACADE,
    NAME_RESOLVER_SPLIT_FILES,
    readNameResolverSource,
    readRepoFile,
} = require("./selfhost_name_resolver_sources");

const repoRoot = path.resolve(__dirname, "..");
const facade = readRepoFile(repoRoot, NAME_RESOLVER_FACADE);
const source = readNameResolverSource(repoRoot);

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

assert.ok(
    NAME_RESOLVER_SPLIT_FILES.includes("stdlib/neplg2/core/resolve/name_resolver/hoist.nepl"),
    "name resolver hoist module must be part of the split source list",
);
assert.match(
    facade,
    /^pub #import "\.\/name_resolver\/hoist" as \*$/m,
    "name resolver facade must re-export the declaration hoist boundary",
);

const kindBlock = functionBlock(source, "selfhost_def_kind_from_module_declaration_kind");
for (const pair of [
    ["Function", "Function"],
    ["Struct", "Struct"],
    ["Enum", "Enum"],
    ["Trait", "Trait"],
]) {
    assert.match(
        kindBlock,
        new RegExp(`SelfhostModuleDeclarationKind::${pair[0]}:[\\s\\S]*some SelfhostDefKind::${pair[1]}`),
        `declaration ${pair[0]} must hoist as def kind ${pair[1]}`,
    );
}
assert.match(
    kindBlock,
    /SelfhostModuleDeclarationKind::Impl:\s*\n\s*none/,
    "impl declarations must not create named scope bindings in the initial hoist boundary",
);

const declaration = functionBlock(source, "selfhost_named_declaration");
assert.match(declaration, /SelfhostModuleDeclarationHeadKind::Name:\s*some SelfhostNamedDeclaration kind head\.span/, "declarations preserve the typed name span");
assert.match(declaration, /SelfhostModuleDeclarationHeadKind::TypeLabel:\s*none/, "type-label heads introduce no bindings");

const bindingBlock = functionBlock(source, "selfhost_name_binding_from_declaration_header");
assert.match(
    bindingBlock,
    /selfhost_named_declaration header:[\s\S]*source_span_is_valid source span[\s\S]*string_slice::str_slice_result source span\.start span\.end[\s\S]*selfhost_name_binding_pending name named\.kind span[\s\S]*StdErrorKind::OutOfMemory/,
    "name allocation must succeed before creating a pending binding",
);
assert.doesNotMatch(bindingBlock, /\bheader\.header_span\b|\bitem\.lexeme\b/, "the resolver must not reparse header lexemes");

const registration = functionBlock(source, "selfhost_name_scope_add_declaration");
assert.match(
    registration,
    /selfhost_name_scope_add_binding scope binding:[\s\S]*selfhost_name_scope_add_result_def_id &added[\s\S]*v::replace .*"declarations" index some id/,
    "store the ID returned by the binding allocator at the AST item position",
);

const entryBlock = functionBlock(source, "selfhost_name_scope_hoist_module_declarations");
assert.match(
    entryBlock,
    /selfhost_module_ast_len ast[\s\S]*selfhost_module_scope n[\s\S]*while lt idx n:[\s\S]*selfhost_module_ast_get ast index[\s\S]*selfhost_name_scope_hoist_declaration_item source scope index declaration/,
    "hoist declarations into a fresh table in source order",
);

console.log("selfhost name resolver declaration hoist contract passed");
