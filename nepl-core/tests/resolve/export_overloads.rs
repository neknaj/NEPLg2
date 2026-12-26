use nepl_core::diagnostic_codes::{DiagnosticCode, ResolveDiagnosticCode};
use nepl_core::module_graph::{ModuleGraph, ModuleGraphBuilder, ModuleGraphError, ModuleId};
use nepl_core::resolve::{
    build_visible_map, collect_defs, compose_exports, resolve_imports, DefId, DefTable,
    ModuleDefinitions, ResolvedGraph,
};
use std::fs;

fn graph(files: &[(&str, &str)]) -> ModuleGraph {
    let dir = tempfile::tempdir().unwrap();
    for (file, source) in files {
        fs::write(dir.path().join(file), source).unwrap();
    }
    ModuleGraphBuilder::new(dir.path().to_path_buf())
        .build(&dir.path().join("main.nepl"))
        .unwrap()
}

fn module(g: &ModuleGraph, file: &str) -> ModuleId {
    g.nodes
        .iter()
        .find(|node| node.path.ends_with(file))
        .unwrap()
        .id
}

fn resolve(g: &ModuleGraph) -> (DefTable, ModuleDefinitions, ResolvedGraph) {
    let defs = collect_defs(g);
    let exports = ModuleGraphBuilder::build_exports(g).unwrap();
    let composed = compose_exports(&defs, &exports);
    let resolved = resolve_imports(g, &composed);
    (defs, composed, resolved)
}

fn ids(defs: &ModuleDefinitions, module: ModuleId, name: &str) -> Vec<DefId> {
    defs[&module][name].iter().map(|d| d.id).collect()
}

#[test]
fn overload_set_survives_renaming_and_selective_import() {
    let g = graph(&[
        ("main.nepl", "#import \"./facade\" as { selected as read }\n"),
        ("facade.nepl", "pub #import \"./lib\" as { pick as selected }\n"),
        ("lib.nepl", "pub fn pick %fn i32 i32 \\x: x\npub fn pick %fn bool bool \\x: x\nfn pick %fn str str \\s: s\n"),
    ]);
    let root = module(&g, "main.nepl");
    let lib = module(&g, "lib.nepl");
    let facade = module(&g, "facade.nepl");
    let (defs, composed, resolved) = resolve(&g);
    let expected = ids(&defs.defs, lib, "pick");
    assert_eq!(expected.len(), 2);
    assert_ne!(expected[0], expected[1]);
    assert_eq!(ids(&composed, facade, "selected"), expected);
    assert!(!composed[&facade].contains_key("pick"));
    let (visible, diagnostics) = build_visible_map(&defs, &resolved);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(ids(&visible, root, "read"), expected);
    assert!(visible[&root]["read"].iter().all(|def| def.module == lib));
    assert!(!visible[&root].contains_key("selected"));
}

#[test]
fn parent_and_child_reserve_distinct_file_ids_at_identical_offsets() {
    let g = graph(&[
        (
            "main.nepl",
            "pub fn pick %fn i32 i32 \\x: x\npub #import \"./child\" as *\n",
        ),
        ("child.nepl", "pub fn pick %fn bool bool \\x: x\n"),
    ]);
    let root = module(&g, "main.nepl");
    let (defs, exports, resolved) = resolve(&g);
    let candidates = ids(&exports, root, "pick");
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].start, candidates[1].start);
    assert_ne!(candidates[0].file_id, candidates[1].file_id);
    let (visible, diagnostics) = build_visible_map(&defs, &resolved);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(ids(&visible, root, "pick"), candidates);
}

#[test]
fn reexport_diamond_retains_each_definition_once_per_visible_name() {
    let g = graph(&[
        ("main.nepl", "pub #import \"./a\" as *\npub #import \"./b\" as *\npub #import \"./lib\" as { pick as other }\n"),
        ("a.nepl", "pub #import \"./lib\" as *\n"),
        ("b.nepl", "pub #import \"./lib\" as *\n"),
        ("lib.nepl", "pub fn pick %fn i32 i32 \\x: x\npub fn pick %fn bool bool \\x: x\n"),
    ]);
    let root = module(&g, "main.nepl");
    let (defs, exports, resolved) = resolve(&g);
    let expected = ids(&defs.defs, module(&g, "lib.nepl"), "pick");
    assert_eq!(ids(&exports, root, "pick"), expected);
    assert_eq!(ids(&exports, root, "other"), expected);
    let (visible, diagnostics) = build_visible_map(&defs, &resolved);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(ids(&visible, root, "pick"), expected);
    assert_eq!(ids(&visible, root, "other"), expected);
}

#[test]
fn signatures_distinguish_effect_result_and_bounds() {
    let g = graph(&[(
        "main.nepl",
        r#"pub fn pick %fn i32 i32 \x: x
pub fn pick %fn i32 bool \x: true
pub fn pick %impure fn i32 i32 \x: x
pub fn pick <.T: Copy> %fn .T .T \x: x
pub fn pick <.U: Clone> %fn .U .U \x: x
"#,
    )]);
    let exports = ModuleGraphBuilder::build_exports(&g).unwrap();
    assert_eq!(exports.map[&module(&g, "main.nepl")]["pick"].len(), 5);
}

#[test]
fn duplicate_signature_ignores_locations_parameter_names_and_generic_renaming() {
    for source in [
        "pub fn pick %fn i32 i32 \\x: x\npub fn pick %fn i32 i32 \\different: 1\n",
        "pub fn pick <.T: Copy> %fn &.T .T \\x: *x\npub fn pick <.U: Copy> %fn &.U .U \\y: *y\n",
        "pub struct pick:\n    value %i32\npub fn pick %fn i32 i32 \\x: x\n",
    ] {
        let g = graph(&[("main.nepl", source)]);
        assert!(
            matches!(ModuleGraphBuilder::build_exports(&g),Err(ModuleGraphError::DuplicateExport(name)) if name == "pick")
        );
    }
}

#[test]
fn ambiguous_open_import_points_to_both_declarations() {
    let g = graph(&[
        ("main.nepl", "#import \"./a\" as *\n#import \"./b\" as *\n"),
        ("a.nepl", "pub fn pick %fn i32 i32 \\x: x\n"),
        ("b.nepl", "pub fn pick %fn i32 i32 \\y: y\n"),
    ]);
    let (defs, _, resolved) = resolve(&g);
    let (_, diagnostics) = build_visible_map(&defs, &resolved);
    let [diag] = diagnostics.as_slice() else {
        panic!("{diagnostics:?}")
    };
    assert_eq!(
        diag.code,
        DiagnosticCode::Resolve(ResolveDiagnosticCode::ImportAmbiguous)
    );
    assert_eq!(diag.secondary.len(), 1);
    assert_ne!(diag.primary.span.file_id, diag.secondary[0].span.file_id);
    assert!(diag.helps.iter().any(|help| help.contains("lib::pick")));
}

#[test]
fn increasingly_local_signatures_shadow_only_the_matching_overload() {
    let g = graph(&[
        ("main.nepl", "#import \"./low\" as *\n#import \"./mid\" as { pick }\n#import \"./mid\" as { pick }\npub fn pick %fn i32 i32 \\x: x\n"),
        ("low.nepl", "pub fn pick %fn i32 i32 \\x: x\npub fn pick %fn bool bool \\x: x\npub fn pick %fn str str \\x: x\n"),
        ("mid.nepl", "pub fn pick %fn i32 i32 \\x: x\npub fn pick %fn bool bool \\x: x\n"),
    ]);
    let root = module(&g, "main.nepl");
    let (defs, _, resolved) = resolve(&g);
    let mid = module(&g, "mid.nepl");
    let low = module(&g, "low.nepl");
    let (visible, diagnostics) = build_visible_map(&defs, &resolved);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        ids(&visible, root, "pick"),
        vec![
            ids(&defs.defs, root, "pick")[0],
            ids(&defs.defs, mid, "pick")[1],
            ids(&defs.defs, low, "pick")[2],
        ]
    );
}

#[test]
fn public_alias_preserves_its_private_targets_overload_constraints() {
    let source = "fn internal %fn i32 i32 \\x: x\nfn internal %fn bool bool \\x: x\npub fn pick @internal;\npub fn pick %fn str str \\x: x\n";
    let g = graph(&[("main.nepl", source)]);
    let exports = ModuleGraphBuilder::build_exports(&g).unwrap();
    let names = &exports.map[&module(&g, "main.nepl")];
    assert_eq!(names["pick"].len(), 2);
    assert!(!names.contains_key("internal"));
    let duplicate = format!("{source}pub fn pick %fn bool bool \\y: y\n");
    let g = graph(&[("main.nepl", &duplicate)]);
    assert!(
        matches!(ModuleGraphBuilder::build_exports(&g),Err(ModuleGraphError::DuplicateExport(name)) if name == "pick")
    );
}
