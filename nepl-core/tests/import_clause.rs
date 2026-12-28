use nepl_core::diagnostic::Diagnostic;
use nepl_core::diagnostic_codes::DiagnosticCode;
use nepl_core::error::CoreError;
use nepl_core::loader::{Loader, LoaderError};
use nepl_core::{compile_module_with_source_map, CompileOptions, CompileTarget};
use std::path::PathBuf;

const DEP: &str = r#"
#indent 4
#no_prelude

#import "dep2" as *

pub fn allowed %fn void i32 \void:
    41

fn hidden %fn void i32 \void:
    7
"#;

const DEP2: &str = r#"
#indent 4
#no_prelude

pub fn leaked %fn void i32 \void:
    99
"#;

const FACADE: &str = r#"
#indent 4
#no_prelude

#import "dep" as @merge
"#;

const PUB_OPEN_FACADE: &str = r#"
#indent 4
#no_prelude

pub #import "dep2" as *
"#;

const PUB_SELECTIVE_FACADE: &str = r#"
#indent 4
#no_prelude

pub #import "dep2" as { leaked as exposed }
"#;

fn compile_with_dep(main: &str) -> Result<(), CoreError> {
    compile_with_virtual_sources(
        main,
        &[
            ("dep.nepl", DEP),
            ("dep2.nepl", DEP2),
            ("facade.nepl", FACADE),
            ("pub_open_facade.nepl", PUB_OPEN_FACADE),
            ("pub_selective_facade.nepl", PUB_SELECTIVE_FACADE),
        ],
    )
}

fn compile_with_virtual_sources(main: &str, sources: &[(&str, &str)]) -> Result<(), CoreError> {
    wasm_with_virtual_sources(main, sources).map(|_| ())
}

fn wasm_with_virtual_sources(main: &str, sources: &[(&str, &str)]) -> Result<Vec<u8>, CoreError> {
    let mut loader = Loader::new(PathBuf::from("virtual_std"));
    let mut provider = |path: &PathBuf| match path.file_name().and_then(|name| name.to_str()) {
        Some(file_name) => sources
            .iter()
            .find_map(|(name, source)| {
                if *name == file_name {
                    Some((*source).to_string())
                } else {
                    None
                }
            })
            .ok_or_else(|| LoaderError::Io(format!("missing virtual source: {:?}", path))),
        _ => Err(LoaderError::Io(format!(
            "missing virtual source: {:?}",
            path
        ))),
    };
    let loaded = loader
        .load_inline_with_provider(PathBuf::from("main.nepl"), main.to_string(), &mut provider)
        .expect("load virtual sources");
    let module = loaded.module;
    let source_map = loaded.source_map;
    compile_module_with_source_map(
        module,
        Some(&source_map),
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    )
    .map(|artifact| artifact.wasm)
}

fn expect_compile_err(main: &str) -> Vec<Diagnostic> {
    let Err(CoreError::Diagnostics(diags)) = compile_with_dep(main) else {
        panic!("expected diagnostics");
    };
    diags
}

fn assert_undefined_identifier(diags: &[Diagnostic]) {
    assert!(
        diags.iter().any(|diag| diag.code
            == DiagnosticCode::Resolve(
                nepl_core::diagnostic_codes::ResolveDiagnosticCode::IdentifierUndefined
            )),
        "expected undefined identifier diagnostic, got {:?}",
        diags
    );
}

#[test]
fn entry_and_function_aliases_observe_import_visibility_and_renaming() {
    use nepl_core::diagnostic_codes::ResolveDiagnosticCode;

    for (clause, name, visible) in [
        ("*", "allowed", true),
        ("*", "hidden", false),
        ("*", "leaked", false),
        ("dep", "allowed", false),
        ("{ allowed as exposed }", "allowed", false),
        ("{ allowed as exposed }", "exposed", true),
    ] {
        let header = format!("#target core\n#no_prelude\n#import \"dep\" as {clause}\n");
        for (src, code) in [
            (
                format!("#entry {name}\n{header}"),
                ResolveDiagnosticCode::EntryFunctionMissingOrAmbiguous,
            ),
            (
                format!("#entry main\n{header}fn main {name};\n"),
                ResolveDiagnosticCode::AliasTargetNotFound,
            ),
        ] {
            if visible {
                compile_with_dep(&src).unwrap_or_else(|e| panic!("{src}\n{e:?}"));
            } else {
                let ds = expect_compile_err(&src);
                assert!(ds.iter().any(|d| d.code == DiagnosticCode::Resolve(code)), "{src}\n{ds:?}");
            }
        }
    }
}

fn run_pure_entry(wasm: &[u8]) -> i32 {
    use wasmi::{Engine, Linker, Module, Store};

    let engine = Engine::default();
    let mut store = Store::new(&engine, ());
    let module = Module::new(&engine, wasm).unwrap();
    let instance = Linker::new(&engine).instantiate(&mut store, &module).unwrap()
        .start(&mut store).unwrap();
    let main = instance.get_typed_func::<(), i32>(&store, "main").unwrap();
    main.call(&mut store, ()).unwrap()
}

#[test]
fn entry_and_function_aliases_retain_the_local_definition_without_its_byte_offset() {
    for (name, clause) in [("start", "*"), ("run", "{ run as start }")] {
        let other = format!("#no_prelude\npub fn {name} %fn void i32 \\void: 9\n");
        for (entry, decl) in [
            ("start", ""),
            ("main", "fn main start;\n"),
            ("main", "fn main %fn void i32 \\void: start\n"),
        ] {
            let source = format!(
                "#entry {entry}\n#target core\n#no_prelude\n#import \"other\" as {clause}\nfn start %fn void i32 \\void: 7\n{decl}"
            );
            let compile = |source: &str| {
                wasm_with_virtual_sources(source, &[("other.nepl", &other)])
                    .unwrap_or_else(|e| panic!("{source}\n{e:?}"))
            };
            let original = compile(&source);
            let edited = compile(&format!("// 位置の移動\n{source}"));
            assert_eq!(original, edited);
            assert_eq!(run_pure_entry(&edited), 7);
        }
    }
}

#[test]
fn entry_and_function_aliases_retain_imported_overloads_with_different_bounds() {
    let other = r#"#no_prelude
pub trait Number:
    fn count %fn Self i32 \_: 0
impl Number for i32:
    fn count %fn i32 i32 \n: n
pub fn rank <.T: Number> %fn .T i32 \_: 7
"#;
    for (alias, name) in [("", "rank"), ("fn score rank;", "score")] {
        for (argument, expected) in [("1", 7), ("true", 9)] {
            let source = format!(r#"#entry main
#target core
#no_prelude
#import "other" as *
trait Flag:
    fn test %fn Self i32 \_: 0
impl Flag for bool:
    fn test %fn bool i32 \b: if b 1 0
fn rank <.T: Flag> %fn .T i32 \_: 9
{alias}
fn main %fn void i32 \void: {name} {argument}
"#);
            let wasm = wasm_with_virtual_sources(&source, &[("other.nepl", other)])
                .unwrap_or_else(|e| panic!("{source}\n{e:?}"));
            assert_eq!(run_pure_entry(&wasm), expected, "{source}");
        }
    }
}

#[test]
fn entry_and_function_aliases_do_not_choose_between_distinct_imports_by_order() {
    use nepl_core::diagnostic_codes::{ResolveDiagnosticCode, TypeDiagnosticCode};

    let first = "#no_prelude\npub fn start %fn void i32 \\void: 7\n";
    let second = "#no_prelude\npub fn start %fn void i32 \\void: 9\n";
    let ambiguous = DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous);
    for (left, right) in [("first", "second"), ("second", "first")] {
        for (declarations, expected) in [
            ("fn main %fn void i32 \\void: start", ambiguous),
            ("fn run start;\nfn main %fn void i32 \\void: run", ambiguous),
            (
                "fn main start;",
                DiagnosticCode::Resolve(ResolveDiagnosticCode::EntryFunctionMissingOrAmbiguous),
            ),
        ] {
            let source = format!(
                "#entry main\n#target core\n#no_prelude\n#import \"{left}\" as *\n#import \"{right}\" as *\n{declarations}\n"
            );
            let result = compile_with_virtual_sources(
                &source, &[("first.nepl", first), ("second.nepl", second)],
            );
            let Err(CoreError::Diagnostics(diagnostics)) = result else {
                panic!("expected an ambiguity diagnostic for {source}");
            };
            assert!(
                diagnostics.iter().any(|d| d.code == expected),
                "{source}\n{diagnostics:?}"
            );
        }
    }
}

#[test]
fn alias_import_hides_unqualified_symbols_but_keeps_qualified_access() {
    let unqualified = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as dep

fn main %fn void i32 \void:
    allowed
"#;
    let diags = expect_compile_err(unqualified);
    assert_undefined_identifier(&diags);

    let qualified = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as dep

fn main %fn void i32 \void:
    dep::allowed
"#;
    compile_with_dep(qualified).expect("qualified alias import should compile");

    let private_qualified = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as dep

fn main %fn void i32 \void:
    dep::hidden
"#;
    let diags = expect_compile_err(private_qualified);
    assert_undefined_identifier(&diags);
}

#[test]
fn alias_import_follows_merge_facade_for_qualified_access() {
    let through_facade = r#"
#entry main
#indent 4
#no_prelude

#import "facade" as facade

fn main %fn void i32 \void:
    facade::allowed
"#;
    compile_with_dep(through_facade).expect("qualified facade import should expose merged symbols");

    let non_merge_transitive = r#"
#entry main
#indent 4
#no_prelude

#import "facade" as facade

fn main %fn void i32 \void:
    facade::leaked
"#;
    let diags = expect_compile_err(non_merge_transitive);
    assert_undefined_identifier(&diags);
}

#[test]
fn alias_import_follows_pub_open_reexports_for_qualified_access() {
    let reexported = r#"
#entry main
#indent 4
#no_prelude

#import "pub_open_facade" as facade

fn main %fn void i32 \void:
    facade::leaked
"#;
    compile_with_dep(reexported).expect("qualified alias import should expose pub open reexports");

    let private_transitive = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as dep

fn main %fn void i32 \void:
    dep::leaked
"#;
    let diags = expect_compile_err(private_transitive);
    assert_undefined_identifier(&diags);
}

#[test]
fn alias_import_preserves_pub_selective_reexport_aliases() {
    let aliased = r#"
#entry main
#indent 4
#no_prelude

#import "pub_selective_facade" as facade

fn main %fn void i32 \void:
    facade::exposed
"#;
    compile_with_dep(aliased)
        .expect("qualified alias import should expose selected pub reexport aliases");

    let original = r#"
#entry main
#indent 4
#no_prelude

#import "pub_selective_facade" as facade

fn main %fn void i32 \void:
    facade::leaked
"#;
    let diags = expect_compile_err(original);
    assert_undefined_identifier(&diags);
}

#[test]
fn alias_qualified_call_survives_same_name_facade_wrapper() {
    let implementation = r#"
#indent 4
#no_prelude

pub fn scan %fn i32 i32 \x:
    x
"#;
    let facade = r#"
#indent 4
#no_prelude

#import "impls" as impls

pub fn scan %fn i32 i32 \x:
    impls::scan x
"#;
    let main = r#"
#entry main
#indent 4
#no_prelude

#import "facade_same" as *

fn main %fn void i32 \void:
    scan 40
"#;
    compile_with_virtual_sources(
        main,
        &[("impls.nepl", implementation), ("facade_same.nepl", facade)],
    )
    .expect("facade wrapper should keep alias-qualified access to same-name implementation");
}

#[test]
fn alias_qualified_enum_match_arm_uses_its_exported_enum() {
    let dependency = r#"
#indent 4
#no_prelude

pub enum E:
    A <i32>
    B

pub fn make %fn void E \void:
    E::A 42
"#;
    let main = r#"
#entry main
#indent 4
#no_prelude

#import "enum_dep" as dep

fn main %fn void i32 \void:
    let value dep::make
    match value:
        dep::E::A v:
            v
        dep::E::B:
            0
"#;
    compile_with_virtual_sources(main, &[("enum_dep.nepl", dependency)])
        .expect("alias-qualified enum match arms should resolve through their exported type");
}

#[test]
fn resolved_extern_survives_private_functions_with_the_same_name() {
    use wasmi::{Caller, Engine, Linker, Module, Store};

    let private = r#"#no_prelude
fn stop %fn bool fn i32 bool \value\reason: value
pub fn generate %fn i32 i32 \value:
    if stop true 0 value 0
"#;
    for name in ["stop", "stopped"] {
        for (wrapper, call) in [
            ("", "stop value 7"),
            ("", "let f @stop\n    f value 7"),
            (r"fn relay <.T> %impure fn .T i32 \_: stop 7 7", "relay value"),
        ] {
            let src = format!(
                r#"#entry main
#target core
#no_prelude
#import "./private" as other
#extern "test" "{name}" fn stop %impure fn i32 impure fn i32 i32
{wrapper}
fn main %impure fn void i32 \void:
    let value other::generate 7
    {call}
"#
            );
            let wasm = wasm_with_virtual_sources(&src, &[("private.nepl", private)])
                .unwrap_or_else(|e| panic!("{src}\n{e:?}"));
            let engine = Engine::default();
            let mut store = Store::new(&engine, Vec::<(i32, i32)>::new());
            let mut linker = Linker::new(&engine);
            linker
                .func_wrap(
                    "test",
                    name,
                    |mut caller: Caller<'_, Vec<(i32, i32)>>, a: i32, b: i32| {
                        caller.data_mut().push((a, b));
                        a * b - 7
                    },
                )
                .unwrap();
            let instance = linker
                .instantiate(&mut store, &Module::new(&engine, wasm.as_slice()).unwrap())
                .unwrap()
                .start(&mut store)
                .unwrap();
            let main = instance.get_typed_func::<(), i32>(&store, "main").unwrap();
            assert_eq!(main.call(&mut store, ()).unwrap(), 42, "{src}");
            assert_eq!(store.data(), &[(7, 7)], "{src}");
        }
    }
}

#[test]
fn extern_visibility_controls_imported_abi_symbols() {
    let extern_dep = r#"
#indent 4
#no_prelude

#extern "env" "hidden_tick" fn hidden_tick %fn void i32
pub #extern "env" "public_tick" fn public_tick %fn void i32
"#;
    let facade = r#"
#indent 4
#no_prelude

pub #import "extern_dep" as *
"#;
    let public_main = r#"
#entry main
#indent 4
#no_prelude

#import "extern_facade" as abi

fn main %fn void i32 \void:
    abi::public_tick
"#;
    compile_with_virtual_sources(
        public_main,
        &[
            ("extern_dep.nepl", extern_dep),
            ("extern_facade.nepl", facade),
        ],
    )
    .expect("pub #extern should be visible through pub import facades");

    let private_main = r#"
#entry main
#indent 4
#no_prelude

#import "extern_dep" as abi

fn main %fn void i32 \void:
    abi::hidden_tick
"#;
    let Err(CoreError::Diagnostics(diags)) =
        compile_with_virtual_sources(private_main, &[("extern_dep.nepl", extern_dep)])
    else {
        panic!("expected private extern to remain hidden across imports");
    };
    assert_undefined_identifier(&diags);
}

#[test]
fn default_import_hides_unqualified_symbols_but_keeps_default_alias() {
    let unqualified = r#"
#entry main
#indent 4
#no_prelude

#import "./dep"

fn main %fn void i32 \void:
    allowed
"#;
    let diags = expect_compile_err(unqualified);
    assert_undefined_identifier(&diags);

    let qualified = r#"
#entry main
#indent 4
#no_prelude

#import "./dep"

fn main %fn void i32 \void:
    dep::allowed
"#;
    compile_with_dep(qualified).expect("default alias import should compile");
}

#[test]
fn selective_import_only_exposes_selected_symbols() {
    let allowed = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as { allowed }

fn main %fn void i32 \void:
    allowed
"#;
    compile_with_dep(allowed).expect("selected import should compile");

    let hidden = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as { allowed }

fn main %fn void i32 \void:
    hidden
"#;
    let diags = expect_compile_err(hidden);
    assert_undefined_identifier(&diags);
}

#[test]
fn selective_import_rejects_private_source_symbols() {
    let hidden = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as { hidden }

fn main %fn void i32 \void:
    hidden
"#;
    let diags = expect_compile_err(hidden);
    assert_undefined_identifier(&diags);
}

#[test]
fn selective_import_does_not_leak_transitive_open_imports() {
    let leaked = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as { allowed }

fn main %fn void i32 \void:
    leaked
"#;
    let diags = expect_compile_err(leaked);
    assert_undefined_identifier(&diags);
}

#[test]
fn selective_import_alias_exposes_alias_only() {
    let aliased = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as { allowed as renamed }

fn main %fn void i32 \void:
    renamed
"#;
    compile_with_dep(aliased).expect("selective alias import should compile");

    let original = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as { allowed as renamed }

fn main %fn void i32 \void:
    allowed
"#;
    let diags = expect_compile_err(original);
    assert_undefined_identifier(&diags);
}

#[test]
fn selective_import_glob_follows_module_graph_open_semantics() {
    let src = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as { allowed::* }

fn main %fn void i32 \void:
    allowed
"#;
    compile_with_dep(src).expect("selective glob import should expose imported symbols");
}

#[test]
fn open_import_exposes_unqualified_symbols() {
    let src = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as *

fn main %fn void i32 \void:
    allowed
"#;
    compile_with_dep(src).expect("open import should expose unqualified symbols");
}

#[test]
fn open_import_does_not_expose_private_symbols() {
    let src = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as *

fn main %fn void i32 \void:
    hidden
"#;
    let diags = expect_compile_err(src);
    assert_undefined_identifier(&diags);
}

#[test]
fn open_import_does_not_expose_private_transitive_open_imports() {
    let src = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as *

fn main %fn void i32 \void:
    leaked
"#;
    let diags = expect_compile_err(src);
    assert_undefined_identifier(&diags);
}

#[test]
fn pub_open_import_follows_long_reexport_chain() {
    const CHAIN_A: &str = r#"
#indent 4
#no_prelude

pub #import "chain_b" as *
"#;
    const CHAIN_B: &str = r#"
#indent 4
#no_prelude

pub #import "chain_c" as *
"#;
    const CHAIN_C: &str = r#"
#indent 4
#no_prelude

pub #import "chain_d" as *
"#;
    const CHAIN_D: &str = r#"
#indent 4
#no_prelude

pub fn leaf %fn void i32 \void:
    123
"#;
    let main = r#"
#entry main
#indent 4
#no_prelude

#import "chain_a" as *

fn main %fn void i32 \void:
    leaf
"#;
    compile_with_virtual_sources(
        main,
        &[
            ("chain_a.nepl", CHAIN_A),
            ("chain_b.nepl", CHAIN_B),
            ("chain_c.nepl", CHAIN_C),
            ("chain_d.nepl", CHAIN_D),
        ],
    )
    .expect("public reexport expansion should expose transitive pub open imports");
}

#[test]
fn pub_open_import_preserves_selected_aliases() {
    const CHAIN_A: &str = r#"
#indent 4
#no_prelude

pub #import "chain_b" as *
"#;
    const CHAIN_B: &str = r#"
#indent 4
#no_prelude

pub #import "chain_c" as { leaf as renamed }
"#;
    const CHAIN_C: &str = r#"
#indent 4
#no_prelude

pub fn leaf %fn void i32 \void:
    77
"#;
    let aliased = r#"
#entry main
#indent 4
#no_prelude

#import "chain_a" as *

fn main %fn void i32 \void:
    renamed
"#;
    compile_with_virtual_sources(
        aliased,
        &[
            ("chain_a.nepl", CHAIN_A),
            ("chain_b.nepl", CHAIN_B),
            ("chain_c.nepl", CHAIN_C),
        ],
    )
    .expect("selected alias should propagate through pub open import edges");

    let original = r#"
#entry main
#indent 4
#no_prelude

#import "chain_a" as *

fn main %fn void i32 \void:
    leaf
"#;
    let Err(CoreError::Diagnostics(diags)) = compile_with_virtual_sources(
        original,
        &[
            ("chain_a.nepl", CHAIN_A),
            ("chain_b.nepl", CHAIN_B),
            ("chain_c.nepl", CHAIN_C),
        ],
    ) else {
        panic!("selected alias should not expose original source name");
    };
    assert_undefined_identifier(&diags);
}

#[test]
fn function_return_type_is_resolved_in_the_file_that_declared_it() {
    let helper = r#"#no_prelude
#import "types" as model

pub fn get %fn i32 model::Seat \n: model::seat n
pub fn choose %fn bool fn i32 model::Seat \flag\n: model::seat n
"#;
    let main = r#"#entry main
#target core
#no_prelude
#import "helper" as lib

fn main %fn void i32 \void:
    let item lib::get 8
    let selected lib::choose true item.number
    selected.number
"#;
    compile_with_virtual_sources(
        main,
        &[("types.nepl", NOMINAL_TYPES), ("helper.nepl", helper)],
    )
    .expect("the return type must use the module alias in the helper file");
}

#[test]
fn unknown_return_type_is_underlined_in_the_declaring_module() {
    let helper = r#"#no_prelude
#import "types" as model

pub fn choose %fn bool fn i32 model::Missing \flag\n: model::seat n
"#;
    let main = r#"#entry main
#target core
#no_prelude
#import "helper" as lib

fn main %fn void i32 \void: 0
"#;
    let Err(CoreError::Diagnostics(errors)) = compile_with_virtual_sources(
        main,
        &[("types.nepl", NOMINAL_TYPES), ("helper.nepl", helper)],
    ) else {
        panic!("the missing return type must be diagnosed");
    };
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_undefined_identifier(&errors);
    let span = errors[0].primary.span;
    assert_ne!(span.file_id.0, 0);
    assert_eq!(
        &helper[span.start as usize..span.end as usize],
        "model::Missing"
    );
}

const NOMINAL_TYPES: &str = r#"
#no_prelude
pub struct Seat:
    number %i32

pub enum Slot<.T>:
    Item %.T
    Empty

struct Hidden:
    number %i32

pub fn seat %fn i32 Seat \value: Seat value
pub fn give %fn i32 Slot i32 \value: Slot::Item value
"#;

#[test]
fn qualified_types_use_the_declaration_in_the_importing_file() {
    let other = r#"
#no_prelude
pub struct Key:
    number %i32
"#;
    let helper = r#"
#no_prelude
#import "other" as model
pub fn helper %fn model::Key i32 \key: key.number
pub fn value %fn void i32 \void: helper model::Key 4
"#;
    let main = r#"
#entry main
#target core
#no_prelude
#import "types" as model
#import "helper" as h

struct Envelope:
    item %model::Seat

fn read %fn model::Seat i32 \seat: seat.number

fn main %fn void i32 \void:
    let item Envelope model::seat h::value
    read item.item
"#;
    compile_with_virtual_sources(
        main,
        &[
            ("types.nepl", NOMINAL_TYPES),
            ("other.nepl", other),
            ("helper.nepl", helper),
        ],
    )
    .expect("the same alias in another file must not change this type");
}

#[test]
fn renamed_enum_keeps_its_arity_and_constructor_through_a_public_import() {
    let facade = r#"
#no_prelude
pub #import "types" as { Slot as Room, give as supply }
"#;
    for (imports, name, give) in [
        (
            r#"#import "types" as { Slot as Room, give as supply }"#,
            "Room",
            "supply",
        ),
        (r#"#import "facade" as api"#, "api::Room", "api::supply"),
    ] {
        let main = format!(
            r#"#entry main
#target core
#no_prelude
{imports}

fn read %fn {name} i32 i32 \value:
    match value:
        {name}::Item n: n
        {name}::Empty: 0

fn main %fn void i32 \void:
    let build %fn i32 {name} i32 @{name}::Item
    read build read {give} 6
"#
        );
        compile_with_virtual_sources(
            &main,
            &[("types.nepl", NOMINAL_TYPES), ("facade.nepl", facade)],
        )
        .expect("a renamed enum should retain the arity of its declaration");
    }
}

#[test]
fn unknown_or_hidden_qualified_type_reports_the_name_even_in_an_unused_signature() {
    let hidden_facade = "#no_prelude\n#import \"types\" as *\n";
    for name in [
        "model::Hidden",
        "model::Missing",
        "private_view::Seat",
        "other::Seat",
    ] {
        let main = format!(
            r#"#entry main
#target core
#no_prelude
#import "types" as model
#import "hidden_facade" as private_view

fn read %fn {name} i32 \value: value.number
fn main %fn void i32 \void: 0
"#
        );
        let Err(CoreError::Diagnostics(errors)) = compile_with_virtual_sources(
            &main,
            &[
                ("types.nepl", NOMINAL_TYPES),
                ("hidden_facade.nepl", hidden_facade),
            ],
        ) else {
            panic!("unexpected success for {name}");
        };
        assert_undefined_identifier(&errors);
        assert_eq!(errors.len(), 1, "{errors:?}");
        let span = errors[0].primary.span;
        assert_eq!(&main[span.start as usize..span.end as usize], name);
        assert!(!errors[0].helps.is_empty());
    }
}

#[test]
fn conflicting_imported_type_names_are_not_resolved_by_declaration_order() {
    let other = "#no_prelude\npub struct Key:\n    number %i32\n";
    let a = r#"#import "types" as { Seat as Handle }"#;
    let b = r#"#import "other" as { Key as Handle }"#;
    for (first, second) in [(a, b), (b, a)] {
        let main = format!(
            "#entry main\n#target core\n#no_prelude\n{first}\n{second}\n\nfn read %fn Handle i32 \\value: value.number\nfn main %fn void i32 \\void: 0\n"
        );
        let Err(CoreError::Diagnostics(errors)) = compile_with_virtual_sources(
            &main,
            &[("types.nepl", NOMINAL_TYPES), ("other.nepl", other)],
        ) else {
            panic!("the conflicting aliases must be diagnosed");
        };
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code.as_str(), "resolve.import.ambiguous");
    }
}

#[test]
fn local_type_takes_precedence_over_an_imported_alias() {
    let main = r#"
#entry main
#target core
#no_prelude
#import "types" as { Seat as Local }

struct Local:
    flag %bool

fn read %fn Local i32 \item: if item.flag 9 0

fn main %fn void i32 \void:
    read Local true
"#;
    compile_with_virtual_sources(main, &[("types.nepl", NOMINAL_TYPES)])
        .expect("both annotation and constructor should use the local declaration");
}

#[test]
fn unknown_qualified_type_in_a_binding_does_not_cause_dependent_type_errors() {
    let main = r#"
#entry main
#target core
#no_prelude
#import "types" as model

fn read %fn model::Seat i32 \item: item.number

fn main %fn void i32 \void:
    let item %model::Missing model::seat 6
    read item
"#;
    let Err(CoreError::Diagnostics(errors)) =
        compile_with_virtual_sources(main, &[("types.nepl", NOMINAL_TYPES)])
    else {
        panic!("the unknown type must be diagnosed");
    };
    assert_undefined_identifier(&errors);
    assert_eq!(errors.len(), 1, "{errors:?}");
    let span = errors[0].primary.span;
    assert_eq!(
        &main[span.start as usize..span.end as usize],
        "model::Missing"
    );
}

#[test]
fn qualified_patterns_disambiguate_an_overloaded_scrutinee() {
    for (imports, result, pattern) in [
        ("as model", "model::Slot", "model::Slot::Item"),
        ("as model", "model::Slot", "model::Item"),
        ("as { Slot as Room }", "Room", "Room::Item"),
    ] {
        let main = format!(
            r#"#entry main
#target core
#no_prelude
#import "types" {imports}

fn make %fn i32 {result} i32 \n: {result}::Item n
fn make %fn i32 i32 \n: n

fn main %fn void i32 \void:
    match make 6:
        {pattern} value: value
        _: 0
"#
        );
        compile_with_virtual_sources(&main, &[("types.nepl", NOMINAL_TYPES)])
            .expect("an enum pattern should constrain the type returned by make");
    }
}

#[test]
fn wrong_enum_or_variant_reports_the_invalid_part_of_the_pattern_only() {
    for (pattern, expected, code) in [
        ("Other::Item", "Other", "type.match.variant_unknown"),
        (
            "model::Seat::Item",
            "model::Seat",
            "type.match.variant_unknown",
        ),
        (
            "missing::Slot::Item",
            "missing",
            "resolve.identifier.undefined",
        ),
        (
            "model :: Missing :: Item",
            "model :: Missing",
            "resolve.identifier.undefined",
        ),
        (
            "model :: Slot :: Missing",
            "Missing",
            "type.match.variant_unknown",
        ),
        ("model::Missing", "Missing", "resolve.identifier.undefined"),
    ] {
        let main = format!(
            r#"#entry main
#target core
#no_prelude
#import "types" as model

enum Other:
    Item %i32

fn main %fn void i32 \void:
    // 照合対象は Slot i32 である。
    match model::give 6:
        {pattern} value: value
        model::Slot::Empty: 0
"#
        );
        let Err(CoreError::Diagnostics(errors)) =
            compile_with_virtual_sources(&main, &[("types.nepl", NOMINAL_TYPES)])
        else {
            panic!("invalid pattern {pattern} must be rejected");
        };
        assert_eq!(errors.len(), 1, "{pattern}: {errors:?}");
        assert_eq!(errors[0].code.as_str(), code, "{pattern}: {errors:?}");
        let span = errors[0].primary.span;
        assert_eq!(&main[span.start as usize..span.end as usize], expected);
    }
}

#[test]
fn borrowed_enum_patterns_must_name_the_subject_enum() {
    let main = r#"#entry main
#target core
#no_prelude
#import "types" as model

enum Other:
    Item %i32

fn main %fn void i32 \void:
    let value model::give 9
    match &value:
        Other::Item _: 1
        _: 0
"#;
    let Err(CoreError::Diagnostics(errors)) =
        compile_with_virtual_sources(main, &[("types.nepl", NOMINAL_TYPES)])
    else {
        panic!("different enum types share a variant name");
    };
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code.as_str(), "type.match.variant_unknown");
    let span = errors[0].primary.span;
    assert_eq!(&main[span.start as usize..span.end as usize], "Other");
}

#[test]
fn a_module_variant_with_several_owners_uses_the_scrutinee_type() {
    let dependency = r#"#no_prelude
pub enum One:
    Item %i32
pub enum Two:
    Item %i32
pub enum Three:
    Item %i32
"#;
    for name in ["One", "Two", "Three"] {
        let main = format!(
            r#"#entry main
#target core
#no_prelude
#import "models" as module

fn main %fn void i32 \void:
    match module::{name}::Item 4:
        module::Item value: value
"#
        );
        compile_with_virtual_sources(&main, &[("models.nepl", dependency)]).expect(
            "the subject identifies the declaration even if other variants have the same name",
        );
    }
}

#[test]
fn an_ambiguous_scrutinee_does_not_cause_dependent_match_errors() {
    let main = r#"#entry main
#target core
#no_prelude
#import "types" as model

fn make %fn i32 model::Slot i32 \n: model::Slot::Item n
fn make %fn i32 i32 \n: n
fn main %fn void i32 \void:
    match make 6:
        Item value: value
        _: 0
"#;
    let Err(CoreError::Diagnostics(errors)) =
        compile_with_virtual_sources(main, &[("types.nepl", NOMINAL_TYPES)])
    else {
        panic!("a bare variant name must not select an overloaded function");
    };
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code.as_str(), "type.overload.ambiguous");
}

#[test]
fn unqualified_types_follow_the_same_visibility_as_their_constructors() {
    for (clause, name, expected_help) in [
        ("as module", "Seat", "qualify"),
        ("as { seat, Seat as Chair }", "Seat", "qualify"),
        ("as { seat }", "Seat", "qualify"),
        ("as *", "Hidden", "public"),
    ] {
        let main = format!(
            r#"#entry main
#target core
#no_prelude
#import "types" {clause}

fn read %fn {name} i32 \item: item.number
fn main %fn void i32 \void: 0
"#
        );
        let Err(CoreError::Diagnostics(errors)) =
            compile_with_virtual_sources(&main, &[("types.nepl", NOMINAL_TYPES)])
        else {
            panic!("an unimported type must be diagnosed: {clause} {name}");
        };
        assert_eq!(errors.len(), 1, "{errors:?}");
        let diagnostic = &errors[0];
        assert_eq!(diagnostic.code.as_str(), "resolve.identifier.undefined");
        let span = diagnostic.primary.span;
        assert_eq!(&main[span.start as usize..span.end as usize], name);
        let declared = diagnostic.secondary[0].span;
        assert_ne!(span.file_id, declared.file_id);
        assert_eq!(
            &NOMINAL_TYPES[declared.start as usize..declared.end as usize],
            name
        );
        assert!(diagnostic.helps.iter().any(|s| s.contains(expected_help)));
    }
}

#[test]
fn unqualified_enum_patterns_require_a_visible_enum_name() {
    let main = r#"#entry main
#target core
#no_prelude
#import "types" as model

fn main %fn void i32 \void:
    match model::give 9:
        Slot::Item n: n
        model::Slot::Empty: 0
"#;
    let Err(CoreError::Diagnostics(errors)) =
        compile_with_virtual_sources(main, &[("types.nepl", NOMINAL_TYPES)])
    else {
        panic!("the source enum is available under a module alias only");
    };
    assert_eq!(errors.len(), 1, "{errors:?}");
    let span = errors[0].primary.span;
    assert_eq!(&main[span.start as usize..span.end as usize], "Slot");
    assert_eq!(errors[0].code.as_str(), "resolve.identifier.undefined");
}

#[test]
fn an_explicit_type_import_can_coexist_with_a_module_alias() {
    let main = r#"#entry main
#target core
#no_prelude
#import "types" as model
#import "types" as { Seat, Slot }

fn read %fn Seat i32 \item: item.number

fn main %fn void i32 \void:
    let value %Slot i32 model::give 9
    match value:
        Slot::Item n: read model::seat n
        Slot::Empty: 0
"#;
    compile_with_virtual_sources(main, &[("types.nepl", NOMINAL_TYPES)])
        .expect("type names and qualified functions should remain visible");
}

#[test]
fn a_merged_module_shares_private_types_with_its_parts() {
    let dependency = r#"#no_prelude
struct Private:
    number %i32
fn private_value %fn i32 Private \n: Private n
"#;
    let main = r#"#entry main
#target core
#no_prelude
#import "part" as @merge

fn read %fn Private i32 \item: item.number
fn main %fn void i32 \void:
    read private_value 7
"#;
    compile_with_virtual_sources(main, &[("part.nepl", dependency)])
        .expect("a merged part belongs to the importing module");
}

#[test]
fn private_types_with_the_same_name_belong_to_their_modules() {
    let main = r#"#entry main
#target core
#no_prelude
#import "first" as a
#import "second" as b
fn main %fn void i32 \void: a::run b::run
"#;
    let first = r#"#no_prelude
enum Output:
    Done %i32
    Failed
struct State:
    result %Output
pub fn run %fn i32 i32 \input:
    let state %State State Output::Done input
    match state.result:
        Output::Done n: n
        Output::Failed: 0
"#;
    let second = r#"#no_prelude
enum Output:
    Done %bool
struct State:
    result %Output
pub fn run %fn void i32 \void:
    let state %State State Output::Done true
    match state.result:
        Output::Done ok: if ok 42 0
"#;
    for (a, b) in [(first, second), (second, first)] {
        let source = if a == first {
            main.to_string()
        } else {
            main.replace("a::run b::run", "b::run a::run")
        };
        compile_with_virtual_sources(&source, &[("first.nepl", a), ("second.nepl", b)])
            .expect("a private type, its constructor, fields and patterns use the defining module");
    }
}

#[test]
fn private_types_with_the_same_name_stay_distinct_across_a_merge() {
    let main = r#"#entry main
#target core
#no_prelude
#import "first" as a
#import "second" as b
fn main %fn void i32 \void: a::get b::get
"#;
    let first = r#"#no_prelude
#import "part" as @merge
pub fn get %fn i32 i32 \x:
    let item %Envelope wrap x
    item.number
"#;
    let part = r#"#no_prelude
struct Envelope:
    number %i32
fn wrap %fn i32 Envelope \n: Envelope n
"#;
    let second = r#"#no_prelude
enum Envelope:
    Value
pub fn get %fn void i32 \void:
    match Envelope::Value:
        Envelope::Value: 42
"#;
    let files = [("first.nepl", first), ("part.nepl", part), ("second.nepl", second)];
    compile_with_virtual_sources(main, &files).expect("a merged definition is visible to its parts");
    let duplicate = first.replace("pub fn get", "struct Envelope:\n    number %i32\npub fn get");
    let errors = compile_with_virtual_sources(
        main,
        &[("first.nepl", &duplicate), ("part.nepl", part), ("second.nepl", second)],
    ).expect_err("a duplicate in a merged module must be rejected");
    assert!(format!("{errors:?}").contains("ItemNameConflict"));
}

#[test]
fn aliases_select_the_declaring_module_for_public_nominal_types() {
    let first = r#"#no_prelude
pub enum Reply:
    Done %i32
pub fn read %fn Reply i32 \item:
    match item:
        Reply::Done n: n
"#;
    let second = r#"#no_prelude
pub enum Reply:
    Done %i32
pub fn make %fn i32 Reply \n: Reply::Done n
"#;
    let main = r#"#entry main
#target core
#no_prelude
#import "first" as a
#import "second" as { Reply as Other, make }
fn main %fn void i32 \void:
    let first %a::Reply a::Reply::Done 41
    let second %Other make 1
    match second:
        Other::Done _: a::read first
"#;
    let files = [("first.nepl", first), ("second.nepl", second)];
    compile_with_virtual_sources(main, &files).expect("distinct qualified types should coexist");
    let invalid = main.replace("a::read first", "a::read second");
    let errors = compile_with_virtual_sources(&invalid, &files)
        .expect_err("identical declarations in separate files must not unify");
    let CoreError::Diagnostics(diagnostics) = errors else { panic!("{errors:?}"); };
    assert!(diagnostics.iter().any(|d| d.message.contains("read")), "{diagnostics:?}");
    assert!(diagnostics.iter().any(|d| {
        d.message.contains("second::Reply") && d.message.contains("first::Reply")
    }), "{diagnostics:?}");
    assert!(!format!("{diagnostics:?}").contains("$m"));
}

#[test]
fn opening_two_modules_with_the_same_type_requires_a_qualified_name() {
    let first = "#no_prelude\npub struct Packet:\n    number %i32\n";
    let second = "#no_prelude\npub struct Packet:\n    truth %bool\n";
    let main = r#"#entry main
#target core
#no_prelude
#import "first" as *
#import "second" as *
fn get %fn Packet i32 \x: 0
fn main %fn void i32 \void: 0
"#;
    let errors = compile_with_virtual_sources(main, &[("first.nepl", first), ("second.nepl", second)])
        .expect_err("two open imports of Packet should be ambiguous");
    assert!(format!("{errors:?}").contains("ImportAmbiguous"), "{errors:?}");
}
