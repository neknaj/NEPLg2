use super::*;

const GENERICS: &str = r"pub fn keep <.T> %fn .T .T \value: value
pub fn as_number %fn bool i32 \flag: if flag 1 0
pub fn unused %fn void i32 \void: 99
";

fn importing(body: &str) -> String {
    alloc::format!("#entry main\n#target core\n#no_prelude\n#import \"./lib\" as *\nfn main %fn void i32 \\void: {body}\n")
}

#[test]
fn edits_retain_the_original_hir_when_the_reachable_specializations_change() {
    use crate::compiler::{compile_module_with_typed_hir_and_options, TypedHirCompileOptions};
    use crate::hir::HirBody;

    let inspect = |cache: &mut ResourceSummaryValueCache, root: &str, dependency: &str| {
        let mut lines = Vec::new();
        let mut typed = String::new();
        let (diagnostics, artifact) = compile_module_with_typed_hir_and_options(
            &with_dependency(root, dependency),
            &sources(root, dependency),
            TypedHirCompileOptions {
                dependency_public_surface_hash: Some(5),
                stdlib_content_hash: Some(17),
                resource_summary_value_cache: Some(cache),
                ..Default::default()
            },
            |module, _| {
                typed = alloc::format!("{module:?}");
                for function in module.functions.iter().filter(|f| f.span.file_id == FileId(1)) {
                    let HirBody::Block(block) = &function.body else { panic!() };
                    assert!(!block.lines.is_empty());
                    lines.push(block.lines.as_ptr());
                }
            },
        ).unwrap();
        (lines, (typed, diagnostics, artifact.wasm))
    };
    let mut cache = session();
    let mut original = None;
    for body in ["keep 19", "as_number keep true", "unused", "keep 81", "as_number keep false"] {
        let root = importing(body);
        let (lines, output) = inspect(&mut cache, &root, GENERICS);
        assert_eq!(output, inspect(&mut session(), &root, GENERICS).1);
        assert_eq!(lines.len(), 3);
        if let Some(addresses) = &original {
            assert_eq!(&lines, addresses, "the session must keep the original HIR: {body}");
        } else {
            original = Some(lines);
        }
    }
    let stats = cache.body_prefix_stats();
    assert_eq!((stats.stores, stats.hits, stats.retained_functions), (1, 4, 3));
    assert_eq!((stats.checked_functions, stats.reused_functions), (8, 12));

    let changed = GENERICS.replace("flag 1 0", "flag 0 1");
    let root = importing("as_number keep false");
    let old = inspect(&mut session(), &root, GENERICS).1;
    let current = inspect(&mut cache, &root, &changed).1;
    assert_eq!(current, inspect(&mut session(), &root, &changed).1);
    assert_ne!(current.2, old.2);
    assert_eq!(cache.body_prefix_stats().stores, 2);
}

#[test]
fn an_invalid_edit_cannot_publish_a_prefix_without_its_bodies() {
    let mut cache = session();
    check(&mut cache, &importing("keep 42"), GENERICS).unwrap();
    let invalid = importing("as_number 33");
    let error = |cache: &mut ResourceSummaryValueCache| {
        let CoreError::Diagnostics(errors) = check(cache, &invalid, GENERICS).unwrap_err() else {
            panic!("expected a type mismatch");
        };
        errors
    };
    assert_eq!(error(&mut cache), error(&mut session()));
    let failed = cache.body_prefix_stats();
    assert_eq!((failed.hits, failed.reused_functions, failed.retained_functions), (0, 3, 0));
    let changed = importing("as_number keep true");
    assert_eq!(check(&mut cache, &changed, GENERICS).unwrap().wasm,
        check(&mut session(), &changed, GENERICS).unwrap().wasm);
    let restored = cache.body_prefix_stats();
    assert_eq!((restored.stores, restored.hits, restored.retained_functions), (2, 0, 3));
}
