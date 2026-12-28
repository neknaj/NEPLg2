#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const { readHirSource } = require("./selfhost_hir_sources");
const { legacyTypeSyntaxView } = require("./source_policy/nepl_source_view");

const repoRoot = path.resolve(__dirname, "..");
const source = readHirSource(repoRoot);
const hir = legacyTypeSyntaxView(source);

function topLevelBlock(src, kind, name, signature = "") {
    const lines = src.split("\n");
    const decl = kind === "fn"
        ? new RegExp(`^(?:pub\\s+)?fn\\s+${name}\\s`)
        : new RegExp(`^(?:pub\\s+)?${kind}\\s+${name}`);
    const start = lines.findIndex((line) => decl.test(line) && line.includes(signature));
    assert.notEqual(start, -1, `${kind} ${name} ${signature} not found`);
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

function enumVariants(src, enumName) {
    return topLevelBlock(src, "enum", `${enumName}:`)
        .split("\n")
        .slice(1)
        .map((line) => /^    ([A-Za-z][A-Za-z0-9_]*)(?:\s+<[^>]+>)?$/.exec(line))
        .filter(Boolean)
        .map((match) => match[1]);
}

const exprStruct = topLevelBlock(hir, "struct", "SelfhostHirExpr:");
assert.match(exprStruct, /\bty\s+<SelfhostTypeId>/, "SelfhostHirExpr must keep common type");
assert.match(exprStruct, /\bspan\s+<SelfhostSourceSpan>/, "SelfhostHirExpr must keep common span");
assert.match(exprStruct, /\bpayload\s+<SelfhostHirExprPayload>/, "SelfhostHirExpr must store variant payload");
assert.doesNotMatch(exprStruct, /\bkind\s+<SelfhostHirExprKind>/, "expression kind must be derived from payload");
assert.doesNotMatch(exprStruct, /\b(?:first_child|child_count|name|int_value|bool_value)\s+</, "kind-specific fields must not live on every expression");

assert.deepEqual(
    enumVariants(hir, "SelfhostHirExprPayload"),
    ["Error", "Unit", "BoolLiteral", "I32Literal", "F32Literal", "StrLiteral", "Var", "FnValue", "MemoizedFunctionValue", "Call", "Block", "If"],
    "expression payload variants must cover the current expression kind set",
);
const callExprStruct = topLevelBlock(hir, "struct", "SelfhostHirCallExpr:");
assert.match(callExprStruct, /\bname\s+<str>/, "call payload must keep the display callee name");
assert.match(callExprStruct, /\bdef_id\s+<SelfhostDefId>/, "call payload must keep DefId evidence");
assert.match(callExprStruct, /\bcallable_type\s+<SelfhostTypeId>/, "call payload must keep the callee function type");
assert.match(callExprStruct, /\beffect\s+<SelfhostEffectKind>/, "call payload must keep the callee effect");
assert.match(callExprStruct, /\btype_arg_count\s+<i32>/, "call payload must keep generic arity evidence until stable type args exist");
assert.match(callExprStruct, /\bargs\s+<SelfhostHirChildRange>/, "call payload must keep the argument range");
assert.match(hir, /\bCall\s+<SelfhostHirCallExpr>/, "call payload must use typed call identity, not a string-only name");
assert.doesNotMatch(hir, /\bCall\s+<str>/, "call payload must not regress to a string-only identity");

const valueIdentityStruct = topLevelBlock(hir, "struct", "SelfhostHirValueIdentity:");
assert.match(valueIdentityStruct, /\bsymbol\s+<str>/, "value identity must keep the display symbol");
assert.match(valueIdentityStruct, /\bdef_id\s+<SelfhostDefId>/, "value identity must keep DefId evidence");
assert.match(valueIdentityStruct, /\bvalue_ty\s+<SelfhostTypeId>/, "value identity must keep the value type");
assert.match(valueIdentityStruct, /\bkind\s+<SelfhostDefKind>/, "value identity must keep the definition kind");
assert.match(hir, /\bVar\s+<SelfhostHirValueIdentity>/, "variable payload must use typed identity, not a string-only name");
assert.doesNotMatch(hir, /\bVar\s+<str>/, "variable payload must not regress to a string-only identity");
assert.doesNotMatch(hir, /\bfn\s+selfhost_hir_expr_var\b[^\n]*\bfn\s+str\b/, "variable constructor must not accept a string-only identity");
assert.doesNotMatch(hir, /\bfn\s+selfhost_hir_expr_call\b[^\n]*\bfn\s+str\s+fn\s+SelfhostHirChildRange\b/, "call constructor must not accept only a string name and argument range");
assert.doesNotMatch(hir, /\bfn\s+selfhost_hir_expr_call\b[^\n]*\bfn\s+i32\s+fn\s+SelfhostHirChildRange\b/, "call constructor must not expose unchecked type_arg_count");

const fnIdentityStruct = topLevelBlock(hir, "struct", "SelfhostHirFunctionValueIdentity:");
assert.match(fnIdentityStruct, /\bsymbol\s+<str>/, "function value identity must keep the display/link symbol");
assert.match(fnIdentityStruct, /\bdef_id\s+<Option<SelfhostDefId>>/, "function value identity must keep optional DefId evidence");
assert.match(fnIdentityStruct, /\bfunction_ty\s+<SelfhostTypeId>/, "function value identity must keep the function type");
assert.match(fnIdentityStruct, /\beffect\s+<SelfhostEffectKind>/, "function value identity must keep the function effect");
assert.match(fnIdentityStruct, /\btype_arg_count\s+<i32>/, "function value identity must keep generic arity evidence until a stable type-arg range exists");
assert.match(hir, /\bFnValue\s+<SelfhostHirFunctionValueIdentity>/, "function value payload must use typed identity, not a string-only name");
assert.doesNotMatch(hir, /\bFnValue\s+<str>/, "function value payload must not regress to a string-only identity");
assert.match(hir, /\bMemoizedFunctionValue\s+<SelfhostHirFunctionValueIdentity>/, "memoized function value payload must use typed identity, not a string-only name");
assert.doesNotMatch(hir, /\bMemoizedFunctionValue\s+<str>/, "memoized function value payload must not regress to a string-only identity");

assert.doesNotMatch(hir, /\bfn\s+selfhost_hir_expr_(?:leaf|with_children)\b/, "flat leaf/children constructors must not remain");
assert.doesNotMatch(hir, /\bselfhost_hir_expr_new\s+SelfhostHirExprKind::/, "flat kind-driven constructor calls must not remain");
assert.doesNotMatch(hir, /\b(SelfhostHirExpr|got_expr|got_parent|expr)\.(?:kind|first_child|child_count|int_value|bool_value)\b/, "callers must use payload accessors instead of flat expression fields");

const kindAccessor = topLevelBlock(hir, "fn", "selfhost_hir_expr_kind");
assert.match(kindAccessor, /<\(&SelfhostHirExpr\)->SelfhostHirExprKind>/, "kind accessor must borrow the expression");
assert.match(kindAccessor, /\bmatch\s+\*field::get_ref\s+expr\s+"payload":/, "kind accessor must match borrowed payload");
for (const variant of enumVariants(hir, "SelfhostHirExprPayload")) {
    assert.match(kindAccessor, new RegExp(`^\\s*SelfhostHirExprPayload::${variant}\\b`, "m"), `kind accessor must handle ${variant}`);
}

const childAccessor = topLevelBlock(hir, "fn", "selfhost_hir_expr_child_range");
assert.match(childAccessor, /<\(&SelfhostHirExpr\)->SelfhostHirChildRange>/, "child range accessor must borrow the expression");
assert.match(childAccessor, /\bmatch\s+\*field::get_ref\s+expr\s+"payload":/, "child range accessor must match borrowed payload");
assert.match(childAccessor, /\bSelfhostHirExprPayload::Call\s+call:/, "call payload must expose args through child range accessor");
assert.match(childAccessor, /\bSelfhostHirExprPayload::Block\s+children:/, "block payload must expose child range");
assert.match(childAccessor, /\bSelfhostHirExprPayload::If\s+branches:/, "if payload must expose branch range");
assert.match(childAccessor, /\bSelfhostHirExprPayload::MemoizedFunctionValue\s+_identity:[\s\S]*selfhost_hir_child_range_empty/, "memoized function values must be leaf HIR expressions with no cache-state child range");
assert.doesNotMatch(childAccessor, /\bexpr\.(?:first_child|child_count)\b/, "child range accessor must not read flat child fields");

for (const [type, variant] of [
    ["bool", "BoolLiteral"],
    ["i32", "I32Literal"],
    ["f32", "F32Literal"],
    ["str", "StrLiteral"],
]) {
    const signature = `%fn SelfhostTypeId fn SelfhostSourceSpan fn ${type} SelfhostHirExpr`;
    const block = topLevelBlock(source, "fn", "literal", signature);
    assert.match(
        block,
        new RegExp(`^ +selfhost_hir_expr_new ty span SelfhostHirExprPayload::${variant} value\\s*$`, "m"),
        `literal must retain the checked ${type} value, type ID and span`,
    );
}

const charLiteral = topLevelBlock(source, "fn", "literal", "%fn SelfhostTypeId fn SelfhostSourceSpan fn char SelfhostHirExpr");
assert.match(charLiteral, /^ +literal ty span cast value\s*$/m, "char must retain its type ID and reuse the integer payload");

for (const fnName of [
    "selfhost_hir_expr_error",
    "selfhost_hir_expr_unit",
    "selfhost_hir_expr_var",
    "selfhost_hir_expr_fn_value",
    "selfhost_hir_expr_memoized_function_value",
    "selfhost_hir_expr_call",
    "selfhost_hir_expr_block",
    "selfhost_hir_expr_if",
]) {
    const block = topLevelBlock(hir, "fn", fnName);
    assert.match(block, /SelfhostHirExprPayload::/, `${fnName} must construct a payload variant`);
}

console.log("selfhost HIR expression payload regression passed");
