//! 有効な宣言列の番号は型変数と本体の対応を表す。ソースの位置は取り込みの
//! 同一性と診断に用い、位置情報を持たない定義にも個別のスコープを与える。

use alloc::vec::Vec;
use crate::ast::Stmt;
use crate::diagnostic_codes::{DiagnosticCode, ResolveDiagnosticCode};
use crate::span::Span;
use super::{parse_source, typecheck, BuildProfile, CompileTarget, SourceMap, String};

const PROGRAM: &str = r#"#no_prelude
trait Number:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

fn number <.T: Number> %fn .T i32 \x:
    let n %.T x
    Number::value n

#if[profile=release]
fn omitted %fn void i32 \void: ignored_name

fn relay pass;

trait Switch:
    fn value %fn Self i32 \_: 0

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn switch <.T: Switch> %fn .T i32 \x:
    let b %.T x
    Switch::value b

fn pass %fn i32 i32 \x: x
fn main %fn void i32 \void:
    fn local %fn i32 i32 \x: relay x
    local number switch true
"#;

#[test]
fn independent_generic_signatures_keep_their_bounds_without_name_locations() {
    let mut map = SourceMap::new();
    let file = map.add("definitions.nepl", String::from(PROGRAM));
    let mut module = parse_source(file, PROGRAM);
    let mut omitted = 0;
    for item in &mut module.root.items {
        if let Stmt::FnDef(f) = item {
            if f.name.name == "number" || f.name.name == "switch" {
                f.name.span = Span::dummy();
                omitted += 1;
            }
        }
    }
    assert_eq!(omitted, 2);
    let checked = typecheck(&module, CompileTarget::Wasm, BuildProfile::Debug, Some(&map));
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    let typed = checked.module.unwrap();
    let functions = &typed.functions;
    assert_eq!(functions[0].origin_name, "number");
    assert_eq!(functions[1].origin_name, "switch");
    assert_ne!(functions[0].params[0].ty, functions[1].params[0].ty);
}

#[test]
fn duplicate_items_preserve_the_order_of_functions_aliases_and_methods() {
    let mut map = SourceMap::new();
    let file = map.add("declarations.nepl", String::from(PROGRAM));
    let mut module = parse_source(file, PROGRAM);
    // 同じ宣言を二経路から取り込んだ場合も、局所関数と実装の各メソッドを一度だけ検査する。
    let single = typecheck(&module, CompileTarget::Wasm, BuildProfile::Debug, Some(&map));
    assert!(single.diagnostics.is_empty(), "{:?}", single.diagnostics);
    let first = single.module.unwrap();
    let order = first.functions.iter().map(|f| f.origin_name.as_str()).collect::<Vec<_>>();
    assert_eq!(order, ["number", "switch", "pass", "main", "local", "value", "value"]);
    module.root.items.extend_from_within(..);
    let repeated = typecheck(&module, CompileTarget::Wasm, BuildProfile::Debug, Some(&map));
    assert_eq!(repeated.diagnostics, single.diagnostics);
    let second = repeated.module.unwrap();
    assert_eq!(second.impls.len(), 2);
    assert_eq!(second.functions.len(), first.functions.len());
    for (a, b) in first.functions.iter().zip(&second.functions) {
        assert_eq!((&a.name, a.span, a.func_ty, &a.body), (&b.name, b.span, b.func_ty, &b.body));
    }
}

#[test]
fn duplicate_items_report_each_active_body_error_in_source_order() {
    const SOURCE: &str = r#"#no_prelude
fn first %fn void i32 \void: unknown_first
#if[profile=release]
fn omitted %fn void i32 \void: unknown_release
fn last %fn void i32 \void: unknown_last
"#;
    let mut map = SourceMap::new();
    let file = map.add("errors.nepl", String::from(SOURCE));
    let mut module = parse_source(file, SOURCE);
    module.root.items.extend_from_within(..);
    for (profile, names) in [
        (BuildProfile::Debug, &["unknown_first", "unknown_last"][..]),
        (BuildProfile::Release, &["unknown_first", "unknown_release", "unknown_last"][..]),
    ] {
        let checked = typecheck(&module, CompileTarget::Wasm, profile, Some(&map));
        let spans = checked.diagnostics.iter().filter_map(|diagnostic| {
            matches!(diagnostic.code, DiagnosticCode::Resolve(ResolveDiagnosticCode::IdentifierUndefined))
                .then_some(diagnostic.primary.span)
        }).collect::<Vec<_>>();
        let expected = names.iter().map(|&name| {
            let start = SOURCE.find(name).unwrap() as u32;
            Span::new(file, start, start + name.len() as u32)
        }).collect::<Vec<_>>();
        assert_eq!(spans, expected, "{:?}", checked.diagnostics);
    }
}
