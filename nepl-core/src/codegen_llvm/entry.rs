//! LLVM の実行形式の起動関数とライブラリの公開範囲を決定する。

use super::*;

fn entry_code() -> DiagnosticCode {
    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
        crate::diagnostic_codes::LlvmDiagnosticCode::EntrySignature,
    ))
}

pub(super) fn active_entries(
    module: &Module,
    target: CompileTarget,
    profile: BuildProfile,
    test_mode: bool,
) -> Vec<&Ident> {
    let mut out = Vec::new();
    for idx in target_precheck::active_stmt_indices_with_test_mode(
        &module.root,
        target,
        profile,
        test_mode,
    ) {
        let stmt = &module.root.items[idx];
        if let Stmt::Directive(Directive::Entry { name }) = stmt {
            out.push(name);
        }
    }
    out
}

pub(super) fn library_entry<'a>(
    module: &Module,
    entries: &[&'a Ident],
) -> Result<&'a Ident, LlvmCodegenError> {
    let diagnostic = match entries {
        [entry] => return Ok(entry),
        [] => Diagnostic::error_with_code(
            entry_code(),
            "no function was selected for export from this LLVM library",
            module.root.span,
        )
        .with_help("add #entry followed by the name of the function that the host can call"),
        [first, next, ..] => Diagnostic::error_with_code(
            entry_code(),
            "this LLVM library has more than one active #entry directive",
            next.span,
        )
        .with_secondary_label(
            first.span,
            Some(format!("the first #entry selects `{}`", first.name)),
        )
        .with_help("select one function per module and link the resulting objects together"),
    };
    Err(LlvmCodegenError::CodegenDiagnostic { diagnostic })
}

pub(super) fn main_conflict(ident: &Ident) -> LlvmCodegenError {
    let entry = &ident.name;
    let diagnostic = Diagnostic::error_with_code(
        entry_code(),
        format!("cannot use `{entry}` as the entry because the LLVM IR already defines `main`"),
        ident.span,
    )
    .with_help("rename the raw LLVM definition or select it with #entry main");
    LlvmCodegenError::CodegenDiagnostic { diagnostic }
}

/// 実行形式の起動関数には、NEPL の引数を供給する呼び出し元が存在しない。
/// ライブラリの場合は呼び出し規約を保持し、ホスト側から引数を受け取る。
pub(super) fn emit_main_wrapper(
    prepared: &PreparedLlvmProgram,
    ident: &Ident,
    resolved: &str,
    out: &mut String,
) -> Result<(), LlvmCodegenError> {
    let entry = &ident.name;
    let fail = |reason: String| {
        let span = ident.span;
        let code = entry_code();
        LlvmCodegenError::CodegenDiagnostic {
            diagnostic: Diagnostic::error_with_code(code, reason, span)
                .with_help("use a parameterless entry returning i32 or unit, or pass --llvm-library to call it from another program"),
        }
    };
    let program = &prepared.program;
    let (count, ret, call, diverges) = if let Some(func) = program
        .hir_module
        .functions
        .iter()
        .find(|func| func.name == resolved && matches!(func.body, HirBody::Block(_)))
    {
        let types = &program.types;
        let kind = types.get(types.resolve_id(func.result));
        if !matches!(kind, TypeKind::I32 | TypeKind::Unit | TypeKind::Never) {
            return Err(fail(format!(
                "entry `{entry}` returns {}, but main requires an i32 exit code or unit",
                types.type_to_string(func.result)
            )));
        }
        (
            func.params.len(),
            llty_for_type(types, func.result),
            ll_symbol(resolved),
            matches!(kind, TypeKind::Never),
        )
    } else {
        // モジュール直下の LLVM IR には HIR の関数宣言が存在しない。
        let Some(source) = out
            .lines()
            .find(|line| crate::llvm_ir::parse_defined_function_name(line) == Some(resolved))
        else {
            return Err(fail(format!(
                "cannot find the LLVM definition of entry `{entry}`"
            )));
        };
        let Some((_, ret, params)) = parse_define_signature(source) else {
            return Err(fail(format!(
                "cannot determine the signature of LLVM entry `{entry}`"
            )));
        };
        if matches!(ret, LlTy::I32) && !source.trim_start().starts_with("define i32 ") {
            return Err(fail(format!(
                "entry `{entry}` must return i32 or void to be called by main"
            )));
        }
        let call = if source.contains("@\"") {
            ll_symbol(resolved)
        } else {
            format!("@{resolved}")
        };
        (params.len(), ret, call, false)
    };
    if count != 0 {
        let noun = if count == 1 { "argument" } else { "arguments" };
        return Err(fail(format!(
            "entry `{entry}` requires {count} {noun}, but the generated main function supplies none"
        )));
    }
    let body = match ret {
        LlTy::I32 => {
            format!("  %0 = call i32 {call}()\n  ret i32 %0")
        }
        LlTy::Void if diverges => format!("  call void {call}()\n  unreachable"),
        LlTy::Void => format!("  call void {call}()\n  ret i32 0"),
        _ => {
            return Err(fail(format!(
                "entry `{entry}` returns {}, but the generated main function requires i32 or unit",
                ret.ir()
            )))
        }
    };
    out.push_str(&format!("define i32 @main() {{\nentry:\n{body}\n}}\n\n"));
    Ok(())
}

/// 同じ標準ライブラリの関数を複数のオブジェクトに含めても、名前が衝突しないようにする。
/// NEPL が生成する定義と既定のリンケージの生の定義を対象とし、外部宣言は保持する。
pub(super) fn library_ir(entry: &Ident, ir: &str) -> Result<String, LlvmCodegenError> {
    let mut exported = false;
    let mut output = String::with_capacity(ir.len());
    for line in ir.split_inclusive('\n') {
        if let Some(name) = crate::llvm_ir::parse_defined_function_name(line) {
            let trimmed = line.trim_start();
            let signature = trimmed["define ".len()..].trim_start();
            let linkage = signature.split_whitespace().next().unwrap_or_default();
            if entry.name == name {
                exported |= !matches!(linkage, "internal" | "private");
            } else if parse_llty_token(linkage).is_some() {
                output.push_str(&line[..line.len() - trimmed.len()]);
                output.push_str("define internal ");
                output.push_str(signature);
                continue;
            }
        }
        output.push_str(line);
    }
    if !exported {
        let diagnostic = Diagnostic::error_with_code(
            entry_code(),
            format!(
                "entry `{}` has no externally visible LLVM definition under that name",
                entry.name
            ),
            entry.span,
        )
        .with_help("use #entry followed by the unique name of a function that the host can call");
        return Err(LlvmCodegenError::CodegenDiagnostic { diagnostic });
    }
    Ok(output)
}

/// プロセス終了時に下位 8 ビットしか残らない環境でも、ホストが i32 全体を
/// 記録できるようにする。通常のコマンドと同じ起動関数を一度だけ呼び出す。
pub(super) fn test_harness_ir(span: Span, ir: &str) -> Result<String, LlvmCodegenError> {
    const SYMBOL: &str = "nepl_test_main";
    let fail = |message: &str, help: &str| LlvmCodegenError::CodegenDiagnostic {
        diagnostic: Diagnostic::error_with_code(entry_code(), message, span).with_help(help),
    };
    if !ir
        .lines()
        .filter_map(parse_define_signature)
        .any(|(name, ret, args)| name == "main" && ret == LlTy::I32 && args.is_empty())
    {
        return Err(fail(
            "the LLVM test harness needs an entry that takes no arguments and returns i32",
            "select a zero-argument function with #entry",
        ));
    }
    let target = ll_symbol(SYMBOL);
    let mut output = String::with_capacity(ir.len());
    for line in ir.split_inclusive('\n') {
        if crate::llvm_ir::global_symbols(line)
            .any(|range| line[range.start + 1..range.end].trim_matches('"') == SYMBOL)
        {
            return Err(fail(
                "the LLVM module already uses the test harness symbol `nepl_test_main`",
                "choose a different name for this global symbol",
            ));
        }
        append_llvm_line_with_symbol(&mut output, line, "@main", "@\"main\"", &target);
    }
    Ok(output)
}
