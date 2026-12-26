#!/usr/bin/env node
// 合成した宣言表を使い、名目型の ID と宣言位置がそれぞれ独立に検査されることを確認する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

const source = String.raw`#entry main
#target core
#no_prelude
#import "neplg2/core/resolve/type_resolver/enum_surface" as *
fn main %impure fn i32 i32 \mode:
    check_definition_lookup mode
`;

// 公開 API が受理しない重複を検査するため、テスト用 VFS の定義元に限って宣言表を構築する。
const fixture = String.raw`

fn definition_for_test %fn i32 fn bool SelfhostResolvedEnumDefinition \id\right:
    let declaration if right (source_span_new_unchecked 7 17 35) (source_span_new_unchecked 7 0 17)
    let name if right (source_span_new_unchecked 7 22 27) (source_span_new_unchecked 7 5 9)
    SelfhostResolvedEnumDefinition SelfhostResolvedNominalDeclarationKind::Enum (selfhost_named_type_id_new id) declaration name none 0 0 0

fn lookup_outcome %fn Result i32 SelfhostResolvedEnumDefinitionLookupErrorKind i32 \result:
    match result:
        Result::Ok index: index
        Result::Err error:
            match error:
                SelfhostResolvedEnumDefinitionLookupErrorKind::Missing: -1
                SelfhostResolvedEnumDefinitionLookupErrorKind::Duplicate: -2
                SelfhostResolvedEnumDefinitionLookupErrorKind::SessionInvariant: -3

pub fn check_definition_lookup %impure fn i32 i32 \mode:
    let n if gt mode 0 mode 2
    let tokens %Vec SelfhostToken v::vec_empty
    let variants %Vec SelfhostResolvedEnumVariantHeader v::vec_empty
    let constructors unwrap_ok selfhost_type_constructor_table_new
    let mut definitions %Vec SelfhostResolvedEnumDefinition unwrap_ok v::with_capacity n
    let mut i 0
    while lt i n:
        do:
            let id if eq mode -1 0 i
            let right or (eq mode -2) (eq i (sub n 1))
            set definitions unwrap_ok v::push definitions (definition_for_test id right)
            set i add i 1
    let session SelfhostResolvedEnumSession "enum Left:\n    A\nenum Right:\n    B\n" tokens constructors definitions variants false
    let target if eq mode -1 0 (sub n 1)
    let nominal lookup_outcome selfhost_resolved_enum_session_definition_index_result &session (selfhost_named_type_id_new target)
    let name source_span_new_unchecked 7 22 27
    let located lookup_outcome selfhost_resolved_enum_session_definition_index_result &session name "Right"
    let unknown lookup_outcome selfhost_resolved_enum_session_definition_index_result &session (selfhost_named_type_id_new n)
    let different_file lookup_outcome selfhost_resolved_enum_session_definition_index_result &session (source_span_new_unchecked 8 22 27) "Right"
    let different_name lookup_outcome selfhost_resolved_enum_session_definition_index_result &session name "Left"
    selfhost_resolved_enum_session_free session
    let by_id eq nominal (if eq mode -1 -2 (sub n 1))
    let by_name eq located (if eq mode -2 -2 (sub n 1))
    let missing and (eq unknown -1) and (eq different_file -1) (eq different_name -1)
    if and by_id and by_name missing 1 0
`;

test("型 ID と宣言の位置・綴りを独立に照合し、長い定義表でも欠落と重複を区別する", () => {
    const file = "stdlib/neplg2/core/resolve/type_resolver/enum_surface.nepl";
    const surface = fs.readFileSync(path.join(__dirname, "..", file), "utf8");
    const module = compile(source, { ...allocatorFiles(), ["/" + file]: surface + fixture });
    for (const mode of [1, 2, -1, -2, 8192]) {
        const run = observe(module, mode);
        assert.equal(run.result, 1, "mode " + mode);
        assert.equal(run.live.size, 0);
    }
});
