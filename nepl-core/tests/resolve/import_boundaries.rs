use super::*;

const LOCAL: &str = "#indent 4\npub fn local_value %fn void i32 \\void:\n    10\n";
const OTHER: &str = "#indent 4\npub fn foreign_value %fn void i32 \\void:\n    20\n";
const MAIN: &str = r#"#entry main
#indent 4
#no_prelude
#import "b/types" as other
#import "a/nested/use" as *
fn main %fn void i32 \void:
    read_local
"#;

fn pair(body: &str) -> (nepl_core::ast::Module, SourceMap) {
    load_virtual_sources(
        MAIN,
        &[
            ("a/nested/use.nepl", body),
            ("a/types.nepl", LOCAL),
            ("b/types.nepl", OTHER),
        ],
    )
}

#[test]
fn a_qualified_function_remains_visible_beside_a_local_of_the_same_name() {
    let main = r#"#entry main
#indent 4
#no_prelude
#import "a/types" as data

fn main %fn void i32 \void:
    let local_value 1
    data::local_value
"#;
    let sources = [("a/types.nepl", LOCAL)];
    let (hir, source_map) = typecheck_virtual(main, &sources);
    let id = source_file_id(&source_map, "a/types.nepl");
    let expected = def_id_for_name(&source_map, id, "local_value");
    assert_eq!(entry_call_def_id_at(&hir, 1), Some(expected));

    let (module, source_map) = load_virtual_sources(main, &sources);
    let trace =
        nepl_core::name_trace::NameResolutionTrace::analyze(&module, Some(&source_map), true);
    let reference = trace
        .refs
        .iter()
        .find(|r| r.name == "data::local_value")
        .unwrap();
    assert_eq!(
        trace.defs[reference.resolved_def_id.unwrap()].def_id,
        Some(expected)
    );
}

#[test]
fn name_trace_uses_import_aliases_and_excludes_inaccessible_definitions() {
    let main = r#"#entry main
#indent 4
#no_prelude
#import "a/types" as { local_value as visible }
#import "b/types" as data
fn main %fn void i32 \void:
    visible;
    local_value;
    data::hidden;
    foreign_value;
    data::foreign_value
"#;
    let other = format!("{OTHER}fn hidden %fn void i32 \\void:\n    2\n");
    let (module, source_map) =
        load_virtual_sources(main, &[("a/types.nepl", LOCAL), ("b/types.nepl", &other)]);
    let trace =
        nepl_core::name_trace::NameResolutionTrace::analyze(&module, Some(&source_map), true);
    let lookup = |name: &str| {
        trace
            .refs
            .iter()
            .find(|r| r.name == name)
            .unwrap()
            .resolved_def_id
            .map(|id| trace.defs[id].name.as_str())
    };
    assert_eq!(lookup("visible"), Some("local_value"));
    assert_eq!(lookup("local_value"), None);
    assert_eq!(lookup("data::hidden"), None);
    assert_eq!(lookup("foreign_value"), None);
    assert_eq!(lookup("data::foreign_value"), Some("foreign_value"));
}

#[test]
fn name_trace_uses_the_previous_value_in_an_initializer_and_omits_discards() {
    let main = r#"#entry main
#indent 4
#no_prelude
fn ignore %fn i32 i32 \_:
    0
fn main %fn void i32 \void:
    let x 1
    let _ ignore x
    let x x
    let mut x x
    x
"#;
    let (module, source_map) = load_virtual_sources(main, &[]);
    let trace =
        nepl_core::name_trace::NameResolutionTrace::analyze(&module, Some(&source_map), true);
    let defs: Vec<_> = trace
        .defs
        .iter()
        .filter(|d| d.name == "x")
        .map(|d| d.id)
        .collect();
    assert_eq!(defs.len(), 3);
    let refs: Vec<_> = trace
        .refs
        .iter()
        .filter(|r| r.name == "x")
        .map(|r| r.resolved_def_id.unwrap())
        .collect();
    assert_eq!(refs, [defs[0], defs[0], defs[1], defs[2]]);
    assert!(trace.defs.iter().all(|d| d.name != "_"));
    assert!(trace.refs.iter().all(|r| r.name != "_"));
}

#[test]
fn relative_open_import_is_scoped_to_the_importing_directory() {
    let (module, source_map) = pair(
        r#"#indent 4
#import "../types" as *
pub fn read_local %fn void i32 \void:
    local_value
"#,
    );
    let resolution = ImportResolution::from_module(&module, Some(&source_map));
    let source = source_file_id(&source_map, "a/nested/use.nepl");
    let local = source_file_id(&source_map, "a/types.nepl");
    let other = source_file_id(&source_map, "b/types.nepl");
    assert!(resolution.binding_is_visible_unqualified(source, "local_value", local, "local_value"));
    assert!(!resolution.binding_is_visible_unqualified(
        source,
        "foreign_value",
        other,
        "foreign_value"
    ));
}

#[test]
fn a_qualified_import_cannot_expose_an_unrelated_module_with_the_same_filename() {
    let (module, source_map) = pair(
        r#"#indent 4
#import "../types" as data
pub fn read_local %fn void i32 \void:
    data::foreign_value
"#,
    );
    let result = nepl_core::typecheck::typecheck(
        &module,
        CompileTarget::Wasm,
        BuildProfile::Debug,
        Some(&source_map),
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code.as_str() == "resolve.identifier.undefined"),
        "{:#?}",
        result.diagnostics
    );
}

#[test]
fn a_merge_reexport_exposes_only_the_resolved_module_even_if_already_loaded() {
    let main = MAIN.replace(
        "#import \"b/types\" as other",
        "#import \"a/types\" as local\n#import \"b/types\" as other",
    );
    let (module, source_map) = load_virtual_sources(
        &main,
        &[
            ("a/nested/use.nepl", "#indent 4\npub #import \"../types\" as @merge\npub fn read_local %fn void i32 \\void:\n    local_value\n"),
            ("a/types.nepl", LOCAL),
            ("b/types.nepl", OTHER),
        ],
    );
    let resolution = ImportResolution::from_module(&module, Some(&source_map));
    let root = source_file_id(&source_map, "main.nepl");
    let local = source_file_id(&source_map, "a/types.nepl");
    let other = source_file_id(&source_map, "b/types.nepl");
    assert!(resolution.binding_is_visible_unqualified(root, "local_value", local, "local_value"));
    assert!(!resolution.binding_is_visible_unqualified(
        root,
        "foreign_value",
        other,
        "foreign_value"
    ));
}

#[test]
fn relative_imports_use_the_source_directory_even_without_loader_metadata() {
    let source = "#no_prelude\n#import \"../types\" as data\n";
    let mut map = SourceMap::new();
    let id = map.add(r"C:\project\a\nested\main.nepl", source.to_string());
    let parsed = parser::parse_tokens(id, lexer::lex(id, source));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.module.unwrap();
    map.add("C:/project/b/types.nepl", OTHER.to_string());
    let names = |map: &SourceMap| {
        ImportResolution::from_module(&module, Some(map))
            .qualified_lookup_names(id.0, "data", "local_value")
            .unwrap_or_default()
    };
    assert!(names(&map).is_empty());
    let local = map.add("C:/project/a/types.nepl", LOCAL.to_string());
    assert_eq!(names(&map), vec![(local.0, "local_value".to_string())]);
}

const MERGED: [(&str, &str); 4] = [
    (
        "lib.nepl",
        r#"#import "./a" as @merge
#import "./b" as @merge
fn base %fn i32 i32 \n: n
pub fn run %fn i32 i32 \n: first n
"#,
    ),
    (
        "a.nepl",
        r#"#import "./leaf" as @merge
fn first %fn i32 i32 \n: nested n
"#,
    ),
    (
        "b.nepl",
        r#"fn second %fn i32 i32 \n: base n
"#,
    ),
    (
        "leaf.nepl",
        r#"fn nested %fn i32 i32 \n: second n
"#,
    ),
];

#[test]
fn merge_files_share_private_declarations_in_both_directions() {
    let src = r#"#entry main
#no_prelude
#import "lib" as lib
fn main %fn void i32 \void: lib::run 19
"#;
    typecheck_virtual(src, &MERGED);
    let (module, map) = load_virtual_sources(src, &MERGED);
    let trace = nepl_core::name_trace::NameResolutionTrace::analyze(&module, Some(&map), false);
    for name in ["base", "first", "second", "nested"] {
        let reference = trace.refs.iter().find(|r| r.name == name).unwrap();
        let definition = trace.defs.iter().find(|d| d.name == name).unwrap();
        assert_eq!(reference.candidate_def_ids, [definition.id], "{name}");
    }
}

#[test]
fn importing_a_module_does_not_expose_its_private_parts() {
    for (mode, call) in [
        ("*", "first 19"),
        ("lib", "lib::base 19"),
        ("lib", "lib::nested 19"),
    ] {
        let src = format!("#entry main\n#no_prelude\n#import \"lib\" as {mode}\nfn main %fn void i32 \\void: {call}\n");
        let (module, map) = load_virtual_sources(&src, &MERGED);
        let result = nepl_core::typecheck::typecheck(
            &module,
            CompileTarget::Wasm,
            BuildProfile::Debug,
            Some(&map),
        );
        let errors = result
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert!(!errors.is_empty(), "{src}");
        assert!(
            errors.iter().all(|d| d.primary.span.file_id.0 == 0),
            "{src}: {errors:#?}"
        );
    }
}

#[test]
fn distinct_modules_can_share_a_part_without_sharing_all_declarations() {
    let src = r#"#entry main
#no_prelude
#import "left" as l
#import "right" as r
fn main %fn void i32 \void: r::value l::value 5
"#;
    let files = [
        ("left.nepl", "#import \"./shared\" as @merge\nfn unique %fn i32 i32 \\x: x\npub fn value %fn i32 i32 \\x: common unique x\n"),
        ("right.nepl", "#import \"./shared\" as @merge\npub fn value %fn i32 i32 \\x: common x\n"),
        ("shared.nepl", "fn common %fn i32 i32 \\x: x\n"),
    ];
    typecheck_virtual(src, &files);
    let (module, map) = load_virtual_sources(src, &files);
    let resolution = ImportResolution::from_module(&module, Some(&map));
    let id = |suffix: &str| source_file_id(&map, suffix);
    assert!(resolution.same_module(id("left.nepl"), id("shared.nepl")));
    assert!(resolution.same_module(id("right.nepl"), id("shared.nepl")));
    assert!(!resolution.same_module(id("left.nepl"), id("right.nepl")));
}

#[test]
fn merged_type_arities_do_not_depend_on_sibling_order() {
    let src = r#"#entry main
#no_prelude
#import "lib" as *
fn invoke %fn &Parcel i32 fn i32 i32 \item\y: read item y
fn main %fn void i32 \void:
    let item %Parcel i32 Parcel 7
    invoke &item 19
"#;
    for (a, b) in [("table", "ops"), ("ops", "table")] {
        let parent = format!(
            r#"#import "./{a}" as @merge
#import "./{b}" as @merge
struct Root<.T>:
    data %.T
pub fn read %fn &Parcel i32 fn i32 i32 \item\y:
    let root Root y
    local_read item &root y
"#
        );
        let files = [
            ("lib.nepl", parent.as_str()),
            ("table.nepl", "pub struct Parcel<.T>:\n    value %.T\n"),
            ("ops.nepl", "#import \"./nested\" as @merge\n"),
            (
                "nested.nepl",
                r#"fn local_read %fn &Parcel i32 fn &Root i32 fn i32 i32 \item\root\y: y
"#,
            ),
        ];
        typecheck_virtual(src, &files);
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let entry = dir.path().join("main.nepl");
        std::fs::write(&entry, src).unwrap();
        nepl_core::loader::Loader::new(dir.path().to_path_buf())
            .load(&entry)
            .unwrap();
    }
}

#[test]
fn a_missing_qualifier_never_selects_an_unqualified_binding() {
    let cases = [
        ("finish Other::Open 2", "Other::Open"),
        ("2 |> Other::Open |> finish", "Other::Open"),
        ("apply @Other::Open", "Other::Open"),
        ("Other::read 2", "Other::read"),
        ("Other::zero", "Other::zero"),
        ("read (Other::read 2)", "Other::read"),
        ("let n %i32 Other::read 2\n    n", "Other::read"),
        ("Other::value", "Other::value"),
        ("Other::Ticket::Open 2 |> finish", "Other::Ticket::Open"),
        ("Ticket::Missing 2 |> finish", "Ticket::Missing"),
        ("finish Ticket::Open 2", ""),
        ("finish Open 2", ""),
        ("apply @Ticket::Open", ""),
        ("2 |> Ticket::Open |> finish", ""),
        ("read 2", ""),
    ];
    for imports in ["", "#import \"a/types\" as data"] {
        for (expression, unresolved) in cases {
            let main = format!(
                r#"#entry main
#target core
#no_prelude
{imports}
enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket: 1
fn apply %fn fn i32 Ticket i32 \make: finish make 1
fn read %fn i32 i32 \x: x
fn zero %fn void i32 \void: 0

fn main %fn void i32 \void:
    let value 0
    {expression}
"#
            );
            let (module, sources) = load_virtual_sources(&main, &[("a/types.nepl", LOCAL)]);
            let result = nepl_core::typecheck::typecheck(
                &module,
                CompileTarget::Wasm,
                BuildProfile::Debug,
                Some(&sources),
            );
            let mut errors = result
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error);
            let first = errors.next();
            if unresolved.is_empty() {
                assert!(first.is_none(), "{imports} {expression}: {first:?}");
                continue;
            }
            let error = first.unwrap_or_else(|| panic!("accepted {imports} {expression}"));
            assert_eq!(
                error.code,
                DiagnosticCode::Resolve(ResolveDiagnosticCode::IdentifierUndefined),
                "{imports} {expression}: {error:?}"
            );
            assert!(
                errors.next().is_none(),
                "{imports} {expression}: {:?}",
                result.diagnostics
            );
            let start = main.rfind(unresolved).unwrap() as u32;
            let file = FileId(source_file_id(&sources, "main.nepl"));
            assert_eq!(
                error.primary.span,
                Span::new(file, start, start + unresolved.len() as u32),
                "{imports} {expression}"
            );
        }
    }
}
