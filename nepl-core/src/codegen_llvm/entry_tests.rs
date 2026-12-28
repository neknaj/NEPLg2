use super::tests::parse_module;
use super::*;

fn span_text(src: &str, span: Span) -> &str {
    &src[span.start as usize..span.end as usize]
}

#[test]
fn llvm_os_separates_metadata_resource_summaries_and_proofs() {
    let module = parse_module(
        "#target std\n#entry main\n#no_prelude\nfn main %fn void i32 \\void:\n    37\n",
    );
    let prepare = |target| {
        compiler::prepare_module_for_llvm_codegen(
            &module,
            target,
            BuildProfile::Release,
            &[String::from("main")],
        )
        .unwrap()
        .program
    };
    let linux = prepare(CompileTarget::Llvm);
    let windows = prepare(CompileTarget::LlvmWindows);
    assert_eq!(
        linux.nepl_meta_artifact.header().compatibility_reject(windows.nepl_meta_artifact.header()),
        Some(crate::artifact::NeplMetaArtifactCompatibilityReject::Target),
    );
    assert_eq!(
        linux.resource_summary_proof_header.compatibility_reject(windows.resource_summary_proof_header),
        Some(crate::resource::ResourceSummaryProofArtifactCompatibilityReject::Target),
    );
    assert_ne!(
        linux.resource_summary_cache_namespace_key.stable_hash,
        windows.resource_summary_cache_namespace_key.stable_hash,
    );
}

#[test]
fn wasm_emission_rejects_both_llvm_targets() {
    let module = parse_module("#target std\n#no_prelude\n#entry main\nfn main %fn void i32 \\void: 0\n");
    for target in [CompileTarget::Llvm, CompileTarget::LlvmWindows] {
        let result = compiler::compile_module(
            module.clone(),
            compiler::CompileOptions { target: Some(target), ..Default::default() },
        );
        let Err(crate::error::CoreError::Diagnostics(diagnostics)) = result else {
            panic!("expected the wasm target diagnostic for {target:?}");
        };
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.code == DiagnosticCode::Backend(
                crate::diagnostic_codes::BackendDiagnosticCode::TargetRequiresCli,
            )
        }));
    }
}

#[test]
fn windows_target_keeps_one_matching_triple_and_rejects_a_conflict() {
    let src = r#"#target llvm
#no_prelude
#entry main
#llvmir:
    target triple = "x86_64-pc-windows-msvc"
    define i32 @main() {
    entry:
        ret i32 37
    }
"#;
    let emit = |text: &str| {
        emit_ll_from_module_for_target(
            &parse_module(text),
            CompileTarget::LlvmWindows,
            BuildProfile::Release,
            true,
        )
    };
    let ir = emit(src).unwrap();
    assert_eq!(ir.matches("target triple").count(), 1);
    assert!(ir.starts_with("target triple = \"x86_64-pc-windows-msvc\"\n"));
    let error = emit(&src.replace("windows-msvc", "linux-gnu")).unwrap_err();
    let LlvmCodegenError::CodegenDiagnostic { diagnostic } = error else {
        panic!("{error:?}");
    };
    assert!(diagnostic.message.contains("x86_64-pc-linux-gnu"));
}

#[test]
fn library_keeps_entry_arguments_without_synthesizing_main() {
    let src = r#"#target llvm
#no_prelude
#entry transform
pub fn transform %fn i32 i32 \value:
    value
"#;
    let module = parse_module(src);
    let ll = emit_ll_with_options(
        &module,
        CompileTarget::Llvm,
        BuildProfile::Release,
        LlvmEmitOptions {
            entry: LlvmEntry::Library,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert!(!llvm_output_has_function(&ll, "main"), "{ll}");
    let (_, ret, params) = ll
        .lines()
        .filter_map(parse_define_signature)
        .find(|(name, _, _)| *name == "transform")
        .unwrap();
    assert_eq!((ret, params.as_slice()), (LlTy::I32, &[LlTy::I32][..]));

    let error = emit_ll_from_module(&module).unwrap_err();
    let LlvmCodegenError::CodegenDiagnostic { diagnostic } = error else {
        panic!("{error:?}");
    };
    assert_eq!(
        diagnostic.code,
        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
            crate::diagnostic_codes::LlvmDiagnosticCode::EntrySignature,
        )),
    );
    assert_eq!(span_text(src, diagnostic.primary.span), "transform");
    assert!(diagnostic.message.contains("requires 1 argument"));
    assert!(diagnostic
        .helps
        .iter()
        .any(|item| item.contains("--llvm-library")));
}

#[test]
fn executable_wrapper_calls_void_entry_and_returns_zero() {
    let module = parse_module(
        r#"#target llvm
#entry boot
#llvmir:
    define void @boot() {
    entry:
        ret void
    }
"#,
    );
    let ll = emit_ll_from_module(&module).unwrap();
    assert!(ll.contains("call void @boot()\n  ret i32 0"), "{ll}");
}

#[test]
fn executable_wrapper_rejects_raw_entries_with_incompatible_signatures() {
    for (signature, result) in [
        ("i32 @boot(i32 %value)", "i32 %value"),
        ("i64 @boot()", "i64 0"),
    ] {
        let src = format!("#target llvm\n#entry boot\n#llvmir:\n    define {signature} {{\n    entry:\n        ret {result}\n    }}\n");
        let error = emit_ll_from_module(&parse_module(&src)).unwrap_err();
        assert!(matches!(error, LlvmCodegenError::CodegenDiagnostic { .. }));
    }
}

#[test]
fn typed_main_uses_the_executable_abi_only_for_executable_output() {
    let module =
        parse_module("#target llvm\n#entry main\nfn main %fn void unit \\void:\n    unit\n");
    let ll = emit_ll_from_module(&module).unwrap();
    assert!(ll.contains("define i32 @main()"), "{ll}");
    assert!(ll.contains("ret i32 0"), "{ll}");
    let library = emit_ll_with_options(
        &module,
        CompileTarget::Llvm,
        BuildProfile::Release,
        LlvmEmitOptions {
            entry: LlvmEntry::Library,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert!(library.contains("define void @\"main\"()"), "{library}");
    assert!(!library.contains("define i32 @main()"), "{library}");

    let module = parse_module("#target llvm\n#entry main\nfn main %fn i32 i32 \\x:\n    x\n");
    assert!(matches!(
        emit_ll_from_module(&module),
        Err(LlvmCodegenError::CodegenDiagnostic { .. })
    ));
}

#[test]
fn library_without_an_entry_reports_missing_export() {
    let module = parse_module("#target llvm\nfn identity %fn i32 i32 \\x:\n    x\n");
    let error = emit_ll_with_options(
        &module,
        CompileTarget::Llvm,
        BuildProfile::Release,
        LlvmEmitOptions {
            entry: LlvmEntry::Library,
            ..Default::default()
        },
        None,
    )
    .unwrap_err();
    let LlvmCodegenError::CodegenDiagnostic { diagnostic } = error else {
        panic!("{error:?}");
    };
    assert!(diagnostic.message.contains("no function was selected"));
    assert!(diagnostic.helps.iter().any(|msg| msg.contains("#entry")));
}

#[test]
fn executable_entry_takes_precedence_over_a_helper_named_main() {
    for body in ["7", "let x 7\n    x"] {
        let module = parse_module(&format!(
                "#target llvm\n#no_prelude\n#entry boot\nfn main %fn void i32 \\void:\n    {body}\nfn boot %fn void i32 \\void:\n    main;\n    9\n"
            ));
        let ir = emit_ll_from_module(&module).unwrap();
        let (_, wrapper) = ir.split_once("define i32 @main()").unwrap();
        assert!(wrapper.contains("call i32 @\"boot__"), "{ir}");
        assert!(!ir.contains("define i32 @\"main\"("), "{ir}");
        assert!(ir.contains("call i32 @\"main__"), "{ir}");
    }
}

#[test]
fn raw_main_conflicts_with_an_explicit_alternative_entry() {
    let module = parse_module(
        r#"#target llvm
#no_prelude
#entry boot
#llvmir:
    define i32 @main() {
    entry:
        ret i32 7
    }
fn boot %fn void i32 \void:
    9
"#,
    );
    let LlvmCodegenError::CodegenDiagnostic { diagnostic } =
        emit_ll_from_module(&module).unwrap_err()
    else {
        panic!("expected an entry conflict");
    };
    assert!(diagnostic.message.contains("already defines `main`"));
}

#[test]
fn executable_does_not_use_a_string_address_as_an_exit_code() {
    let module =
        parse_module("#target llvm\n#entry main\nfn main %fn void str \\void:\n    \"text\"\n");
    let LlvmCodegenError::CodegenDiagnostic { diagnostic } =
        emit_ll_from_module(&module).unwrap_err()
    else {
        panic!("expected an entry signature diagnostic");
    };
    assert!(diagnostic.message.contains("returns str"), "{diagnostic:?}");
}

#[test]
fn duplicate_library_entries_are_reported_before_pruning() {
    let src = "#target llvm\n#entry a\n#entry b\nfn a %fn void i32 \\void:\n    1\nfn b %fn void i32 \\void:\n    2\n";
    let module = parse_module(src);
    let LlvmCodegenError::CodegenDiagnostic { diagnostic } = emit_ll_with_options(
        &module,
        CompileTarget::Llvm,
        BuildProfile::Release,
        LlvmEmitOptions {
            entry: LlvmEntry::Library,
            ..Default::default()
        },
        None,
    )
    .unwrap_err() else {
        panic!("expected a duplicate entry diagnostic");
    };
    assert_eq!(span_text(src, diagnostic.primary.span), "b");
    assert_eq!(span_text(src, diagnostic.secondary[0].span), "a");
}

#[test]
fn repeated_entry_name_points_to_the_second_declaration() {
    let src = "#target llvm\n#entry f\n#entry f\nfn f %fn void i32 \\void:\n    0\n";
    let module = parse_module(src);
    let entries = entry::active_entries(&module, CompileTarget::Llvm, BuildProfile::Release, false);
    let LlvmCodegenError::CodegenDiagnostic { diagnostic } =
        entry::library_entry(&module, &entries).unwrap_err()
    else {
        panic!("expected a duplicate entry diagnostic")
    };
    assert_eq!(span_text(src, diagnostic.primary.span), "f");
    assert!(diagnostic.primary.span.start > diagnostic.secondary[0].span.start);
}

#[test]
fn command_can_be_called_from_a_separate_result_recorder() {
    let module = parse_module(
        r#"#target llvm
#no_prelude
#entry main
fn main %fn void i32 \void: 256
"#,
    );
    let ll = emit_ll_with_options(
        &module,
        CompileTarget::Llvm,
        BuildProfile::Debug,
        LlvmEmitOptions {
            entry: LlvmEntry::TestHarness,
            test_mode: true,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert!(!llvm_output_has_function(&ll, "main"), "{ll}");
    assert!(
        ll.lines()
            .filter_map(parse_define_signature)
            .any(|(name, ret, args)| {
                name == "nepl_test_main" && ret == LlTy::I32 && args.is_empty()
            }),
        "{ll}"
    );
    assert!(llvm_output_has_function(
        &emit_ll_from_module(&module).unwrap(),
        "main"
    ));
}

#[test]
fn harness_preserves_other_symbols_and_checks_the_command_signature() {
    let ir = r#"; @main()
@text = private constant [5 x i8] c"@main"
define i32 @main() {
  %result = call i32 @main_helper()
  ret i32 %result
}
define i32 @main_helper() {
  ret i32 256
}
"#;
    let output = entry::test_harness_ir(Span::dummy(), ir).unwrap();
    assert_eq!(
        output,
        ir.replace("define i32 @main()", r#"define i32 @"nepl_test_main"()"#)
    );
    for invalid in [
        "define i32 @main(i32 %arg) {",
        "define void @main() {",
        "define i32 @main() {\ndeclare i32 @nepl_test_main()",
        "define i32 @main() {\n@\"nepl_test_main\" = global i32 2",
    ] {
        assert!(
            entry::test_harness_ir(Span::dummy(), invalid).is_err(),
            "{invalid}"
        );
    }
}
