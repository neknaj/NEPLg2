const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "..");
const spec = fs.readFileSync(path.join(root, "stdlib/neplg2/core/module/import_spec.nepl"), "utf8").replace(/\r\n/g, "\n");
const scan = fs.readFileSync(path.join(root, "stdlib/neplg2/core/module/import_scan.nepl"), "utf8").replace(/\r\n/g, "\n");
const graph = fs.readFileSync(path.join(root, "stdlib/neplg2/core/module/graph.nepl"), "utf8").replace(/\r\n/g, "\n");

assert.match(spec, /selfhost_import_spec_alias_span[\s\S]*Option SelfhostSourceSpan[\s\S]*source_span_is_valid spec\.span[\s\S]*gt spec\.alias_end directive_len[\s\S]*gt spec\.alias_end sub 2147483647 spec\.span\.start[\s\S]*let invalid %bool[\s\S]*some source_span_new_unchecked/);
assert.match(scan, /pub struct SelfhostImportRecord:[\s\S]*alias %str[\s\S]*alias_span %SelfhostSourceSpan[\s\S]*is_wildcard %bool/);
assert.match(scan, /match selfhost_import_spec_alias_span spec:[\s\S]*Option::Some alias_span:[\s\S]*selfhost_import_record_new[\s\S]*alias alias_span[\s\S]*Option::None:[\s\S]*Result::Err selfhost_import_diag/);
assert.match(graph, /pub enum SelfhostModuleGraphImportEdgeLookup:[\s\S]*Missing[\s\S]*Duplicate[\s\S]*Invariant[\s\S]*Found %SelfhostModuleGraphEdge/);
assert.match(graph, /match selfhost_module_graph_edge_at graph idx:[\s\S]*Option::None:[\s\S]*SelfhostModuleGraphImportEdgeLookup::Invariant/);
assert.match(graph, /while and invariant lt idx n:[\s\S]*set duplicate is_some found[\s\S]*set found some edge[\s\S]*::Duplicate[\s\S]*::Missing[\s\S]*::Found edge/);
assert.match(graph, /let target_matches %bool match to:\s*Option::None: true\s*Option::Some path: string::eq edge\.to path[\s\S]*let matches and \(eq edge\.span span\) and \(string::eq edge\.from from\) target_matches/);
assert.match(graph, /selfhost_module_graph_import_edge_exact %fn &SelfhostModuleGraph fn str fn SelfhostSourceSpan[^\n]*\n\s*import_edge graph from none span/);
assert.match(graph, /selfhost_module_graph_import_edge_exact %fn &SelfhostModuleGraph fn str fn str fn SelfhostSourceSpan[^\n]*\n\s*import_edge graph from \(some to\) span/);
assert.match(graph, /selfhost_module_graph_import_edge_exact %fn &SelfhostModuleGraph fn str fn str fn &SelfhostImportRecord[\s\S]*selfhost_import_record_span record/);
assert.match(graph, /let found %bool match selfhost_module_graph_import_edge_exact[\s\S]*let missing %bool match selfhost_module_graph_import_edge_exact[\s\S]*let duplicate %bool match selfhost_module_graph_import_edge_exact/);

console.log("selfhost qualified import origin prerequisite contract passed");
