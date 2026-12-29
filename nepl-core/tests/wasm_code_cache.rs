//! セッションをまたいで生成した関数を使わず、同じ入力の通常生成と全バイトを照合する。

use nepl_core::codegen_wasm::WasmCodeCache;
use nepl_core::compiler::{
    compile_module_in_session, BuildProfile, CompilationArtifactOptions, CompileOptions,
    PublicInterfaceArtifactInputs, ResourceSummaryProofArtifactCacheOptions, SessionCaches,
};
use nepl_core::diagnostic_codes::{BackendDiagnosticCode, DiagnosticCode, WasmDiagnosticCode};
use nepl_core::error::CoreError;
use nepl_core::loader::Loader;
use std::path::PathBuf;

fn compile(
    source: &str,
    cache: Option<&mut WasmCodeCache>,
    profile: BuildProfile,
    test_mode: bool,
) -> Result<(Vec<u8>, String), CoreError> {
    let mut loader = Loader::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib"));
    let loaded = loader
        .load_inline("main.nepl".into(), source.into())
        .expect("load");
    let artifact = compile_module_in_session(
        loaded.module,
        Some(&loaded.source_map),
        CompileOptions {
            profile: Some(profile),
            test_mode,
            ..CompileOptions::default()
        },
        CompilationArtifactOptions::default(),
        PublicInterfaceArtifactInputs::none(),
        ResourceSummaryProofArtifactCacheOptions::none(),
        SessionCaches {
            wasm: cache,
            ..Default::default()
        },
    )?;
    Ok((artifact.wasm, artifact.wat_comments))
}

fn compare(cache: &mut WasmCodeCache, source: &str) -> Vec<u8> {
    let actual = compile(source, Some(cache), BuildProfile::Release, false).unwrap();
    let expected = compile(source, None, BuildProfile::Release, false).unwrap();
    assert_eq!(actual, expected);
    actual.0
}

fn core(value: &str) -> String {
    format!(
        r"#entry main
#target core
#no_prelude
fn id %fn i32 i32 \x: x
fn main %fn void i32 \void: id {value}
"
    )
}

#[test]
fn an_edit_reuses_the_callee_and_replaces_the_caller() {
    let mut cache = WasmCodeCache::default();
    let first = compare(&mut cache, &core("7"));
    let cold = cache.stats();
    assert_eq!(cold.reused, 0);
    assert_eq!(cold.emitted, 2);
    let next = compare(&mut cache, &core("8"));
    assert_ne!(first, next);
    let edit = cache.stats();
    assert_eq!(edit.reused, 1);
    assert_eq!(edit.emitted, 3);
    assert!(edit.reused_bytes > 0);
    cache.clear();
    assert_eq!(cache.stats(), Default::default());
    assert_eq!(next, compare(&mut cache, &core("8")));
    assert_eq!(cache.stats(), cold);
}

#[test]
fn failed_typecheck_and_invalid_wasm_do_not_replace_verified_bodies() {
    let mut cache = WasmCodeCache::default();
    let first = compare(&mut cache, &core("7"));
    let cold = cache.stats();
    let mismatch = core("false");
    let invalid_module = core("7").replace("id 7", "\n    #wasm:\n        i64.const 7");
    for (source, invalid_wasm) in [(&mismatch, false), (&invalid_module, true)] {
        let error = compile(source, Some(&mut cache), BuildProfile::Release, false).unwrap_err();
        let CoreError::Diagnostics(diagnostics) = error else {
            panic!("{error:?}")
        };
        let validation = DiagnosticCode::Backend(BackendDiagnosticCode::Wasm(
            WasmDiagnosticCode::ValidationFailed,
        ));
        assert_eq!(
            diagnostics.iter().any(|d| d.code == validation),
            invalid_wasm,
            "{diagnostics:?}"
        );
        assert_eq!(cache.stats(), cold);
    }
    assert_eq!(compare(&mut cache, &core("7")), first);
    assert_eq!(cache.stats().reused, cold.emitted);
}

#[test]
fn target_profile_and_test_mode_select_disjoint_generations() {
    let mut cache = WasmCodeCache::default();
    let src = core("1");
    for (src, profile, tests) in [
        (src.clone(), BuildProfile::Release, false),
        (src.clone(), BuildProfile::Debug, false),
        (src.clone(), BuildProfile::Debug, true),
        (
            src.replace("#target core", "#target std"),
            BuildProfile::Debug,
            true,
        ),
    ] {
        let expected = compile(&src, None, profile, tests).unwrap();
        assert_eq!(
            compile(&src, Some(&mut cache), profile, tests).unwrap(),
            expected
        );
        assert_eq!(cache.stats().reused, 0);
    }
}

#[test]
fn changing_an_inlined_operation_also_regenerates_the_unchanged_caller() {
    let src = r"#entry main
#target core
#no_prelude
fn combine %fn i32 fn i32 i32 \a\b:
    #wasm:
        local.get $a
        local.get $b
        i32.add
fn main %fn void i32 \void: combine 9 2
";
    let mut cache = WasmCodeCache::default();
    let a = compare(&mut cache, src);
    let b = compare(&mut cache, &src.replace("i32.add", "i32.sub"));
    assert_ne!(a, b);
    assert_eq!(cache.stats().reused, 0);
}

#[test]
fn arithmetic_changes_only_invalidate_the_direct_users_of_the_changed_operation() {
    let source = r"#entry main
#target core
#no_prelude
fn identity %fn i32 i32 \x: x
fn relay %fn i32 i32 \x: identity x
fn combine %fn i32 fn i32 i32 \a\b:
    #wasm:
        local.get $a
        local.get $b
        i32.add
fn main %fn void i32 \void: combine relay 9 2
";
    let mut cache = WasmCodeCache::default();
    let mut previous = compare(&mut cache, source);
    assert_eq!(cache.stats().emitted, 4);
    let subtract = source.replace("i32.add", "i32.sub");
    let reversed = subtract.replace(
        "local.get $a\n        local.get $b",
        "local.get $b\n        local.get $a",
    );
    // 引数を交換すると算術命令への置換を解除し、元に戻すと再び置換の対象になる。
    for edit in [&subtract, &reversed, &subtract] {
        let before = cache.stats();
        let current = compare(&mut cache, edit);
        assert_ne!(current, previous);
        let after = cache.stats();
        assert_eq!(after.builds - before.builds, 1);
        assert_eq!(after.emitted - before.emitted, 2);
        assert_eq!(after.reused - before.reused, 2);
        assert!(after.reused_bytes > before.reused_bytes);
        previous = current;
    }
}

#[test]
fn string_addresses_and_bytes_follow_the_new_program() {
    let mut cache = WasmCodeCache::default();
    let source = r#"#entry main
#target std
#import "std/stdio" as *
fn main %impure fn void unit \void:
    println "Hello"
    println "世界"
"#;
    let first = compare(&mut cache, source);
    let functions = cache.stats().emitted;
    assert!(functions > 2);
    let same_length = compare(&mut cache, &source.replace("Hello", "World"));
    assert_ne!(first, same_length);
    assert!(cache.stats().reused >= functions - 1, "{:?}", cache.stats());
    for text in ["123456789012345", "世界", "", "雪", "Hello"] {
        let result = compare(&mut cache, &source.replace("Hello", text));
        assert_eq!(first == result, text == "Hello");
    }
}

#[test]
fn command_adapter_does_not_invalidate_the_function_type_table() {
    let mut cache = WasmCodeCache::default();
    let first = core("7").replace("#target core", "#target std");
    let before = compare(&mut cache, &first);
    let changed = first.replace("id 7", "id 9");
    assert_ne!(before, compare(&mut cache, &changed));
    assert_eq!(cache.stats().reused, 1);
}

#[test]
fn equal_source_widths_can_shift_a_later_string() {
    let mut cache = WasmCodeCache::default();
    let original = r#"#entry main
#target std
#import "std/stdio" as *
fn main %impure fn void unit \void:
    println "abc\t"
    println "世界"
"#;
    let replacement = original.replace("abc\\t", "abcde");
    assert_eq!(original.len(), replacement.len());
    let first = compare(&mut cache, original);
    let n = cache.stats().emitted;
    let second = compare(&mut cache, &replacement);
    assert_ne!(first, second);
    assert!(cache.stats().reused > 0);
    assert!(cache.stats().reused < n);
    assert_eq!(compare(&mut cache, original), first);
}

fn imports(wasm: &[u8]) -> Vec<(String, String)> {
    let module = wasmi::Module::new(&wasmi::Engine::default(), wasm).expect("valid Wasm");
    module
        .imports()
        .map(|import| (import.module().to_string(), import.name().to_string()))
        .collect()
}

#[test]
fn external_uses_follow_the_reachable_body_and_refresh_function_indices() {
    let mut cache = WasmCodeCache::default();
    let source = r#"#entry main
#target wasm
#no_prelude
#extern "env" "first" fn left %impure fn i32 i32
#extern "env" "second" fn right %impure fn i32 i32
fn unused %impure fn i32 i32 \n: left n
fn id %fn i32 i32 \n: n
fn main %impure fn void i32 \void: right id 7
"#;
    for (call, names) in [
        ("right id 7", vec!["second"]),
        ("left id 7", vec!["first"]),
        ("right left id 7", vec!["first", "second"]),
        ("id 7", vec![]),
    ] {
        let wasm = compare(&mut cache, &source.replace("right id 7", call));
        assert_eq!(
            imports(&wasm),
            names.into_iter().map(|s| ("env".to_string(), s.to_string())).collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_function_value_keeps_an_external_target_with_a_different_link_name() {
    let source = r#"#entry main
#target wasm
#no_prelude
#extern "env" "tick" fn selected %impure fn i32 i32
#extern "env" "unused" fn other %impure fn i32 i32
fn main %impure fn void i32 \void:
    let f @selected
    f 42
"#;
    let wasm = compare(&mut WasmCodeCache::default(), source);
    assert_eq!(imports(&wasm), [("env".into(), "tick".into())]);
}

#[test]
fn importing_io_does_not_require_filesystem_access_to_write_stdout() {
    let source = r#"#entry main
#target std
#no_prelude
#import "std/io" as *
#import "std/streamio" as *
fn main %impure fn void i32 \void:
    let _ write StdoutStream unit "hello"
    0
"#;
    let wasm = compare(&mut WasmCodeCache::default(), source);
    let module = "wasi_snapshot_preview1".to_string();
    assert_eq!(
        imports(&wasm),
        [(module.clone(), "fd_write".into()), (module, "proc_exit".into())]
    );
}

/// 再利用する本体だけが一時領域を使う場合も、内部関数の索引と型を維持する。
#[test]
fn reused_aggregate_frames_keep_their_private_helpers() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem/allocator" as *
#import "core/field" as field
struct Cell:
    value %i32
fn cell %fn i32 Cell \n:
    Cell n
fn value %fn i32 i32 \n:
    field::get cell n "value"
fn main %fn void i32 \void:
    value 27
"#;
    let mut cache = WasmCodeCache::default();
    let first = compare(&mut cache, source);
    let cold = cache.stats();
    assert_eq!(first, compare(&mut cache, source));
    assert_eq!(cache.stats().emitted, cold.emitted);
    assert_eq!(cache.stats().reused, cold.emitted);
    let next = compare(&mut cache, &source.replace("value 27", "value 59"));
    assert_ne!(first, next);
    assert!(cache.stats().reused > cold.emitted);
    for bytes in [first, next] {
        assert!(wasmparser::Parser::new(0).parse_all(&bytes).any(|payload| {
            matches!(payload.unwrap(), wasmparser::Payload::GlobalSection(globals) if globals.count() == 2)
        }));
    }
}
