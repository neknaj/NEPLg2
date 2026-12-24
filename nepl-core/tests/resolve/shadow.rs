use super::*;

fn shadow_diagnostics(
    import: &str,
    local: &str,
    definitions: &str,
) -> Vec<nepl_core::diagnostic::Diagnostic> {
    let main =
        format!("#entry main\n#indent 4\n#no_prelude\n#import \"dep\" as {import}\n{local}\n");
    let dependency = format!("#indent 4\n#no_prelude\n{definitions}\n");
    let (module, source_map) = load_virtual_sources(&main, &[("dep.nepl", &dependency)]);
    nepl_core::typecheck::typecheck(
        &module,
        CompileTarget::Wasm,
        BuildProfile::Debug,
        Some(&source_map),
    )
    .diagnostics
}

#[test]
fn shadow_warnings_follow_visibility_and_import_aliases() {
    let definitions = "pub fn kind %fn i32 i32 \\x:\n    x\nfn hidden %fn void i32 \\void:\n    0";
    for (import, binding, warn) in [
        ("dep", "kind", false),
        ("*", "kind", true),
        ("*", "hidden", false),
        ("{ kind as label }", "kind", false),
        ("{ kind as label }", "label", true),
    ] {
        let local = format!("fn main %fn void i32 \\void:\n    let {binding} 1\n    {binding}");
        let diagnostics = shadow_diagnostics(import, &local, definitions);
        assert!(
            !diagnostics.iter().any(|d| d.severity == Severity::Error),
            "{diagnostics:#?}"
        );
        let warnings: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.code.as_str() == "resolve.shadow.outer_definition")
            .collect();
        assert_eq!(
            warnings.len(),
            usize::from(warn),
            "{import} {binding}: {diagnostics:#?}"
        );
        if let Some(warning) = warnings.first() {
            assert_eq!(warning.secondary.len(), 1);
            assert_ne!(
                warning.primary.span.file_id,
                warning.secondary[0].span.file_id
            );
            assert!(warning.message.contains("function"), "{warning:#?}");
        }
    }
}

#[test]
fn noshadow_requires_a_visible_declaration_and_the_same_signature() {
    let definitions =
        "pub fn noshadow kind %fn i32 i32 \\x:\n    x\npub fn kind %fn bool bool \\v:\n    v";
    for (import, name, signature, violation) in [
        ("dep", "kind", "i32", false),
        ("*", "kind", "i32", true),
        ("*", "kind", "f32", false),
        ("{ kind as label }", "kind", "i32", false),
        ("{ kind as label }", "label", "i32", true),
    ] {
        let local = format!(
            "fn {name} %fn {signature} {signature} \\x:\n    x\nfn main %fn void i32 \\void:\n    0"
        );
        let diagnostics = shadow_diagnostics(import, &local, definitions);
        let errors: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(
            errors.len(),
            usize::from(violation),
            "{import} {name}: {diagnostics:#?}"
        );
        if let Some(error) = errors.first() {
            assert_eq!(error.code.as_str(), "resolve.shadow.no_shadow_violation");
            assert_eq!(error.secondary.len(), 1);
        }
    }
}

#[test]
fn noshadow_checks_visible_parameters_and_let_bindings() {
    let definitions = "pub fn noshadow kind %fn i32 i32 \\x:\n    x";
    for local in [
        "fn main %fn void i32 \\void:\n    let kind 1\n    kind",
        "fn main %fn void i32 \\void:\n    let mut kind 1\n    kind",
        "fn use_value %fn i32 i32 \\kind:\n    kind\nfn main %fn void i32 \\void:\n    use_value 1",
        "enum Tag:\n    Value %i32\nfn main %fn void i32 \\void:\n    match Tag::Value 1:\n        Tag::Value kind:\n            kind",
        "fn main %fn void i32 \\void:\n    fn kind %fn i32 i32 \\x:\n        x\n    kind 1",
    ] {
        for (import, violation) in [("dep", false), ("*", true)] {
            let diagnostics = shadow_diagnostics(import, local, definitions);
            let errors: Vec<_> = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect();
            assert_eq!(
                errors.len(),
                usize::from(violation),
                "{import} {local}: {diagnostics:#?}"
            );
            if let Some(error) = errors.first() {
                assert_eq!(error.code.as_str(), "resolve.shadow.no_shadow_violation");
            }
        }
    }
}
