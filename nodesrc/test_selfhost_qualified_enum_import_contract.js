const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "..");
const source = fs.readFileSync(path.join(root, "stdlib/neplg2/core/resolve/name_resolver/qualified_enum_import.nepl"), "utf8").replace(/\r\n/g, "\n");
const facade = fs.readFileSync(path.join(root, "stdlib/neplg2/core/resolve/name_resolver.nepl"), "utf8").replace(/\r\n/g, "\n");

assert.match(facade, /pub #import "\.\/name_resolver\/qualified_enum_import" as \*/);
assert.match(source, /pub struct SelfhostQualifiedEnumImportTable:[\s\S]*target %SelfhostQualifiedEnumAliasTarget[\s\S]*target_ast %SelfhostModuleAst[\s\S]*target_scope %SelfhostNameScope/);
assert.match(source, /pub struct SelfhostQualifiedEnumDefinitionOrigin:[\s\S]*module_node_index %i32[\s\S]*module_file_id %i32[\s\S]*definition_id %SelfhostDefId[\s\S]*name_span %SelfhostSourceSpan/);
assert.match(source, /selfhost_scan_module_imports_with_file_id/);
assert.match(source, /selfhost_module_graph_import_edge_exact graph source\.file\.path record\.span:[\s\S]*?SelfhostModuleGraphImportEdgeLookup::Duplicate:[\s\S]*?EdgeDuplicate/);
assert.match(source, /fn import_module [^\n]*\n[\s\S]*?selfhost_module_graph_node_at graph idx[\s\S]*?SourceNodeDuplicate[\s\S]*?TargetNodeDuplicate/);
assert.match(source, /selfhost_vfs_find_exact vfs path:[\s\S]*?SourceFileDuplicate[\s\S]*?TargetFileDuplicate[\s\S]*?eq file\.file_id node\.file_id/);
assert.match(source, /string::range_eq source span\.start span\.end record\.alias[\s\S]*?AliasDuplicate[\s\S]*?AliasWildcard[\s\S]*?AliasMerge/);
assert.match(source, /pub fn selfhost_qualified_enum_import_target_node_index_from_reference [^\n]*\n\s*match resolve_alias graph vfs source_path alias_span:/);
assert.match(source, /pub fn selfhost_qualified_enum_import_table_build [^\n]*\n\s*match resolve_alias graph vfs source_path alias_span:/);
assert.match(source, /selfhost_parse_module_source_with_file_id/);
assert.match(source, /selfhost_name_scope_hoist_module_declarations/);
assert.match(source, /SelfhostModuleDeclarationVisibility::Public:[\s\S]*SelfhostModuleDeclarationKind::Enum:[\s\S]*selfhost_qualified_binding_matches/);
assert.match(source, /source_span_is_valid source_file\.source source_file\.file_id alias_span/);
const span = fs.readFileSync(path.join(root, "stdlib/neplg2/core/infra/span.nepl"), "utf8");
assert.match(span, /string::is_char_boundary source span\.start[\s\S]*string::is_char_boundary source span\.end/);
assert.match(source, /selfhost_qualified_binding_matches[\s\S]*SelfhostQualifiedEnumImportErrorKind::BindingMismatch/);
assert.match(source, /SelfhostQualifiedEnumDefinitionOrigin target\.target_node_index target\.target_file_id def_id named\.span/);
assert.match(source, /SelfhostQualifiedEnumImportErrorKind::MemberSpanInvalid/);
assert.match(source, /SelfhostQualifiedEnumImportErrorKind::ImportScanFailed/);
assert.match(source, /SelfhostQualifiedEnumImportErrorKind::SourceFileIdMismatch/);
assert.match(source, /not string::eq record\.path edge\.to[\s\S]*SelfhostQualifiedEnumImportErrorKind::ResolvedTargetUnsupported/);
assert.match(source, /pub fn selfhost_qualified_enum_import_table_free [^\n]*\n\s*selfhost_module_ast_free table\.target_ast\n\s*free table\.target_scope\b/);
assert.doesNotMatch(source, /pub fn [^(\n]*new[^\n]*SelfhostQualifiedEnumDefinitionOrigin/);

console.log("selfhost qualified enum import contract passed");
