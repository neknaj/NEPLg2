#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const { readRepoFile, readTySource } = require("./selfhost_ty_sources");

const repoRoot = path.resolve(__dirname, "..");
const keyPath = "stdlib/neplg2/core/ty/ty/key.nepl";
const facadePath = "stdlib/neplg2/core/ty/ty.nepl";
const key = readRepoFile(repoRoot, keyPath);
const facade = readRepoFile(repoRoot, facadePath);
const ty = readTySource(repoRoot);

function topLevelBlock(src, kind, name) {
    const lines = src.split("\n");
    const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const declaration = kind === "fn"
        ? new RegExp(`^(?:pub\\s+)?fn\\s+${escaped}\\s+`)
        : new RegExp(`^(?:pub\\s+)?${kind}\\s+${escaped}`);
    const start = lines.findIndex((line) => declaration.test(line));
    assert.notEqual(start, -1, `${kind} ${name} not found`);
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
        .map((line) => /^    ([A-Za-z][A-Za-z0-9_]*)(?:\s+%[A-Za-z][A-Za-z0-9_]*)?$/.exec(line))
        .filter(Boolean)
        .map((match) => match[1]);
}

assert.match(facade, /^pub #import "\.\/ty\/key" as \*$/m, "ty facade must re-export canonical type key API");
assert.match(ty, /SelfhostCanonicalTypeKeyArena/, "selfhost ty source aggregate must include canonical key module");

assert.deepEqual(
    enumVariants(key, "SelfhostCanonicalTypeKeyNode"),
    ["Primitive", "Named", "Parameter", "Applied", "Function"],
    "canonical type key node must cover primitive, named, type parameter, applied, and function payloads",
);
assert.deepEqual(
    enumVariants(key, "SelfhostCanonicalTypeKeyProjectErrorKind"),
    [
        "MissingTypeRecord",
        "InferenceVariableUnresolved",
        "MissingTypeArgument",
        "MissingFunctionArgument",
        "InvalidAppliedArgumentRange",
        "InvalidFunctionArgumentRange",
        "OutOfMemory",
        "InternalInvariant",
    ],
    "projection errors must be typed and exhaustive",
);
assert.deepEqual(
    enumVariants(key, "SelfhostCanonicalTypeKeyCopyErrorKind"),
    [
        "MissingSourceNode",
        "MissingSourceArgument",
        "InvalidAppliedArgumentRange",
        "InvalidFunctionArgumentRange",
        "TraversalFuelExhausted",
        "OutOfMemory",
        "InternalInvariant",
    ],
    "canonical key arena copy errors must be typed and exhaustive",
);

const nodeBlock = topLevelBlock(key, "enum", "SelfhostCanonicalTypeKeyNode:");
assert.doesNotMatch(nodeBlock, /\bSelfhostTypeId\b/, "canonical key nodes must not contain arena-local SelfhostTypeId");
assert.doesNotMatch(nodeBlock, /\bSelfhostSourceSpan\b|\bSelfhostResolvedTypeNodeId\b|\bstr\b/, "canonical key nodes must not contain source spelling, spans, or resolved-tree-local ids");
assert.match(nodeBlock, /\bParameter\s+%SelfhostTypeParameterBinding\b/, "canonical type parameter keys must use binder-indexed parameter identity");
assert.match(
    key,
    /pub struct SelfhostCanonicalTypeKeyArena:[\s\S]*?\bnodes\s+%Vec SelfhostCanonicalTypeKeyNode[\s\S]*?\bargs\s+%Vec SelfhostCanonicalTypeKeyId/,
    "canonical key arena must own node and argument tables",
);
assert.match(
    key,
    /pub struct SelfhostCanonicalTypeKeyProjectError:[\s\S]*?\btype_id\s+%SelfhostTypeId/,
    "projection errors may carry the source arena-local TypeId as diagnostic payload",
);

const projectNode = topLevelBlock(key, "fn", "selfhost_canonical_type_key_project_node");
for (const variant of ["Primitive", "Named", "Parameter", "Applied", "Function"]) {
    assert.match(
        projectNode,
        new RegExp(`^\\s*SelfhostTypeRecord::${variant}\\b`, "m"),
        `canonical projection must handle ${variant} type records`,
    );
}
assert.match(
    projectNode,
    /^\s*SelfhostTypeRecord::InferenceVariable\s+\w+:\s*selfhost_canonical_type_key_project_fail key_arena SelfhostCanonicalTypeKeyProjectErrorKind::InferenceVariableUnresolved type_id\s*$/m,
    "an unresolved inference variable must fail projection at the source type id",
);
assert.match(projectNode, /\bselfhost_canonical_type_key_push_node\b/, "projection must push canonical key nodes through the arena helper");
assert.match(projectNode, /\bSelfhostCanonicalTypeKeyNode::Parameter\b/, "projection must emit canonical parameter key nodes instead of failing closed");

const equalityBlock = topLevelBlock(key, "fn", "selfhost_canonical_type_key_equal");
assert.doesNotMatch(equalityBlock, /\bselfhost_type_id_eq\b/, "canonical key equality must not use arena-local TypeId equality");
const nodeEqualityBlock = topLevelBlock(key, "fn", "selfhost_canonical_type_key_nodes_equal");
assert.match(nodeEqualityBlock, /\bSelfhostCanonicalTypeKeyNode::Parameter\b[\s\S]*\bselfhost_type_parameter_binding_eq\b/, "canonical key equality must compare parameter keys by binder identity");
const projectApplied = topLevelBlock(key, "fn", "selfhost_canonical_type_key_project_applied");
const projectFunction = topLevelBlock(key, "fn", "selfhost_canonical_type_key_project_function");
const projectArgs = topLevelBlock(key, "fn", "selfhost_canonical_type_key_project_args_loop");
assert.match(
    projectApplied,
    /selfhost_applied_type_arg_range_is_valid[\s\S]*selfhost_type_arena_type_arg_len[\s\S]*selfhost_canonical_type_key_project_args_loop[^\n]*@selfhost_type_arena_applied_arg SelfhostCanonicalTypeKeyProjectErrorKind::MissingTypeArgument/,
    "applied projection must validate the range and read the applied type arguments",
);
assert.match(
    projectFunction,
    /selfhost_function_type_arg_range_is_valid[\s\S]*selfhost_type_arena_function_arg_len[\s\S]*selfhost_canonical_type_key_project_args_loop[^\n]*@selfhost_type_arena_function_arg SelfhostCanonicalTypeKeyProjectErrorKind::MissingFunctionArgument/,
    "function projection must validate the range and read the function arguments",
);
assert.match(
    projectArgs,
    /read_arg types type_id idx[\s\S]*selfhost_canonical_type_key_project_node types key_arena arg_type_id[\s\S]*selfhost_canonical_type_key_store_arg next_arena arg_key_id args idx/,
    "projection must recursively project each argument and store its root in the parent's argument range",
);
assert.match(
    key,
    /pub fn selfhost_canonical_type_key_copy_from_arena %impure fn &SelfhostCanonicalTypeKeyArena impure fn SelfhostCanonicalTypeKeyArena impure fn SelfhostCanonicalTypeKeyId Result SelfhostCanonicalTypeKeyArenaAlloc SelfhostCanonicalTypeKeyCopyErrorKind/,
    "canonical key module must expose a materialized-key copy boundary that does not require SelfhostTypeId",
);
assert.match(
    key,
    /selfhost_canonical_type_key_copy_from_arena[\s\S]*let fuel %i32[\s\S]*selfhost_canonical_type_key_copy_node_result source_arena target_arena source_root fuel/,
    "canonical key copy must start from a bounded traversal instead of trusting decoded artifact structure blindly",
);
assert.match(
    key,
    /fn selfhost_canonical_type_key_copy_node_result[\s\S]*SelfhostCanonicalTypeKeyNode::Primitive[\s\S]*SelfhostCanonicalTypeKeyNode::Named[\s\S]*SelfhostCanonicalTypeKeyNode::Parameter[\s\S]*SelfhostCanonicalTypeKeyNode::Applied[\s\S]*SelfhostCanonicalTypeKeyNode::Function[\s\S]*MissingSourceNode/,
    "canonical key copy must handle every canonical node kind and reject missing source nodes with a typed error",
);
assert.match(
    key,
    /fn selfhost_canonical_type_key_copy_args_loop[\s\S]*selfhost_canonical_type_key_arena_arg source_arena source_args idx[\s\S]*selfhost_canonical_type_key_copy_node_result source_arena target_arena source_arg[\s\S]*selfhost_canonical_type_key_store_arg next_arena copied_arg target_args idx[\s\S]*MissingSourceArgument/,
    "canonical key copy must rebuild argument edges through copied target key ids and reject missing source arguments",
);
assert.match(
    key,
    /fn selfhost_canonical_type_key_copy_error_kind_code[\s\S]*MissingSourceNode[\s\S]*MissingSourceArgument[\s\S]*InvalidAppliedArgumentRange[\s\S]*InvalidFunctionArgumentRange[\s\S]*TraversalFuelExhausted[\s\S]*OutOfMemory[\s\S]*InternalInvariant/,
    "canonical key copy errors must have an exhaustive typed code boundary for downstream equality checks",
);
assert.match(
    key,
    /pub fn selfhost_canonical_type_key_copy_error_kind_eq[\s\S]*selfhost_canonical_type_key_copy_error_kind_code a[\s\S]*selfhost_canonical_type_key_copy_error_kind_code b/,
    "canonical key copy error equality must use the exhaustive typed code boundary",
);

console.log("selfhost canonical type key contract passed");
