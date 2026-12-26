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

pub fn allowed <()->i32> ():
    41

fn hidden <()->i32> ():
    7
"#;

const DEP2: &str = r#"
#indent 4
#no_prelude

pub fn leaked <()->i32> ():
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
    .map(|_| ())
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
fn alias_import_hides_unqualified_symbols_but_keeps_qualified_access() {
    let unqualified = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as dep

fn main <()->i32> ():
    allowed
"#;
    let diags = expect_compile_err(unqualified);
    assert_undefined_identifier(&diags);

    let qualified = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as dep

fn main <()->i32> ():
    dep::allowed
"#;
    compile_with_dep(qualified).expect("qualified alias import should compile");

    let private_qualified = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as dep

fn main <()->i32> ():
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

fn main <()->i32> ():
    facade::allowed
"#;
    compile_with_dep(through_facade).expect("qualified facade import should expose merged symbols");

    let non_merge_transitive = r#"
#entry main
#indent 4
#no_prelude

#import "facade" as facade

fn main <()->i32> ():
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

fn main <()->i32> ():
    facade::leaked
"#;
    compile_with_dep(reexported).expect("qualified alias import should expose pub open reexports");

    let private_transitive = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as dep

fn main <()->i32> ():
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

fn main <()->i32> ():
    facade::exposed
"#;
    compile_with_dep(aliased)
        .expect("qualified alias import should expose selected pub reexport aliases");

    let original = r#"
#entry main
#indent 4
#no_prelude

#import "pub_selective_facade" as facade

fn main <()->i32> ():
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

pub fn scan <(i32)->i32> (x):
    x
"#;
    let facade = r#"
#indent 4
#no_prelude

#import "impls" as impls

pub fn scan <(i32)->i32> (x):
    impls::scan x
"#;
    let main = r#"
#entry main
#indent 4
#no_prelude

#import "facade_same" as *

fn main <()->i32> ():
    scan 40
"#;
    compile_with_virtual_sources(
        main,
        &[("impls.nepl", implementation), ("facade_same.nepl", facade)],
    )
    .expect("facade wrapper should keep alias-qualified access to same-name implementation");
}

#[test]
fn alias_qualified_enum_match_arm_uses_variant_member_tail() {
    let dependency = r#"
#indent 4
#no_prelude

pub enum E:
    A <i32>
    B

pub fn make <()->E> ():
    E::A 42
"#;
    let main = r#"
#entry main
#indent 4
#no_prelude

#import "enum_dep" as dep

fn main <()->i32> ():
    let value dep::make
    match value:
        dep::E::A v:
            v
        dep::E::B:
            0
"#;
    compile_with_virtual_sources(main, &[("enum_dep.nepl", dependency)])
        .expect("alias-qualified enum match arms should resolve by variant member tail");
}

#[test]
fn extern_visibility_controls_imported_abi_symbols() {
    let extern_dep = r#"
#indent 4
#no_prelude

#extern "env" "hidden_tick" fn hidden_tick <()->i32>
pub #extern "env" "public_tick" fn public_tick <()->i32>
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

fn main <()->i32> ():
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

fn main <()->i32> ():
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

fn main <()->i32> ():
    allowed
"#;
    let diags = expect_compile_err(unqualified);
    assert_undefined_identifier(&diags);

    let qualified = r#"
#entry main
#indent 4
#no_prelude

#import "./dep"

fn main <()->i32> ():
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

fn main <()->i32> ():
    allowed
"#;
    compile_with_dep(allowed).expect("selected import should compile");

    let hidden = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as { allowed }

fn main <()->i32> ():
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

fn main <()->i32> ():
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

fn main <()->i32> ():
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

fn main <()->i32> ():
    renamed
"#;
    compile_with_dep(aliased).expect("selective alias import should compile");

    let original = r#"
#entry main
#indent 4
#no_prelude

#import "dep" as { allowed as renamed }

fn main <()->i32> ():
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

fn main <()->i32> ():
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

fn main <()->i32> ():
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

fn main <()->i32> ():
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

fn main <()->i32> ():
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

pub fn leaf <()->i32> ():
    123
"#;
    let main = r#"
#entry main
#indent 4
#no_prelude

#import "chain_a" as *

fn main <()->i32> ():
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

pub fn leaf <()->i32> ():
    77
"#;
    let aliased = r#"
#entry main
#indent 4
#no_prelude

#import "chain_a" as *

fn main <()->i32> ():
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

fn main <()->i32> ():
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
