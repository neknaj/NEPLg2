//! LLVM IR 生成（core 側）
//!
//! このモジュールは AST から LLVM IR テキストを生成する責務のみを持つ。
//! clang 実行などのホスト依存処理は `nepl-cli` 側で扱う。

extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::ast::Directive;
use crate::ast::{Block, FnBody, Ident, Literal, Module, PrefixExpr, PrefixItem, Stmt, TypeExpr};
use crate::backend_scalar_type::BackendScalarType;
use crate::compiler::{self, BuildProfile, CompileTarget, PreparedLlvmProgram};
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::DiagnosticCode;
use crate::hir::{
    FuncRef, HirBlock, HirBody, HirExpr, HirExprKind, HirFunction, HirMatchBindMode,
    HirMatchPattern, HirModule,
};
use crate::intrinsic_kinds::ScalarIntrinsicKind;
use crate::layout::{
    enum_payload_offset_bytes, intrinsic_storage_type, is_aggregate_storage_type,
    storage_align_bytes, storage_size_bytes,
};
use crate::llvm_ir::{
    collect_defined_functions_from_llvmir_block, parse_declared_or_defined_function_name,
};
use crate::resource_primitives::{CollectionSlotBorrowPrimitive, CollectionSlotLifecyclePrimitive};
use crate::runtime_helpers::allocator_symbol;
use crate::scalar_primitives::I32ArithmeticPrimitive;
use crate::source_map::SourceMap;
use crate::span::Span;
use crate::target_precheck::{self, ActiveRawBody};
use crate::types::{TypeCtx, TypeId, TypeKind};

/// 引数や演算対象が制御を返さなければ、外側の式もそこで終了する。
/// unit の式は通常どおり評価を継続できる。
macro_rules! continuing_value {
    ($expr:expr) => {
        match $expr? {
            Lowered::Value(value) => Some(value),
            Lowered::Unit => None,
            Lowered::Diverged => return Ok(Lowered::Diverged),
        }
    };
}

mod aggregate;
mod entry;
mod runtime_frame;
mod scalar_intrinsic;
mod type_map;

use aggregate::aggregate_field_layout;
use type_map::llty_for_type;

/// LLVM IR 生成時のエラー。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LlvmCodegenError {
    MissingLlvmIrBlock,
    TypecheckFailed { reason: String },
    MissingEntryFunction { function: String },
    CodegenDiagnostic { diagnostic: Diagnostic },
}

impl core::fmt::Display for LlvmCodegenError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            LlvmCodegenError::MissingLlvmIrBlock => {
                write!(
                    f,
                    "llvm target requires at least one #llvmir block in module/function body"
                )
            }
            LlvmCodegenError::TypecheckFailed { reason } => {
                write!(
                    f,
                    "failed to typecheck module for llvm lowering: {}",
                    reason
                )
            }
            LlvmCodegenError::MissingEntryFunction { function } => write!(
                f,
                "entry function '{}' was not found in lowered module",
                function
            ),
            LlvmCodegenError::CodegenDiagnostic { diagnostic } => write!(
                f,
                "llvm codegen failed: {}",
                summarize_diagnostics_for_message(core::slice::from_ref(diagnostic))
            ),
        }
    }
}

fn llvm_codegen_error(
    message: impl Into<String>,
    span: Span,
    code: DiagnosticCode,
) -> LlvmCodegenError {
    LlvmCodegenError::CodegenDiagnostic {
        diagnostic: Diagnostic::error_with_code(code, message, span),
    }
}

macro_rules! llvm_codegen_bail {
    ($($arg:tt)*) => {{
        return Err(llvm_codegen_error(
            format!($($arg)*),
            Span::dummy(),
            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(crate::diagnostic_codes::LlvmDiagnosticCode::HirUnsupported)),
        ));
    }};
}

/// 到達可能な HIR 関数と有効な `#llvmir` ブロックから実行形式用の LLVM IR を生成する。
pub fn emit_ll_from_module(module: &Module) -> Result<String, LlvmCodegenError> {
    emit_ll_from_module_for_target(module, CompileTarget::Llvm, BuildProfile::Debug, false)
}

/// `target/profile` 条件を評価しながら LLVM IR を生成する。
pub fn emit_ll_from_module_for_target(
    module: &Module,
    target: CompileTarget,
    profile: BuildProfile,
    minify: bool,
) -> Result<String, LlvmCodegenError> {
    emit_ll_from_module_for_target_with_source_map(module, target, profile, minify, None)
}

pub fn emit_ll_from_module_for_target_with_source_map(
    module: &Module,
    target: CompileTarget,
    profile: BuildProfile,
    minify: bool,
    source_map: Option<&SourceMap>,
) -> Result<String, LlvmCodegenError> {
    emit_ll_from_module_for_target_with_test_mode_and_source_map(
        module, target, profile, false, minify, source_map,
    )
}

pub fn emit_ll_from_module_for_target_with_test_mode_and_source_map(
    module: &Module,
    target: CompileTarget,
    profile: BuildProfile,
    test_mode: bool,
    minify: bool,
    source_map: Option<&SourceMap>,
) -> Result<String, LlvmCodegenError> {
    emit_ll_with_options(
        module,
        target,
        profile,
        LlvmEmitOptions {
            test_mode,
            minify,
            ..LlvmEmitOptions::default()
        },
        source_map,
    )
}

/// LLVM の入口と呼び出し規約を選択する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LlvmEntry {
    /// プロセスを起動する引数なしの main を生成する。
    #[default]
    Command,
    /// 選択した関数の引数と戻り値を保持する。
    Library,
    /// コマンドと同じ規約の関数をテスト用の main から呼び出す。
    TestHarness,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LlvmEmitOptions {
    pub test_mode: bool,
    pub minify: bool,
    pub entry: LlvmEntry,
}

pub fn emit_ll_with_options(
    module: &Module,
    target: CompileTarget,
    profile: BuildProfile,
    options: LlvmEmitOptions,
    source_map: Option<&SourceMap>,
) -> Result<String, LlvmCodegenError> {
    let LlvmEmitOptions {
        test_mode,
        minify,
        entry: entry_mode,
    } = options;
    let library = entry_mode == LlvmEntry::Library;
    let mut out = String::new();
    let entries = entry::active_entries(module, target, profile, test_mode);
    let library_entry = if library {
        Some(entry::library_entry(module, &entries)?)
    } else {
        None
    };
    let entry_names: Vec<_> = entries.iter().map(|entry| entry.name.clone()).collect();
    let prepared = compiler::prepare_module_for_llvm_codegen_with_source_map_and_test_mode(
        module,
        target,
        profile,
        test_mode,
        &entry_names,
        source_map,
    )
    .map_err(map_core_error_to_llvm_codegen_error)?;
    let reachable_hint = (!prepared.reachable_set.is_empty()).then_some(&prepared.reachable_set);
    let (raw_call_requirements, raw_name_counts) = if prepared.resolved_entries.is_empty() {
        (
            collect_required_raw_calls_fixed_point(module, target, profile, test_mode),
            collect_active_ast_raw_name_counts(module, target, profile, test_mode),
        )
    } else {
        (Vec::new(), BTreeMap::new())
    };
    let mut raw_canonical_taken: BTreeSet<String> = BTreeSet::new();
    let mut selected_raw_ll_sigs: BTreeSet<String> = BTreeSet::new();
    let mut emitted_functions: Vec<String> = Vec::new();
    for idx in target_precheck::active_stmt_indices_with_test_mode(
        &module.root,
        target,
        profile,
        test_mode,
    ) {
        let stmt = &module.root.items[idx];

        match stmt {
            Stmt::LlvmIr(block) => {
                collect_defined_functions_from_llvmir_block(block, &mut emitted_functions);
                append_llvmir_block(&mut out, block);
            }
            // HIR に入口がある場合、関数本体は解決済みの名前で一度だけ出力する。
            Stmt::FnDef(_) if !prepared.resolved_entries.is_empty() => {}
            Stmt::FnDef(def) => match &def.body {
                FnBody::LlvmIr(block) => {
                    if !should_emit_ast_llvmir_fn(
                        def,
                        reachable_hint,
                        raw_call_requirements.as_slice(),
                    ) {
                        continue;
                    }
                    if !raw_call_requirements.is_empty() {
                        if let Some((ps, ret)) = ast_fn_signature_llty(&def.signature) {
                            let key =
                                raw_abi_signature_key(def.name.name.as_str(), ps.as_slice(), ret);
                            if selected_raw_ll_sigs.contains(key.as_str()) {
                                continue;
                            }
                            selected_raw_ll_sigs.insert(key);
                        }
                    }
                    let normalized = normalize_ast_raw_llvmir_block(
                        def,
                        block,
                        &raw_name_counts,
                        &mut raw_canonical_taken,
                    );
                    collect_defined_functions_from_llvmir_block(
                        &normalized,
                        &mut emitted_functions,
                    );
                    append_llvmir_block(&mut out, &normalized);
                }
                FnBody::Parsed(block) => {
                    if !is_ast_fn_reachable(def.name.name.as_str(), reachable_hint) {
                        continue;
                    }
                    match target_precheck::select_active_raw_body_with_test_mode(
                        block,
                        target,
                        profile,
                        test_mode,
                        def.name.name.as_str(),
                    ) {
                        Ok(Some(ActiveRawBody::LlvmIr(raw))) => {
                            let normalized = normalize_ast_raw_llvmir_block(
                                def,
                                raw,
                                &raw_name_counts,
                                &mut raw_canonical_taken,
                            );
                            collect_defined_functions_from_llvmir_block(
                                &normalized,
                                &mut emitted_functions,
                            );
                            append_llvmir_block(&mut out, &normalized);
                        }
                        Ok(Some(ActiveRawBody::Wasm(_))) => {
                            return Err(llvm_codegen_error(
                                format!(
                                    "wasm raw body reached llvm codegen in function '{}'",
                                    def.name.name
                                ),
                                def.name.span,
                                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(crate::diagnostic_codes::LlvmDiagnosticCode::RawBodyMismatch)),
                            ));
                        }
                        Ok(None) => {
                            if let Some(lowered) = lower_parsed_fn_with_gates(
                                def.name.name.as_str(),
                                &def.signature,
                                &def.params,
                                block,
                                target,
                                profile,
                                test_mode,
                            ) {
                                emitted_functions.push(def.name.name.clone());
                                out.push_str(&lowered);
                                out.push('\n');
                            }
                        }
                        Err(diag) => {
                            return Err(LlvmCodegenError::CodegenDiagnostic { diagnostic: diag });
                        }
                    }
                }
                FnBody::Wasm(_) => {
                    if is_ast_fn_reachable(def.name.name.as_str(), reachable_hint) {
                        return Err(llvm_codegen_error(
                            format!(
                                "wasm function body reached llvm codegen in function '{}'",
                                def.name.name
                            ),
                            def.name.span,
                            DiagnosticCode::Backend(
                                crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                                    crate::diagnostic_codes::LlvmDiagnosticCode::RawBodyMismatch,
                                ),
                            ),
                        ));
                    }
                }
            },
            _ => {}
        }
    }

    if let Some(ident) = entries.last() {
        let entry = &ident.name;
        let mut resolved_entry = entry.clone();
        if !emitted_functions.iter().any(|n| n == entry) {
            resolved_entry = try_lower_entry_from_hir(
                &prepared,
                entry.as_str(),
                library,
                &mut out,
                &mut emitted_functions,
            )?;
        }
        if !emitted_functions.iter().any(|n| n == &resolved_entry) {
            return Err(LlvmCodegenError::MissingEntryFunction {
                function: resolved_entry.clone(),
            });
        }
        if !library && resolved_entry != "main" {
            if emitted_functions.iter().any(|n| n == "main") {
                return Err(entry::main_conflict(ident));
            }
            entry::emit_main_wrapper(&prepared, ident, &resolved_entry, &mut out)?;
        }
    }

    emit_required_externs(&prepared, &mut out, &mut emitted_functions);
    emit_alloc_alias_if_needed(&mut out);
    let mut final_out = deduplicate_overloaded_llvm_symbols(out.as_str());
    if let Some(entry) = library_entry {
        final_out = entry::library_ir(entry, &final_out)?;
    } else if entry_mode == LlvmEntry::TestHarness {
        let span = entries.last().map_or(module.root.span, |entry| entry.span);
        final_out = entry::test_harness_ir(span, &final_out)?;
    }
    if target == CompileTarget::LlvmWindows {
        final_out = windows_x64_module(&final_out, module.root.span)?;
    }
    if minify {
        Ok(minify_ll_text(&final_out))
    } else {
        Ok(final_out)
    }
}

/// 有効な生の LLVM IR に同じ指定があっても、モジュールの先頭に一度だけ出力する。
/// 異なる対象の指定は、OS ごとの条件分岐と実行時の呼び出し規約を不一致にする。
fn windows_x64_module(ir: &str, span: Span) -> Result<String, LlvmCodegenError> {
    const TRIPLE: &str = "x86_64-pc-windows-msvc";
    let mut out = format!("target triple = \"{TRIPLE}\"\n");
    out.reserve(ir.len());
    for line in ir.split_inclusive('\n') {
        if let Some((key, value)) = line.split_once('=') {
            if key.split_ascii_whitespace().eq(["target", "triple"]) {
                let value = value.split_once(';').map_or(value, |(text, _)| text).trim();
                if value.strip_prefix('"').and_then(|s| s.strip_suffix('"')) != Some(TRIPLE) {
                    return Err(llvm_codegen_error(
                        format!("--target llvm-windows requires target triple \"{TRIPLE}\", found {value}"),
                        span,
                        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                            crate::diagnostic_codes::LlvmDiagnosticCode::RawBodyMismatch,
                        )),
                    ));
                }
                continue;
            }
        }
        out.push_str(line);
    }
    Ok(out)
}

fn map_core_error_to_llvm_codegen_error(err: crate::error::CoreError) -> LlvmCodegenError {
    match err {
        crate::error::CoreError::Diagnostics(diags) => LlvmCodegenError::TypecheckFailed {
            reason: summarize_diagnostics_for_message(diags.as_slice()),
        },
        other => LlvmCodegenError::TypecheckFailed {
            reason: other.to_string(),
        },
    }
}

fn is_ast_fn_reachable(name: &str, reachable_hint: Option<&BTreeSet<String>>) -> bool {
    match reachable_hint {
        None => true,
        Some(set) => set.contains(name),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RawCallRequirement {
    name: String,
    params: Vec<LlTy>,
    ret: LlTy,
}

fn should_emit_ast_llvmir_fn(
    def: &crate::ast::FnDef,
    reachable_hint: Option<&BTreeSet<String>>,
    raw_reqs: &[RawCallRequirement],
) -> bool {
    if !is_ast_fn_reachable(def.name.name.as_str(), reachable_hint) {
        return false;
    }
    if raw_reqs.is_empty() {
        return true;
    }
    let reqs_for_name = raw_reqs
        .iter()
        .filter(|r| r.name == def.name.name)
        .collect::<Vec<_>>();
    if reqs_for_name.is_empty() {
        return false;
    }
    let Some((params, ret)) = ast_fn_signature_llty(&def.signature) else {
        return false;
    };
    reqs_for_name
        .iter()
        .any(|r| r.ret == ret && r.params.as_slice() == params.as_slice())
}

fn ast_fn_signature_llty(sig: &TypeExpr) -> Option<(Vec<LlTy>, LlTy)> {
    let TypeExpr::Function { params, result, .. } = sig.as_unspanned() else {
        return None;
    };
    let mut ps = Vec::new();
    for p in params {
        let ty = llty_for_type_expr(p)?;
        if ty != LlTy::Void {
            ps.push(ty);
        }
    }
    let ret = llty_for_type_expr(result.as_ref())?;
    Some((ps, ret))
}

fn llty_for_type_expr(ty: &TypeExpr) -> Option<LlTy> {
    match ty.as_unspanned() {
        TypeExpr::Unit | TypeExpr::Never => Some(LlTy::Void),
        TypeExpr::I32 | TypeExpr::U8 | TypeExpr::Bool | TypeExpr::Char | TypeExpr::Str => {
            Some(LlTy::I32)
        }
        TypeExpr::F32 => Some(LlTy::F32),
        TypeExpr::Named(_) => match BackendScalarType::from_type_expr(ty) {
            Some(scalar) if scalar.is_wasm_i64() => Some(LlTy::I64),
            Some(scalar) if scalar.is_wasm_f64() => Some(LlTy::F64),
            Some(_) | None => Some(LlTy::I32),
        },
        TypeExpr::Reference(_, _)
        | TypeExpr::Boxed(_)
        | TypeExpr::Tuple(_)
        | TypeExpr::Apply(_, _)
        | TypeExpr::Label(_) => Some(LlTy::I32),
        TypeExpr::Function { .. } => Some(LlTy::I32),
        TypeExpr::Spanned(inner, _) => llty_for_type_expr(inner),
    }
}

fn collect_required_raw_calls_fixed_point(
    module: &Module,
    target: CompileTarget,
    profile: BuildProfile,
    test_mode: bool,
) -> Vec<RawCallRequirement> {
    #[derive(Debug, Clone)]
    struct Candidate<'a> {
        name: &'a str,
        params: Vec<LlTy>,
        ret: LlTy,
        block: &'a crate::ast::LlvmIrBlock,
    }
    let mut candidates: Vec<Candidate<'_>> = Vec::new();
    let mut reqs = Vec::new();
    for idx in target_precheck::active_stmt_indices_with_test_mode(
        &module.root,
        target,
        profile,
        test_mode,
    ) {
        let stmt = &module.root.items[idx];
        match stmt {
            Stmt::LlvmIr(block) => {
                collect_call_requirements_from_llvmir_block(block, &mut reqs);
            }
            Stmt::FnDef(def) => match &def.body {
                FnBody::LlvmIr(block) => {
                    if let Some((params, ret)) = ast_fn_signature_llty(&def.signature) {
                        candidates.push(Candidate {
                            name: def.name.name.as_str(),
                            params,
                            ret,
                            block,
                        });
                    }
                }
                FnBody::Parsed(block) => {
                    if let Ok(Some(ActiveRawBody::LlvmIr(raw))) =
                        target_precheck::select_active_raw_body_with_test_mode(
                            block,
                            target,
                            profile,
                            test_mode,
                            def.name.name.as_str(),
                        )
                    {
                        if let Some((params, ret)) = ast_fn_signature_llty(&def.signature) {
                            candidates.push(Candidate {
                                name: def.name.name.as_str(),
                                params,
                                ret,
                                block: raw,
                            });
                        }
                    }
                }
                FnBody::Wasm(_) => {}
            },
            _ => {}
        }
    }
    loop {
        let mut changed = false;
        for c in &candidates {
            let selected = reqs.iter().any(|r| {
                r.name == c.name && r.ret == c.ret && r.params.as_slice() == c.params.as_slice()
            });
            if !selected {
                continue;
            }
            let before = reqs.len();
            collect_call_requirements_from_llvmir_block(c.block, &mut reqs);
            if reqs.len() != before {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    reqs
}

fn collect_active_ast_raw_name_counts(
    module: &Module,
    target: CompileTarget,
    profile: BuildProfile,
    test_mode: bool,
) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for idx in target_precheck::active_stmt_indices_with_test_mode(
        &module.root,
        target,
        profile,
        test_mode,
    ) {
        let stmt = &module.root.items[idx];
        let Some(def) = (match stmt {
            Stmt::FnDef(def) => Some(def),
            _ => None,
        }) else {
            continue;
        };
        let has_raw = match &def.body {
            FnBody::LlvmIr(_) => true,
            FnBody::Parsed(block) => matches!(
                target_precheck::select_active_raw_body_with_test_mode(
                    block,
                    target,
                    profile,
                    test_mode,
                    def.name.name.as_str()
                ),
                Ok(Some(ActiveRawBody::LlvmIr(_)))
            ),
            FnBody::Wasm(_) => false,
        };
        if !has_raw {
            continue;
        }
        let entry = out.entry(def.name.name.clone()).or_insert(0);
        *entry += 1;
    }
    out
}

fn normalize_ast_raw_llvmir_block(
    def: &crate::ast::FnDef,
    block: &crate::ast::LlvmIrBlock,
    raw_name_counts: &BTreeMap<String, usize>,
    raw_canonical_taken: &mut BTreeSet<String>,
) -> crate::ast::LlvmIrBlock {
    let name = def.name.name.as_str();
    let Some(count) = raw_name_counts.get(name) else {
        return block.clone();
    };
    if *count <= 1 {
        return block.clone();
    }
    if !raw_canonical_taken.contains(name) {
        raw_canonical_taken.insert(String::from(name));
        return block.clone();
    }
    let suffix = ast_signature_suffix(&def.signature);
    let target_symbol = format!("{}__raw_{}", name, suffix);
    rewrite_llvmir_symbol(block, name, target_symbol.as_str())
}

fn ast_signature_suffix(sig: &TypeExpr) -> String {
    let Some((params, ret)) = ast_fn_signature_llty(sig) else {
        return String::from("unknown");
    };
    let mut s = String::new();
    for (i, p) in params.iter().enumerate() {
        if i > 0 {
            s.push('_');
        }
        s.push_str(p.ir());
    }
    s.push_str("_to_");
    s.push_str(ret.ir());
    s
}

fn rewrite_llvmir_symbol(
    block: &crate::ast::LlvmIrBlock,
    from: &str,
    to: &str,
) -> crate::ast::LlvmIrBlock {
    let plain = format!("@{from}");
    let quoted = ll_symbol(from);
    let target = ll_symbol(to);
    let mut lines = Vec::with_capacity(block.lines.len());
    for line in &block.lines {
        let mut rewritten = String::with_capacity(line.len());
        append_llvm_line_with_symbol(&mut rewritten, line, &plain, &quoted, &target);
        lines.push(rewritten);
    }
    crate::ast::LlvmIrBlock {
        lines,
        span: block.span,
    }
}

/// LLVM の識別子のみを置換し、コメント、文字列、名前の一部は保持する。
fn append_llvm_line_with_symbol(
    out: &mut String,
    line: &str,
    plain: &str,
    quoted: &str,
    target: &str,
) {
    let mut previous = 0;
    for range in crate::llvm_ir::global_symbols(line) {
        let symbol = &line[range.clone()];
        if symbol == plain || symbol == quoted {
            out.push_str(&line[previous..range.start]);
            out.push_str(target);
            previous = range.end;
        }
    }
    out.push_str(&line[previous..]);
}

fn collect_call_requirements_from_llvmir_block(
    block: &crate::ast::LlvmIrBlock,
    out: &mut Vec<RawCallRequirement>,
) {
    for line in &block.lines {
        if let Some(req) = parse_llvm_call_requirement(line) {
            if !out.iter().any(|e| e == &req) {
                out.push(req);
            }
        }
    }
}

fn parse_llvm_call_requirement(line: &str) -> Option<RawCallRequirement> {
    let trimmed = line.trim();
    let call_idx = trimmed.find("call ")?;
    let rest = &trimmed[(call_idx + 5)..];
    let at = rest.find('@')?;
    let ret_str = rest[..at].trim();
    let ret = parse_llty_token(ret_str)?;
    let after_at = &rest[(at + 1)..];
    let open = after_at.find('(')?;
    let close = after_at.rfind(')')?;
    if close < open {
        return None;
    }
    let mut name = after_at[..open].trim();
    if name.starts_with('"') && name.ends_with('"') && name.len() >= 2 {
        name = &name[1..name.len() - 1];
    }
    if name.is_empty() {
        return None;
    }
    let args = &after_at[(open + 1)..close];
    let mut params = Vec::new();
    for raw_arg in args.split(',') {
        let arg = raw_arg.trim();
        if arg.is_empty() {
            continue;
        }
        let ty_tok = arg.split_whitespace().next()?;
        params.push(parse_llty_token(ty_tok)?);
    }
    Some(RawCallRequirement {
        name: String::from(name),
        params,
        ret,
    })
}

fn parse_llty_token(tok: &str) -> Option<LlTy> {
    match tok.trim() {
        "void" => Some(LlTy::Void),
        "i32" | "i8" | "i1" => Some(LlTy::I32),
        "i64" => Some(LlTy::I64),
        "float" => Some(LlTy::F32),
        "double" => Some(LlTy::F64),
        _ => None,
    }
}

fn deduplicate_overloaded_llvm_symbols(src: &str) -> String {
    #[derive(Debug, Clone)]
    struct DefLine {
        idx: usize,
        name: String,
        ret: LlTy,
        params: Vec<LlTy>,
    }
    let mut lines = src.lines().map(String::from).collect::<Vec<_>>();
    let mut defs_by_name: BTreeMap<String, Vec<DefLine>> = BTreeMap::new();
    for (idx, line) in lines.iter().enumerate() {
        if let Some((name, ret, params)) = parse_define_signature(line.as_str()) {
            defs_by_name
                .entry(String::from(name))
                .or_default()
                .push(DefLine {
                    idx,
                    name: String::from(name),
                    ret,
                    params,
                });
        }
    }

    let mut rename_map: BTreeMap<String, String> = BTreeMap::new();
    for (name, defs) in defs_by_name {
        if defs.len() <= 1 {
            continue;
        }
        let canonical = 0usize;
        let mut serial = 0usize;
        for (i, d) in defs.iter().enumerate() {
            if i == canonical {
                continue;
            }
            let new_name = format!(
                "{}__ov{}_{}",
                name,
                serial,
                raw_abi_signature_key("", d.params.as_slice(), d.ret)
                    .trim_start_matches('|')
                    .replace("->", "_to_")
            );
            serial += 1;
            rename_map.insert(
                ir_sig_key(d.name.as_str(), d.params.as_slice(), d.ret),
                new_name.clone(),
            );
            if let Some(line) = lines.get_mut(d.idx) {
                *line = replace_signature_symbol_name(
                    line.as_str(),
                    d.name.as_str(),
                    new_name.as_str(),
                );
            }
        }
    }
    if rename_map.is_empty() {
        return src.to_string();
    }
    for line in &mut lines {
        if let Some(req) = parse_llvm_call_requirement(line.as_str()) {
            let k = ir_sig_key(req.name.as_str(), req.params.as_slice(), req.ret);
            if let Some(new_name) = rename_map.get(k.as_str()) {
                *line =
                    replace_call_symbol_name(line.as_str(), req.name.as_str(), new_name.as_str());
            }
        }
    }
    lines.join("\n")
}

fn ir_sig_key(name: &str, params: &[LlTy], ret: LlTy) -> String {
    raw_abi_signature_key(name, params, ret)
}

fn parse_define_signature(line: &str) -> Option<(&str, LlTy, Vec<LlTy>)> {
    let trimmed = line.trim_start();
    if !trimmed.starts_with("define ") {
        return None;
    }
    let at = trimmed.find('@')?;
    let ret_str = trimmed["define ".len()..at].trim();
    let ret = parse_llty_token(ret_str)?;
    let rest = &trimmed[(at + 1)..];
    let open = rest.find('(')?;
    let close = rest.rfind(')')?;
    if close < open {
        return None;
    }
    let mut name = rest[..open].trim();
    if name.starts_with('"') && name.ends_with('"') && name.len() >= 2 {
        name = &name[1..name.len() - 1];
    }
    if name.is_empty() {
        return None;
    }
    let args = &rest[(open + 1)..close];
    let mut params = Vec::new();
    for raw_arg in args.split(',') {
        let arg = raw_arg.trim();
        if arg.is_empty() {
            continue;
        }
        let ty_tok = arg.split_whitespace().next()?;
        params.push(parse_llty_token(ty_tok)?);
    }
    Some((name, ret, params))
}

fn replace_signature_symbol_name(line: &str, from: &str, to: &str) -> String {
    let from_plain = format!("@{}(", from);
    let from_quoted = format!("@\"{}\"(", from);
    let to_quoted = format!("@\"{}\"(", to);
    let mut out = String::from(line);
    out = out.replace(from_plain.as_str(), to_quoted.as_str());
    out.replace(from_quoted.as_str(), to_quoted.as_str())
}

fn replace_call_symbol_name(line: &str, from: &str, to: &str) -> String {
    replace_signature_symbol_name(line, from, to)
}

fn raw_abi_signature_key(name: &str, params: &[LlTy], ret: LlTy) -> String {
    let mut s = String::from(name);
    s.push('|');
    for p in params {
        s.push_str(p.ir());
        s.push(',');
    }
    s.push_str("->");
    s.push_str(ret.ir());
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LlTy {
    Void,
    I32,
    I64,
    F32,
    F64,
}

impl LlTy {
    fn ir(self) -> &'static str {
        match self {
            LlTy::Void => "void",
            LlTy::I32 => "i32",
            LlTy::I64 => "i64",
            LlTy::F32 => "float",
            LlTy::F64 => "double",
        }
    }
}

#[derive(Debug, Clone)]
struct FnSig {
    params: Vec<LlTy>,
    ret: LlTy,
    diverges: bool,
}

impl FnSig {
    fn new(types: &TypeCtx, params: impl Iterator<Item = TypeId>, result: TypeId) -> Self {
        Self {
            params: llvm_parameter_types(types, params),
            ret: llty_for_type(types, result),
            diverges: matches!(types.get(types.resolve_id(result)), TypeKind::Never),
        }
    }
}

/// 値の表現が不要な unit と、経路自体が終端した never を区別する。
enum Lowered {
    Value(LlValue),
    Unit,
    Diverged,
}

#[derive(Debug, Clone)]
struct LocalBinding {
    ptr: String,
    ty: LlTy,
    stable_bytes: Option<i64>,
}

#[derive(Debug, Clone)]
struct LlValue {
    ty: LlTy,
    repr: String,
}

/// 関数値の番号と線形メモリの使用状況をモジュール単位で共有する。
struct ModuleLowering {
    function_ids: BTreeMap<String, i32>,
    frames: runtime_frame::Plan,
    memory_global: &'static str,
    alloc_symbol: String,
    uses_memory: bool,
    uses_allocator: bool,
}

impl ModuleLowering {
    fn new(sigs: &BTreeMap<String, FnSig>, allocator: Option<&str>, out: &str) -> Self {
        let function_ids = sigs
            .keys()
            .enumerate()
            .map(|(index, name)| (name.clone(), index as i32 + 1))
            .collect();
        let memory_global = if allocator.is_some() || has_linear_memory(out) {
            "@__nepl_mem"
        } else {
            "@__nepl_fallback_mem"
        };
        Self {
            function_ids,
            frames: runtime_frame::Plan::default(),
            memory_global,
            alloc_symbol: ll_symbol(allocator.unwrap_or("__nepl_fallback_alloc")),
            uses_memory: false,
            uses_allocator: false,
        }
    }
}

fn has_linear_memory(out: &str) -> bool {
    out.lines().any(|line| line.trim_start().starts_with("@__nepl_mem ="))
}

struct LowerCtx<'a> {
    function_name: &'a str,
    sigs: &'a BTreeMap<String, FnSig>,
    module: &'a mut ModuleLowering,
    reachable: &'a BTreeSet<String>,
    strings: &'a [String],
    out: String,
    entry_slots: String,
    frame_size: Option<i64>,
    tmp_seq: usize,
    label_seq: usize,
    scopes: Vec<BTreeMap<String, LocalBinding>>,
}

impl<'a> LowerCtx<'a> {
    fn new(
        function_name: &'a str,
        sigs: &'a BTreeMap<String, FnSig>,
        reachable: &'a BTreeSet<String>,
        strings: &'a [String],
        module: &'a mut ModuleLowering,
    ) -> Self {
        let frame_size = module.frames.enabled(function_name).then_some(0);
        Self {
            function_name,
            sigs,
            reachable,
            strings,
            module,
            out: String::new(),
            entry_slots: String::new(),
            frame_size,
            tmp_seq: 0,
            label_seq: 0,
            scopes: Vec::new(),
        }
    }

    fn push_line(&mut self, line: &str) {
        self.out.push_str(line);
        self.out.push('\n');
    }

    /// 局所変数と分岐の合流値の格納先を関数の入口で一度だけ確保する。
    /// ポインタは生成器の load と store だけが使い、NEPL の値には含めない。
    fn stack_slot(&mut self, ty: LlTy) -> String {
        debug_assert_ne!(ty, LlTy::Void);
        let ptr = self.next_tmp();
        self.entry_slots.push_str(&format!("  {} = alloca {}\n", ptr, ty.ir()));
        ptr
    }

    fn result_slot(&mut self, ty: LlTy) -> Option<String> {
        (ty != LlTy::Void).then(|| self.stack_slot(ty))
    }

    /// LLVM の unreachable は実行不能であることを表明する。
    /// NEPL のトラップには実行を停止する命令も必要である。
    fn emit_trap(&mut self) {
        self.push_line("  call void @llvm.trap()");
        self.push_line("  unreachable");
    }

    fn emit_alloc_call(&mut self, size: i64) -> String {
        let ptr = self.next_tmp();
        self.emit_alloc_into(&ptr, size);
        ptr
    }

    fn emit_alloc_into(&mut self, ptr: &str, size: i64) {
        self.module.uses_allocator = true;
        // 大きさが 0 の集成型にも、確保失敗と区別できるアドレスを与える。
        let size = if size == 0 { 1 } else { size };
        self.push_line(&format!(
            "  {} = call i32 {}(i32 {})",
            ptr, self.module.alloc_symbol, size
        ));
        let adjusted = self.next_tmp();
        let valid = self.next_tmp();
        let ok = self.next_label("alloc_ok");
        let failed = self.next_label("alloc_failed");
        // 1 <= ptr <= 64 MiB - size を、0 を含めて符号なし比較一回で検査する。
        let limit = if (1..=67_108_864).contains(&size) {
            67_108_864 - size
        } else {
            0
        };
        self.push_line(&format!("  {} = sub i32 {}, 1", adjusted, ptr));
        self.push_line(&format!("  {} = icmp ult i32 {}, {}", valid, adjusted, limit));
        self.push_line(&format!("  br i1 {}, label %{}, label %{}", valid, ok, failed));
        self.push_line(&format!("{}:", failed));
        self.emit_trap();
        self.push_line(&format!("{}:", ok));
    }

    fn next_tmp(&mut self) -> String {
        let name = format!("%t{}", self.tmp_seq);
        self.tmp_seq += 1;
        name
    }

    fn next_label(&mut self, prefix: &str) -> String {
        let label = format!("{}_{}", prefix, self.label_seq);
        self.label_seq += 1;
        label
    }

    fn begin_scope(&mut self) {
        self.scopes.push(BTreeMap::new());
    }

    fn end_scope(&mut self) {
        self.scopes.pop();
    }

    fn bind_local(&mut self, name: &str, ptr: String, ty: LlTy) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), LocalBinding { ptr, ty, stable_bytes: None });
        }
    }

    fn bind_zero_sized_local(&mut self, name: &str) {
        self.bind_local(name, String::new(), LlTy::Void);
    }

    fn lookup_local_current(&self, name: &str) -> Option<&LocalBinding> {
        self.scopes.last().and_then(|scope| scope.get(name))
    }

    fn lookup_local(&self, name: &str) -> Option<&LocalBinding> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(v);
            }
        }
        None
    }

    fn lookup_local_fuzzy(&self, name: &str) -> Option<&LocalBinding> {
        if let Some(v) = self.lookup_local(name) {
            return Some(v);
        }
        if let Some((base, _)) = name.split_once("__") {
            return self.lookup_local(base);
        }
        None
    }

    fn function_id_of(&self, name: &str) -> Option<i32> {
        self.module.function_ids.get(name).copied()
    }

    fn linear_i8_ptr_from_i32(&mut self, offset_i32: &str) -> String {
        self.module.uses_memory = true;
        let idx_i64 = self.next_tmp();
        let ptr_i8 = self.next_tmp();
        self.push_line(&format!("  {} = zext i32 {} to i64", idx_i64, offset_i32));
        self.push_line(&format!(
            "  {} = getelementptr [67108864 x i8], [67108864 x i8]* {}, i64 0, i64 {}",
            ptr_i8, self.module.memory_global, idx_i64
        ));
        ptr_i8
    }

    fn linear_typed_ptr_from_i32(&mut self, offset_i32: &str, ty: LlTy) -> String {
        let base_i8 = self.linear_i8_ptr_from_i32(offset_i32);
        let typed_ptr = self.next_tmp();
        self.push_line(&format!(
            "  {} = bitcast i8* {} to {}*",
            typed_ptr,
            base_i8,
            ty.ir()
        ));
        typed_ptr
    }
}

fn llvm_i8_ptr_at(ctx: &mut LowerCtx<'_>, base_ptr: &str, offset: i64) -> String {
    if offset == 0 {
        return base_ptr.to_string();
    }
    let out = ctx.next_tmp();
    ctx.push_line(&format!(
        "  {} = getelementptr i8, i8* {}, i64 {}",
        out, base_ptr, offset
    ));
    out
}

fn emit_zero_linear_bytes_llvm(ctx: &mut LowerCtx<'_>, base_ptr: &str, size: i32) {
    for off in 0..size {
        let dst = llvm_i8_ptr_at(ctx, base_ptr, off as i64);
        ctx.push_line(&format!("  store i8 0, i8* {}, align 1", dst));
    }
}

fn emit_copy_linear_bytes_llvm(
    ctx: &mut LowerCtx<'_>,
    dst_base: &str,
    dst_offset: i64,
    src_base: &str,
    src_offset: i64,
    size: i64,
) {
    for off in 0..size {
        let src = llvm_i8_ptr_at(ctx, src_base, src_offset + off);
        let byte = ctx.next_tmp();
        let dst = llvm_i8_ptr_at(ctx, dst_base, dst_offset + off);
        ctx.push_line(&format!("  {} = load i8, i8* {}, align 1", byte, src));
        ctx.push_line(&format!("  store i8 {}, i8* {}, align 1", byte, dst));
    }
}

/// 外部関数の宣言は、実際に出力した LLVM IR と HIR の到達可能な関数から選ぶ。
/// 生の LLVM IR にしか現れない呼び出しでも、NEPL の局所名とリンク名を対応付ける。
fn emit_required_externs(
    prepared: &PreparedLlvmProgram,
    out: &mut String,
    emitted: &mut Vec<String>,
) {
    let hir = &prepared.program.hir_module;
    if hir.externs.is_empty() {
        return;
    }
    let types = &prepared.program.types;
    let mut raw_calls = BTreeSet::new();
    let mut declared = BTreeSet::new();
    for line in out.lines() {
        if let Some(name) = parse_declared_or_defined_function_name(line) {
            declared.insert(String::from(name));
        } else if let Some(name) = crate::effects::llvm_direct_callee(line) {
            raw_calls.insert(name);
        }
    }
    let required = |name: &str| prepared.reachable_set.contains(name) || raw_calls.contains(name);
    for external in &hir.externs {
        let local = external.local_name.as_str();
        let link = external.name.as_str();
        let base = find_mangled_signature_separator(local)
            .map(|i| &local[..i])
            .filter(|name| required(*name));
        let needs_local = required(local) || base.is_some();
        if !needs_local && !required(link) {
            continue;
        }
        let sig = FnSig::new(types, external.params.iter().copied(), external.result);
        if declared.insert(external.name.clone()) {
            let params = sig
                .params
                .iter()
                .map(|ty| ty.ir())
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!(
                "declare {} {}({})\n",
                sig.ret.ir(),
                ll_symbol(link),
                params
            ));
            emitted.push(external.name.clone());
        }
        if needs_local && local != link {
            emit_alias_to_symbol(local, link, &sig, out, emitted);
        }
        if let Some(base) = base {
            emit_alias_to_symbol(base, local, &sig, out, emitted);
        }
    }
}

fn try_lower_entry_from_hir(
    prepared: &PreparedLlvmProgram,
    entry: &str,
    library: bool,
    out: &mut String,
    emitted_functions: &mut Vec<String>,
) -> Result<String, LlvmCodegenError> {
    let types = &prepared.program.types;
    let hir = &prepared.program.hir_module;
    let mut function_map: BTreeMap<String, &HirFunction> = BTreeMap::new();
    for f in &hir.functions {
        if crate::wasm_shared::should_skip_wasm_codegen_for_generic(types, f) {
            continue;
        }
        function_map.insert(f.name.clone(), f);
    }
    let Some(resolved_entry) = prepared.resolved_entries.get(entry) else {
        return Err(LlvmCodegenError::MissingEntryFunction {
            function: String::from(entry),
        });
    };

    let sigs = collect_hir_signatures(types, hir);
    let alloc_helper_symbol = allocator_symbol(types, hir);
    let mut raw_symbols = BTreeSet::new();
    for line in out.lines() {
        crate::llvm_ir::collect_global_names(line, &mut raw_symbols);
    }
    let mut lowering = ModuleLowering::new(&sigs, alloc_helper_symbol, out);
    lowering.frames = runtime_frame::Plan::prepare(
        prepared, &function_map, alloc_helper_symbol, &raw_symbols,
    ).unwrap_or_default();

    if !prepared.reachable_set.is_empty() {
        out.push('\n');
    }

    for name in &prepared.reachable_set {
        if emitted_functions.iter().any(|n| n == name) {
            continue;
        }
        let Some(func) = function_map.get(name.as_str()) else {
            continue;
        };
        match &func.body {
            HirBody::LlvmIr(raw) => {
                out.push_str(&format!("; nepl: function {} (raw llvmir)\n", name));
                // 生の本体も型検査で選んだ関数に属する。bool と i32 は LLVM 上で
                // 同じ型になるため、引数の表現から元のオーバーロードを復元できない。
                let normalized;
                let block = if name != &func.origin_name {
                    normalized = rewrite_llvmir_symbol(raw, &func.origin_name, name);
                    &normalized
                } else {
                    raw
                };
                if !block.lines.iter().any(|line| {
                    crate::llvm_ir::parse_defined_function_name(line) == Some(name.as_str())
                }) {
                    return Err(llvm_codegen_error(
                        format!(
                            "the #llvmir body of '{}' must define @{}; use the same name as the NEPL function",
                            func.origin_name, func.origin_name
                        ),
                        raw.span,
                        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                            crate::diagnostic_codes::LlvmDiagnosticCode::RawBodyMismatch,
                        )),
                    ));
                }
                for line in &block.lines {
                    crate::llvm_ir::collect_global_names(line, &mut raw_symbols);
                }
                collect_defined_functions_from_llvmir_block(block, emitted_functions);
                append_llvmir_block(out, block);
            }
            HirBody::Wasm(_) => {
                llvm_codegen_bail!(
                    "internal compiler error: llvm lowering reached wasm body after precheck in function '{}'",
                    func.name
                );
            }
            HirBody::Block(block) => {
                out.push_str(&format!("; nepl: function {} (lowered block)\n", name));
                let lowered = lower_hir_function(
                    &types,
                    &hir,
                    &sigs,
                    &prepared.reachable_set,
                    &mut lowering,
                    func,
                    block,
                )?;
                out.push_str(&lowered);
                out.push('\n');
                emitted_functions.push(name.clone());
            }
        }
    }

    // floor などの数学関数の名前は LLVM が生成する libm 呼び出しにも使われる。
    // 無条件に公開すると、libm の代わりに同じ関数へ再帰する。
    for (public, target) in &prepared.resolved_entries {
        if (library || public != "main") && public != target {
            if let Some(sig) = sigs.get(target) {
                emit_alias_to_symbol(public, target, sig, out, emitted_functions);
            }
        }
    }
    for symbol in raw_symbols {
        if (!library && symbol == "main") || emitted_functions.contains(&symbol) {
            continue;
        }
        let mut targets = function_map.values().filter(|f| {
            f.origin_name == symbol && prepared.reachable_set.contains(&f.name)
        });
        let Some(target) = targets.next() else { continue };
        if targets.next().is_some() {
            return Err(llvm_codegen_error(
                format!(
                    "raw LLVM reference @{symbol} matches multiple NEPL functions; call the selected overload through a uniquely named NEPL function"
                ),
                target.span,
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                    crate::diagnostic_codes::LlvmDiagnosticCode::RawBodyMismatch,
                )),
            ));
        }
        if let Some(sig) = sigs.get(&target.name) {
            emit_alias_to_symbol(&symbol, &target.name, sig, out, emitted_functions);
        }
    }

    if resolved_entry == "main" && emitted_functions.iter().any(|n| n == "__nepl_entry_main") {
        out.push_str("define i32 @main() {\nentry:\n  call void @__nepl_entry_main()\n");
        if sigs.get("main").is_some_and(|sig| sig.diverges) {
            out.push_str("  unreachable\n}\n\n");
        } else {
            out.push_str("  ret i32 0\n}\n\n");
        }
        emitted_functions.push(String::from("main"));
    }

    // 到達可能な式だけが線形メモリや確保関数を必要とする。LLVM の最適化を無効にしても
    // スカラー演算だけのモジュールにはヒープを配置しない。
    if lowering.uses_memory && !has_linear_memory(out) {
        out.push_str(&format!(
            "{} = internal global [67108864 x i8] zeroinitializer, align 16\n",
            lowering.memory_global
        ));
    }
    if lowering.uses_allocator && alloc_helper_symbol.is_none() {
        emit_fallback_allocator(out);
    }
    Ok(resolved_entry.clone())
}


fn emit_alias_to_symbol(
    mangled: &str,
    base: &str,
    sig: &FnSig,
    out: &mut String,
    emitted_functions: &mut Vec<String>,
) -> bool {
    let base_available =
        emitted_functions.iter().any(|n| n == base) || llvm_output_has_function(out, base);
    if !base_available {
        return false;
    }
    if emitted_functions.iter().any(|n| n == mangled) || llvm_output_has_function(out, mangled) {
        return false;
    }
    let params = sig
        .params
        .iter()
        .enumerate()
        .map(|(i, ty)| format!("{} %p{}", ty.ir(), i))
        .collect::<Vec<_>>();
    let call_args = sig
        .params
        .iter()
        .enumerate()
        .map(|(i, ty)| format!("{} %p{}", ty.ir(), i))
        .collect::<Vec<_>>()
        .join(", ");
    out.push_str(&format!(
        "define {} {}({}) {{\nentry:\n",
        sig.ret.ir(),
        ll_symbol(mangled),
        params.join(", ")
    ));
    if sig.ret == LlTy::Void {
        out.push_str(&format!("  call void {}({})\n", ll_symbol(base), call_args));
        if sig.diverges {
            out.push_str("  call void @llvm.trap()\n  unreachable\n");
        } else {
            out.push_str("  ret void\n");
        }
    } else {
        out.push_str(&format!(
            "  %0 = call {} {}({})\n",
            sig.ret.ir(),
            ll_symbol(base),
            call_args
        ));
        out.push_str(&format!("  ret {} %0\n", sig.ret.ir()));
    }
    out.push_str("}\n\n");
    emitted_functions.push(mangled.to_string());
    true
}

fn emit_fallback_allocator(out: &mut String) {
    out.push_str("@__nepl_fallback_heap = internal global i32 16, align 4\n");
    out.push_str("define internal i32 @__nepl_fallback_alloc(i32 %size) {\n");
    out.push_str("entry:\n");
    out.push_str("  %positive = icmp sgt i32 %size, 0\n");
    out.push_str("  %bounded = icmp ule i32 %size, 67108864\n");
    out.push_str("  %ok = and i1 %positive, %bounded\n");
    out.push_str("  br i1 %ok, label %alloc, label %ret_zero\n");
    out.push_str("alloc:\n");
    out.push_str("  %heap0 = load i32, i32* @__nepl_fallback_heap, align 4\n");
    out.push_str("  %add = add i32 %size, 7\n");
    out.push_str("  %q = sdiv i32 %add, 8\n");
    out.push_str("  %aligned = mul i32 %q, 8\n");
    out.push_str("  %next = add i32 %heap0, %aligned\n");
    out.push_str("  %fits = icmp ule i32 %next, 67108864\n");
    out.push_str("  br i1 %fits, label %commit, label %ret_zero\n");
    out.push_str("commit:\n");
    out.push_str("  store i32 %next, i32* @__nepl_fallback_heap, align 4\n");
    out.push_str("  ret i32 %heap0\n");
    out.push_str("ret_zero:\n");
    out.push_str("  ret i32 0\n");
    out.push_str("}\n\n");
}

fn find_mangled_signature_separator(name: &str) -> Option<usize> {
    let bytes = name.as_bytes();
    if bytes.len() < 3 {
        return None;
    }
    for i in 1..(bytes.len() - 1) {
        if bytes[i] == b'_' && bytes[i + 1] == b'_' {
            return Some(i);
        }
    }
    None
}

/// 生の LLVM IR から呼び出す alloc は、明示した外部関数や定義を優先する。
fn emit_alloc_alias_if_needed(out: &mut String) {
    if !out.contains("@alloc") && !out.contains("@\"alloc\"") {
        return;
    }
    if !out.lines().any(|line| crate::effects::llvm_direct_callee(line).as_deref() == Some("alloc"))
        || llvm_output_has_function(out, "alloc")
    {
        return;
    }
    if !llvm_output_has_function(out, "__nepl_fallback_alloc") {
        emit_fallback_allocator(out);
    }
    out.push_str("define i32 @alloc(i32 %size) {\nentry:\n");
    out.push_str("  %0 = call i32 @__nepl_fallback_alloc(i32 %size)\n");
    out.push_str("  ret i32 %0\n}\n\n");
}

/// unit は式の型として保持し、LLVM の関数型からは除く。
fn llvm_parameter_types(types: &TypeCtx, params: impl Iterator<Item = TypeId>) -> Vec<LlTy> {
    params
        .map(|ty| llty_for_type(types, ty))
        .filter(|&ty| ty != LlTy::Void)
        .collect()
}

fn collect_hir_signatures(types: &TypeCtx, module: &HirModule) -> BTreeMap<String, FnSig> {
    let mut out = BTreeMap::new();
    for f in &module.functions {
        if crate::wasm_shared::should_skip_wasm_codegen_for_generic(types, f) {
            continue;
        }
        let sig = FnSig::new(types, f.params.iter().map(|p| p.ty), f.result);
        out.insert(f.name.clone(), sig);
    }
    for ex in &module.externs {
        let sig = FnSig::new(types, ex.params.iter().copied(), ex.result);
        out.insert(ex.local_name.clone(), sig);
    }
    out
}

fn lower_hir_function(
    types: &TypeCtx,
    module: &HirModule,
    sigs: &BTreeMap<String, FnSig>,
    reachable: &BTreeSet<String>,
    lowering: &mut ModuleLowering,
    func: &HirFunction,
    block: &HirBlock,
) -> Result<String, LlvmCodegenError> {
    let mut exported_name = func.name.clone();
    let mut ret_ty = llty_for_type(types, func.result);
    if func.name == "main" && matches!(ret_ty, LlTy::Void) {
        exported_name = String::from("__nepl_entry_main");
        ret_ty = LlTy::Void;
    }

    let mut ctx = LowerCtx::new(
        func.name.as_str(),
        sigs,
        reachable,
        &module.string_literals,
        lowering,
    );
    let mut params = Vec::new();
    for (idx, p) in func.params.iter().enumerate() {
        let pty = llty_for_type(types, p.ty);
        if pty != LlTy::Void {
            params.push(format!("{} %p{}", pty.ir(), idx));
        }
    }
    if ctx.module.frames.output(&func.name).is_some() {
        params.push(String::from("i32 %nepl.result"));
    }
    ctx.push_line(&format!(
        "define {} {}({}) {{",
        ret_ty.ir(),
        ll_symbol(exported_name.as_str()),
        params.join(", ")
    ));
    ctx.push_line("entry:");
    let entry_end = ctx.out.len();

    ctx.begin_scope();
    for (idx, p) in func.params.iter().enumerate() {
        let pty = llty_for_type(types, p.ty);
        if pty == LlTy::Void {
            ctx.bind_zero_sized_local(p.name.as_str());
            continue;
        }
        let binding = ctx.declare_value(types, &p.name, p.ty, pty, p.mutable);
        ctx.initialize_value(&binding, &format!("%p{idx}"));
    }

    let output = ctx.module.frames.output(&func.name).map(|bytes| AggregateOutput {
        address: "%nepl.result",
        bytes,
    });
    let ret_val = lower_hir_block(types, &mut ctx, block, output)?;
    match ret_val {
        Lowered::Diverged => {}
        Lowered::Unit if ret_ty == LlTy::Void => {
            ctx.release_frame();
            ctx.push_line("  ret void");
        }
        Lowered::Value(v) if v.ty == ret_ty => {
            let value = ctx.return_value(v.repr);
            ctx.release_frame();
            ctx.push_line(&format!("  ret {} {}", ret_ty.ir(), value));
        }
        Lowered::Value(v) => {
            llvm_codegen_bail!(
                "internal compiler error: return type mismatch in '{}' ({:?} -> {:?})",
                func.name,
                v.ty,
                ret_ty
            );
        }
        Lowered::Unit => {
            llvm_codegen_bail!(
                "internal compiler error: missing return value in '{}'",
                func.name
            );
        }
    }
    ctx.end_scope();
    ctx.push_line("}");
    ctx.finish_entry(entry_end);
    Ok(ctx.out)
}

fn lower_hir_block(
    types: &TypeCtx,
    ctx: &mut LowerCtx<'_>,
    block: &HirBlock,
    output: Option<AggregateOutput<'_>>,
) -> Result<Lowered, LlvmCodegenError> {
    ctx.begin_scope();
    predeclare_block_locals(types, ctx, block);
    let mut last = Lowered::Unit;
    for (index, line) in block.lines.iter().enumerate() {
        let target = output.filter(|_| !line.drop_result && index + 1 == block.lines.len());
        let v = lower_hir_expr_into(types, ctx, &line.expr, target)?;
        if matches!(v, Lowered::Diverged) {
            last = v;
            break;
        }
        if !line.drop_result {
            last = v;
        }
    }
    ctx.end_scope();
    Ok(last)
}

fn predeclare_block_locals(types: &TypeCtx, ctx: &mut LowerCtx<'_>, block: &HirBlock) {
    for line in &block.lines {
        if let HirExprKind::Let { name, value, mutable } = &line.expr.kind {
            if ctx.lookup_local_current(name.as_str()).is_some() {
                continue;
            }
            let llty = llty_for_type(types, value.ty);
            if llty == LlTy::Void {
                ctx.bind_zero_sized_local(name.as_str());
                continue;
            }
            ctx.declare_value(types, name, value.ty, llty, *mutable);
        }
    }
}

fn lower_i32_arithmetic_intrinsic(
    types: &TypeCtx,
    ctx: &mut LowerCtx<'_>,
    kind: I32ArithmeticPrimitive,
    args: &[HirExpr],
) -> Result<Lowered, LlvmCodegenError> {
    let Some(expected) = kind.codegen_argument_count() else {
        llvm_codegen_bail!(
            "internal compiler error: unsupported i32 arithmetic intrinsic in '{}'",
            ctx.function_name
        );
    };
    if args.len() != expected {
        llvm_codegen_bail!(
            "internal compiler error: i32 arithmetic intrinsic expects {} arguments in '{}'",
            expected,
            ctx.function_name
        );
    }
    let Some(a) = continuing_value!(lower_hir_expr(types, ctx, &args[0])) else {
        llvm_codegen_bail!(
            "internal compiler error: i32 arithmetic intrinsic lhs must produce a value in '{}'",
            ctx.function_name
        );
    };
    let Some(b) = continuing_value!(lower_hir_expr(types, ctx, &args[1])) else {
        llvm_codegen_bail!(
            "internal compiler error: i32 arithmetic intrinsic rhs must produce a value in '{}'",
            ctx.function_name
        );
    };
    if a.ty != LlTy::I32 || b.ty != LlTy::I32 {
        llvm_codegen_bail!(
            "internal compiler error: i32 arithmetic intrinsic supports i32 only in '{}' ({:?}, {:?})",
            ctx.function_name,
            a.ty,
            b.ty
        );
    }
    let op = match kind {
        I32ArithmeticPrimitive::Add => "add",
        I32ArithmeticPrimitive::Sub | I32ArithmeticPrimitive::Mul => {
            llvm_codegen_bail!(
                "internal compiler error: unsupported i32 arithmetic intrinsic in '{}'",
                ctx.function_name
            );
        }
    };
    let out = ctx.next_tmp();
    ctx.push_line(&format!("  {} = {} i32 {}, {}", out, op, a.repr, b.repr));
    Ok(Lowered::Value(LlValue {
        ty: LlTy::I32,
        repr: out,
    }))
}

/// 構築が完了するまで他の式から参照されない格納先を表す。
/// 対象は呼び出し側が予約した返値と、新しい構造体や列挙子の各フィールドである。
#[derive(Clone, Copy)]
struct AggregateOutput<'a> {
    address: &'a str,
    bytes: i64,
}

fn construction_slot(
    ctx: &mut LowerCtx<'_>,
    output: Option<AggregateOutput<'_>>,
    bytes: i64,
) -> String {
    match output {
        Some(target) if target.bytes == bytes => String::from(target.address),
        _ => ctx.aggregate_slot(bytes),
    }
}

fn lower_field_store(
    types: &TypeCtx,
    ctx: &mut LowerCtx<'_>,
    fresh_address: Option<&str>,
    base: &str,
    offset: i64,
    field: &HirExpr,
) -> Result<Lowered, LlvmCodegenError> {
    let ty = types.resolve_id(field.ty);
    let field_address;
    let output = if let Some(address) = fresh_address.filter(|_| ctx.frame_size.is_some()
        && is_aggregate_storage_type(types, ty)
        && matches!(field.kind, HirExprKind::StructConstruct { .. }
            | HirExprKind::TupleConstruct { .. } | HirExprKind::EnumConstruct { .. }))
    {
        let address = if offset == 0 {
            address
        } else {
            field_address = ctx.next_tmp();
            ctx.push_line(&format!("  {field_address} = add i32 {address}, {offset}"));
            field_address.as_str()
        };
        Some(AggregateOutput { address, bytes: storage_size_bytes(types, ty) as i64 })
    } else {
        None
    };
    let value = continuing_value!(lower_hir_expr_into(types, ctx, field, output));
    let expected = llty_for_type(types, ty);
    if expected == LlTy::Void {
        return Ok(Lowered::Unit);
    }
    let Some(v) = value else {
        llvm_codegen_bail!(
            "internal compiler error: missing field value in '{}'",
            ctx.function_name
        );
    };
    if v.ty != expected {
        llvm_codegen_bail!(
            "internal compiler error: field type mismatch in '{}' (expected {:?}, got {:?})",
            ctx.function_name, expected, v.ty
        );
    }
    if is_aggregate_storage_type(types, ty) {
        if output.is_some_and(|target| target.address == v.repr) {
            return Ok(Lowered::Unit);
        }
        let src = ctx.linear_i8_ptr_from_i32(v.repr.as_str());
        emit_copy_linear_bytes_llvm(ctx, base, offset, &src, 0, storage_size_bytes(types, ty) as i64);
    } else {
        let ptr = llvm_i8_ptr_at(ctx, base, offset);
        if matches!(types.get_ref(ty), TypeKind::U8) {
            let byte = ctx.next_tmp();
            ctx.push_line(&format!("  {} = trunc i32 {} to i8", byte, v.repr));
            ctx.push_line(&format!("  store i8 {}, i8* {}, align 1", byte, ptr));
        } else {
            let typed = ctx.next_tmp();
            let ir = expected.ir();
            ctx.push_line(&format!("  {} = bitcast i8* {} to {}*", typed, ptr, ir));
            ctx.push_line(&format!("  store {} {}, {}* {}, align 1", ir, v.repr, ir, typed));
        }
    }
    Ok(Lowered::Unit)
}

/// unit を返す式にも副作用があり得るため、各実引数をソース順に一度だけ評価する。
fn lower_call_arguments(
    types: &TypeCtx,
    ctx: &mut LowerCtx<'_>,
    args: &[HirExpr],
) -> Result<Option<Vec<LlValue>>, LlvmCodegenError> {
    let mut values = Vec::new();
    for arg in args {
        match lower_hir_expr(types, ctx, arg)? {
            Lowered::Value(value) => values.push(value),
            Lowered::Unit => {}
            Lowered::Diverged => return Ok(None),
        }
    }
    Ok(Some(values))
}

/// 合流点に到達する経路だけが結果を書き込み、分岐を生成する。
fn lower_join_arm(
    types: &TypeCtx,
    ctx: &mut LowerCtx<'_>,
    expr: &HirExpr,
    ty: LlTy,
    slot: Option<&str>,
    end_label: &str,
    output: Option<AggregateOutput<'_>>,
) -> Result<bool, LlvmCodegenError> {
    match (lower_hir_expr_into(types, ctx, expr, output)?, slot) {
        (Lowered::Diverged, _) => return Ok(false),
        (Lowered::Unit, None) => {}
        (Lowered::Value(value), Some(slot)) if value.ty == ty => {
            ctx.push_line(&format!(
                "  store {} {}, {}* {}, align 1",
                ty.ir(),
                value.repr,
                ty.ir(),
                slot
            ));
        }
        _ => {
            llvm_codegen_bail!(
                "internal compiler error: branch result type mismatch in '{}'",
                ctx.function_name
            );
        }
    }
    ctx.push_line(&format!("  br label %{}", end_label));
    Ok(true)
}

fn lower_place_operand(
    types: &TypeCtx,
    ctx: &mut LowerCtx<'_>,
    expr: &HirExpr,
) -> Result<Lowered, LlvmCodegenError> {
    if let Some(value) = ctx.stable_address(expr) {
        return Ok(Lowered::Value(value));
    }
    lower_hir_expr(types, ctx, expr)
}

fn lower_hir_expr(
    types: &TypeCtx,
    ctx: &mut LowerCtx<'_>,
    expr: &HirExpr,
) -> Result<Lowered, LlvmCodegenError> {
    lower_hir_expr_into(types, ctx, expr, None)
}

fn lower_hir_expr_into(
    types: &TypeCtx,
    ctx: &mut LowerCtx<'_>,
    expr: &HirExpr,
    output: Option<AggregateOutput<'_>>,
) -> Result<Lowered, LlvmCodegenError> {
    match &expr.kind {
        HirExprKind::LiteralI32(v) => Ok(Lowered::Value(LlValue {
            ty: LlTy::I32,
            repr: format!("{}", v),
        })),
        HirExprKind::LiteralI64(v) => Ok(Lowered::Value(LlValue {
            ty: LlTy::I64,
            repr: format!("{}", v),
        })),
        HirExprKind::LiteralF32(v) => Ok(Lowered::Value(LlValue {
            ty: LlTy::F32,
            repr: llvm_f32_literal(*v),
        })),
        HirExprKind::LiteralBool(v) => Ok(Lowered::Value(LlValue {
            ty: LlTy::I32,
            repr: if *v {
                String::from("1")
            } else {
                String::from("0")
            },
        })),
        HirExprKind::LiteralStr(id) => lower_hir_string_literal(types, ctx, *id as usize),
        HirExprKind::Unit => Ok(Lowered::Unit),
        HirExprKind::Var(name) => {
            let Some(binding) = ctx.lookup_local_fuzzy(name.as_str()) else {
                if let Some(fid) = ctx.function_id_of(name.as_str()) {
                    return Ok(Lowered::Value(LlValue {
                        ty: LlTy::I32,
                        repr: format!("{}", fid),
                    }));
                }
                return Err(llvm_codegen_error(
                    format!("unknown variable '{}' reached llvm codegen", name),
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                        crate::diagnostic_codes::LlvmDiagnosticCode::VariableUnknown,
                    )),
                ));
            };
            let bty = binding.ty;
            if bty == LlTy::Void {
                return Ok(Lowered::Unit);
            }
            let binding = binding.clone();
            let tmp = ctx.read_value(&binding);
            Ok(Lowered::Value(LlValue { ty: bty, repr: tmp }))
        }
        HirExprKind::Let { name, value, mutable } => {
            let Some(v) = continuing_value!(lower_hir_expr(types, ctx, value)) else {
                if llty_for_type(types, value.ty) == LlTy::Void
                    && ctx.lookup_local_fuzzy(name.as_str()).is_none()
                {
                    ctx.bind_zero_sized_local(name.as_str());
                }
                return Ok(Lowered::Unit);
            };
            let binding = ctx.lookup_local_fuzzy(name).cloned().unwrap_or_else(|| {
                ctx.declare_value(types, name, value.ty, v.ty, *mutable)
            });
            if v.ty != binding.ty {
                llvm_codegen_bail!(
                    "internal compiler error: let type mismatch in llvm codegen ({:?} -> {:?})",
                    v.ty,
                    binding.ty
                );
            }
            ctx.initialize_value(&binding, &v.repr);
            Ok(Lowered::Unit)
        }
        HirExprKind::Set { name, value } => {
            let Some(binding) = ctx.lookup_local_fuzzy(name.as_str()).cloned() else {
                return Err(llvm_codegen_error(
                    format!("set on unknown variable '{}' reached llvm codegen", name),
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                        crate::diagnostic_codes::LlvmDiagnosticCode::VariableUnknown,
                    )),
                ));
            };
            let Some(v) = continuing_value!(lower_hir_expr(types, ctx, value)) else {
                if binding.ty != LlTy::Void {
                    llvm_codegen_bail!(
                        "internal compiler error: set value did not produce a value in llvm codegen for '{}'",
                        name
                    );
                }
                return Ok(Lowered::Unit);
            };
            if v.ty != binding.ty {
                llvm_codegen_bail!(
                    "internal compiler error: set type mismatch in llvm codegen ({:?} -> {:?})",
                    v.ty,
                    binding.ty
                );
            }
            ctx.assign_value(&binding, &v.repr);
            Ok(Lowered::Unit)
        }
        HirExprKind::FnValue(name) | HirExprKind::MemoizedFunctionValue(name) => {
            if let Some(fid) = ctx.function_id_of(name.as_str()) {
                Ok(Lowered::Value(LlValue {
                    ty: LlTy::I32,
                    repr: format!("{}", fid),
                }))
            } else {
                Err(llvm_codegen_error(
                    format!("unknown function value '{}' reached llvm codegen", name),
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                        crate::diagnostic_codes::LlvmDiagnosticCode::FunctionValueUnknown,
                    )),
                ))
            }
        }
        HirExprKind::Call { callee, args } => {
            let callee_name = match callee {
                FuncRef::Builtin(name) | FuncRef::User(name, _, _) => name.as_str(),
                FuncRef::Trait {
                    application,
                    method,
                    ..
                } => {
                    return Err(llvm_codegen_error(
                        format!(
                            "unresolved trait call {}::{} reached llvm codegen",
                            application.display_name(types),
                            method.as_str()
                        ),
                        expr.span,
                        DiagnosticCode::Backend(
                            crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                                crate::diagnostic_codes::LlvmDiagnosticCode::FunctionUnknown,
                            ),
                        ),
                    ));
                }
            };
            let Some(lowered_args) = lower_call_arguments(types, ctx, args)? else {
                return Ok(Lowered::Diverged);
            };
            let Some(sig) = ctx.sigs.get(callee_name) else {
                return Err(llvm_codegen_error(
                    format!(
                        "missing function signature for '{}' in llvm codegen",
                        callee_name
                    ),
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                        crate::diagnostic_codes::LlvmDiagnosticCode::FunctionUnknown,
                    )),
                ));
            };
            if sig.params.len() != lowered_args.len() {
                llvm_codegen_bail!(
                    "internal compiler error: expected {} LLVM arguments for '{}', found {}",
                    sig.params.len(), callee_name, lowered_args.len()
                );
            }
            let mut args_ir = Vec::new();
            for (&ty, v) in sig.params.iter().zip(&lowered_args) {
                if ty != v.ty {
                    llvm_codegen_bail!(
                        "internal compiler error: call argument type mismatch in llvm codegen for '{}' ({:?} vs {:?})",
                        callee_name, ty, v.ty
                    );
                }
                args_ir.push(format!("{} {}", ty.ir(), v.repr));
            }
            if let Some(destination) = ctx.result_argument(callee_name) {
                args_ir.push(destination);
            }
            match sig.ret {
                LlTy::Void => {
                    ctx.push_line(&format!(
                        "  call {} {}({})",
                        sig.ret.ir(),
                        ll_symbol(callee_name),
                        args_ir.join(", ")
                    ));
                    if sig.diverges {
                        // 外部関数が宣言と異なり復帰した場合も後続の式を評価しない。
                        ctx.emit_trap();
                        return Ok(Lowered::Diverged);
                    }
                    Ok(Lowered::Unit)
                }
                ret => {
                    let tmp = ctx.next_tmp();
                    ctx.push_line(&format!(
                        "  {} = call {} {}({})",
                        tmp,
                        ret.ir(),
                        ll_symbol(callee_name),
                        args_ir.join(", ")
                    ));
                    Ok(Lowered::Value(LlValue { ty: ret, repr: tmp }))
                }
            }
        }
        HirExprKind::CallIndirect {
            callee,
            params,
            result,
            args,
            ..
        } => {
            let Some(callee_v) = continuing_value!(lower_hir_expr(types, ctx, callee)) else {
                llvm_codegen_bail!(
                    "internal compiler error: call_indirect callee must produce a value in '{}'",
                    ctx.function_name
                );
            };
            if callee_v.ty != LlTy::I32 {
                llvm_codegen_bail!(
                    "internal compiler error: call_indirect callee must be i32 function id in '{}'",
                    ctx.function_name
                );
            }

            let Some(lowered_args) = lower_call_arguments(types, ctx, args)? else {
                return Ok(Lowered::Diverged);
            };
            let param_ll = llvm_parameter_types(types, params.iter().copied());
            let ret_ll = llty_for_type(types, *result);
            let diverges = matches!(types.get(types.resolve_id(*result)), TypeKind::Never);
            if lowered_args.len() != param_ll.len() {
                llvm_codegen_bail!(
                    "internal compiler error: call_indirect argument length mismatch in '{}'",
                    ctx.function_name
                );
            }
            for (idx, v) in lowered_args.iter().enumerate() {
                if v.ty != param_ll[idx] {
                    llvm_codegen_bail!(
                        "internal compiler error: call_indirect argument type mismatch at {} in '{}' ({:?} vs {:?})",
                        idx, ctx.function_name, param_ll[idx], v.ty
                    );
                }
            }

            let mut candidates = Vec::new();
            for (name, sig) in ctx.sigs.iter() {
                if !ctx.reachable.contains(name) {
                    continue;
                }
                if sig.params == param_ll && sig.ret == ret_ll && sig.diverges == diverges {
                    if let Some(fid) = ctx.function_id_of(name.as_str()) {
                        candidates.push((name.clone(), fid));
                    }
                }
            }
            if candidates.is_empty() {
                llvm_codegen_bail!(
                    "internal compiler error: call_indirect has no matching candidate in '{}'",
                    ctx.function_name
                );
            }

            let end_label = ctx.next_label("calli_end");
            let default_label = ctx.next_label("calli_default");
            let mut case_labels = Vec::new();
            for _ in &candidates {
                case_labels.push(ctx.next_label("calli_case"));
            }
            let result_slot = ctx.result_slot(ret_ll);
            ctx.push_line(&format!(
                "  switch i32 {}, label %{} [",
                callee_v.repr, default_label
            ));
            for (idx, (_, fid)) in candidates.iter().enumerate() {
                ctx.push_line(&format!("    i32 {}, label %{}", fid, case_labels[idx]));
            }
            ctx.push_line("  ]");

            let args_ir = lowered_args
                .iter()
                .map(|v| format!("{} {}", v.ty.ir(), v.repr))
                .collect::<Vec<_>>()
                .join(", ");

            for (idx, (name, _)) in candidates.iter().enumerate() {
                ctx.push_line(&format!("{}:", case_labels[idx]));
                if ret_ll == LlTy::Void {
                    ctx.push_line(&format!(
                        "  call void {}({})",
                        ll_symbol(name.as_str()),
                        args_ir
                    ));
                } else {
                    let with_destination;
                    let args = if let Some(destination) = ctx.result_argument(name) {
                        with_destination = if args_ir.is_empty() {
                            destination
                        } else {
                            format!("{args_ir}, {destination}")
                        };
                        with_destination.as_str()
                    } else {
                        args_ir.as_str()
                    };
                    let r = ctx.next_tmp();
                    ctx.push_line(&format!(
                        "  {} = call {} {}({})",
                        r,
                        ret_ll.ir(),
                        ll_symbol(name.as_str()),
                        args
                    ));
                    if let Some(slot) = result_slot.as_ref() {
                        ctx.push_line(&format!(
                            "  store {} {}, {}* {}, align 1",
                            ret_ll.ir(),
                            r,
                            ret_ll.ir(),
                            slot
                        ));
                    }
                }
                if diverges {
                    ctx.emit_trap();
                } else {
                    ctx.push_line(&format!("  br label %{}", end_label));
                }
            }
            ctx.push_line(&format!("{}:", default_label));
            ctx.emit_trap();
            if diverges {
                return Ok(Lowered::Diverged);
            }
            ctx.push_line(&format!("{}:", end_label));
            if let Some(slot) = result_slot {
                let out = ctx.next_tmp();
                ctx.push_line(&format!(
                    "  {} = load {}, {}* {}, align 1",
                    out,
                    ret_ll.ir(),
                    ret_ll.ir(),
                    slot
                ));
                Ok(Lowered::Value(LlValue {
                    ty: ret_ll,
                    repr: out,
                }))
            } else {
                Ok(Lowered::Unit)
            }
        }
        HirExprKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            let Some(cond_v) = continuing_value!(lower_hir_expr(types, ctx, cond)) else {
                llvm_codegen_bail!(
                    "internal compiler error: if condition must produce a value in '{}'",
                    ctx.function_name
                );
            };
            if cond_v.ty != LlTy::I32 {
                llvm_codegen_bail!(
                    "internal compiler error: if condition must be i32/bool-compatible in '{}' (got {:?})",
                    ctx.function_name, cond_v.ty
                );
            }
            let cond_i1 = ctx.next_tmp();
            ctx.push_line(&format!("  {} = icmp ne i32 {}, 0", cond_i1, cond_v.repr));
            let result_ty = llty_for_type(types, expr.ty);
            let result_slot = ctx.result_slot(result_ty);
            let then_label = ctx.next_label("if_then");
            let else_label = ctx.next_label("if_else");
            let end_label = ctx.next_label("if_end");
            ctx.push_line(&format!(
                "  br i1 {}, label %{}, label %{}",
                cond_i1, then_label, else_label
            ));

            ctx.push_line(&format!("{}:", then_label));
            let then_joins = lower_join_arm(
                types, ctx, then_branch, result_ty, result_slot.as_deref(), &end_label, output,
            )?;
            ctx.push_line(&format!("{}:", else_label));
            let else_joins = lower_join_arm(
                types, ctx, else_branch, result_ty, result_slot.as_deref(), &end_label, output,
            )?;
            if !then_joins && !else_joins {
                return Ok(Lowered::Diverged);
            }
            ctx.push_line(&format!("{}:", end_label));
            if let Some(slot) = result_slot {
                let tmp = ctx.next_tmp();
                ctx.push_line(&format!(
                    "  {} = load {}, {}* {}",
                    tmp,
                    result_ty.ir(),
                    result_ty.ir(),
                    slot
                ));
                Ok(Lowered::Value(LlValue {
                    ty: result_ty,
                    repr: tmp,
                }))
            } else {
                Ok(Lowered::Unit)
            }
        }
        HirExprKind::While { cond, body } => {
            let cond_label = ctx.next_label("while_cond");
            let body_label = ctx.next_label("while_body");
            let end_label = ctx.next_label("while_end");
            ctx.push_line(&format!("  br label %{}", cond_label));
            ctx.push_line(&format!("{}:", cond_label));
            let Some(cond_v) = continuing_value!(lower_hir_expr(types, ctx, cond)) else {
                llvm_codegen_bail!(
                    "internal compiler error: while condition must produce a value in '{}'",
                    ctx.function_name
                );
            };
            if cond_v.ty != LlTy::I32 {
                llvm_codegen_bail!(
                    "internal compiler error: while condition must be i32/bool-compatible in '{}' (got {:?})",
                    ctx.function_name, cond_v.ty
                );
            }
            let cmp = ctx.next_tmp();
            ctx.push_line(&format!("  {} = icmp ne i32 {}, 0", cmp, cond_v.repr));
            ctx.push_line(&format!(
                "  br i1 {}, label %{}, label %{}",
                cmp, body_label, end_label
            ));
            ctx.push_line(&format!("{}:", body_label));
            if !matches!(lower_hir_expr(types, ctx, body)?, Lowered::Diverged) {
                ctx.push_line(&format!("  br label %{}", cond_label));
            }
            ctx.push_line(&format!("{}:", end_label));
            Ok(Lowered::Unit)
        }
        HirExprKind::EnumConstruct {
            name: _,
            variant,
            payload,
            type_args: _,
        } => {
            let payload_offset = enum_payload_offset_bytes() as i64;
            let payload_storage_size = payload
                .as_ref()
                .map(|p| payload_offset + storage_size_bytes(types, p.ty) as i64)
                .unwrap_or(payload_offset);
            let total_size =
                ((storage_size_bytes(types, expr.ty) as i64).max(payload_storage_size)) as i32;

            let ptr = construction_slot(ctx, output, i64::from(total_size));

            let base_ptr8 = ctx.linear_i8_ptr_from_i32(ptr.as_str());
            emit_zero_linear_bytes_llvm(ctx, base_ptr8.as_str(), total_size);

            let tag = enum_variant_tag(types, expr.ty, variant.as_str());
            let tag_ptr = ctx.next_tmp();
            ctx.push_line(&format!(
                "  {} = bitcast i8* {} to i32*",
                tag_ptr, base_ptr8
            ));
            ctx.push_line(&format!("  store i32 {}, i32* {}, align 1", tag, tag_ptr));

            if let Some(p) = payload {
                let _ = continuing_value!(lower_field_store(
                    types, ctx, Some(&ptr), &base_ptr8, payload_offset, p
                ));
            }

            Ok(Lowered::Value(LlValue {
                ty: LlTy::I32,
                repr: ptr,
            }))
        }
        HirExprKind::StructConstruct { fields, .. }
        | HirExprKind::TupleConstruct { items: fields } => {
            let mut offsets = Vec::with_capacity(fields.len());
            let mut total_size: i32 = 0;
            for f in fields.iter() {
                offsets.push(total_size as i64);
                total_size += storage_size_bytes(types, f.ty) as i32;
            }
            let ptr = construction_slot(ctx, output, i64::from(total_size));
            let base_ptr8 = ctx.linear_i8_ptr_from_i32(ptr.as_str());
            for (field, offset) in fields.iter().zip(offsets) {
                let _ = continuing_value!(lower_field_store(
                    types, ctx, Some(&ptr), &base_ptr8, offset, field
                ));
            }
            Ok(Lowered::Value(LlValue {
                ty: LlTy::I32,
                repr: ptr,
            }))
        }
        HirExprKind::Match { scrutinee, arms } => {
            let Some(scr_v) = continuing_value!(lower_hir_expr(types, ctx, scrutinee)) else {
                llvm_codegen_bail!(
                    "internal compiler error: match scrutinee must produce a value in '{}'",
                    ctx.function_name
                );
            };
            if scr_v.ty != LlTy::I32 {
                llvm_codegen_bail!(
                    "internal compiler error: match scrutinee must be enum pointer (i32) in '{}' (got {:?})",
                    ctx.function_name, scr_v.ty
                );
            }
            if arms.is_empty() {
                llvm_codegen_bail!(
                    "internal compiler error: match must have at least one arm in '{}'",
                    ctx.function_name
                );
            }

            let enum_match_ty = enum_match_type(types, scrutinee.ty);
            let is_enum_match = enum_match_ty.is_some()
                && arms.iter().all(|arm| {
                    matches!(
                        arm.pattern,
                        HirMatchPattern::Variant(_) | HirMatchPattern::Wildcard
                    )
                });
            let selector = if is_enum_match {
                let scr_ptr = ctx.linear_typed_ptr_from_i32(scr_v.repr.as_str(), LlTy::I32);
                let tag = ctx.next_tmp();
                ctx.push_line(&format!("  {} = load i32, i32* {}, align 1", tag, scr_ptr));
                tag
            } else {
                scr_v.repr.clone()
            };

            let result_ty = llty_for_type(types, expr.ty);
            let result_slot = ctx.result_slot(result_ty);
            let end_label = ctx.next_label("match_end");
            let default_label = ctx.next_label("match_default");
            let mut arm_labels = Vec::with_capacity(arms.len());
            for _ in arms {
                arm_labels.push(ctx.next_label("match_arm"));
            }

            let wildcard_idx = arms
                .iter()
                .position(|arm| matches!(arm.pattern, HirMatchPattern::Wildcard));
            let switch_default = wildcard_idx
                .map(|idx| arm_labels[idx].clone())
                .unwrap_or_else(|| default_label.clone());

            ctx.push_line(&format!(
                "  switch i32 {}, label %{} [",
                selector, switch_default
            ));
            for (idx, arm) in arms.iter().enumerate() {
                match &arm.pattern {
                    HirMatchPattern::Variant(variant) if is_enum_match => {
                        let arm_tag =
                            enum_variant_tag(types, enum_match_ty.unwrap(), variant.as_str());
                        ctx.push_line(&format!("    i32 {}, label %{}", arm_tag, arm_labels[idx]));
                    }
                    HirMatchPattern::IntLiteral(value) => {
                        ctx.push_line(&format!("    i32 {}, label %{}", value, arm_labels[idx]));
                    }
                    HirMatchPattern::BoolLiteral(value) => {
                        let raw = if *value { 1 } else { 0 };
                        ctx.push_line(&format!("    i32 {}, label %{}", raw, arm_labels[idx]));
                    }
                    HirMatchPattern::Wildcard => {}
                    HirMatchPattern::Variant(_) => {}
                }
            }
            ctx.push_line("  ]");

            let mut joins = false;
            for (idx, arm) in arms.iter().enumerate() {
                ctx.push_line(&format!("{}:", arm_labels[idx]));
                ctx.begin_scope();
                if is_enum_match {
                    if matches!(&arm.pattern, HirMatchPattern::Variant(_)) {
                        if let (Some(bind), Some(payload_ty)) = (&arm.bind_local, arm.bind_ty) {
                            let payload_ll = llty_for_type(types, payload_ty);
                            if matches!(arm.bind_mode, Some(HirMatchBindMode::Borrowed { .. })) {
                                let payload_offset = enum_payload_offset_bytes() as i64;
                                let payload_addr = if payload_offset == 0 {
                                    scr_v.repr.clone()
                                } else {
                                    let out = ctx.next_tmp();
                                    ctx.push_line(&format!(
                                        "  {} = add i32 {}, {}",
                                        out, scr_v.repr, payload_offset
                                    ));
                                    out
                                };
                                let local_ptr = ctx.stack_slot(LlTy::I32);
                                ctx.push_line(&format!(
                                    "  store i32 {}, i32* {}, align 1",
                                    payload_addr, local_ptr
                                ));
                                ctx.bind_local(bind.as_str(), local_ptr, LlTy::I32);
                            } else if payload_ll == LlTy::Void {
                                ctx.bind_zero_sized_local(bind.as_str());
                            } else {
                                let payload_offset = enum_payload_offset_bytes() as i64;
                                let base_ptr8 = ctx.linear_i8_ptr_from_i32(scr_v.repr.as_str());
                                if is_aggregate_storage_type(types, payload_ty) {
                                    let payload_size = storage_size_bytes(types, payload_ty) as i64;
                                    let payload_obj = ctx.aggregate_slot(payload_size);
                                    let dst_ptr8 = ctx.linear_i8_ptr_from_i32(payload_obj.as_str());
                                    emit_copy_linear_bytes_llvm(
                                        ctx,
                                        dst_ptr8.as_str(),
                                        0,
                                        base_ptr8.as_str(),
                                        payload_offset,
                                        payload_size,
                                    );
                                    let local_ptr = ctx.stack_slot(LlTy::I32);
                                    ctx.push_line(&format!(
                                        "  store i32 {}, i32* {}, align 1",
                                        payload_obj, local_ptr
                                    ));
                                    ctx.bind_local(bind.as_str(), local_ptr, LlTy::I32);
                                } else {
                                    let payload_ptr8 = ctx.next_tmp();
                                    ctx.push_line(&format!(
                                        "  {} = getelementptr i8, i8* {}, i64 {}",
                                        payload_ptr8, base_ptr8, payload_offset
                                    ));

                                    let local_ptr = ctx.stack_slot(payload_ll);
                                    let local_val = if matches!(
                                        types.get(types.resolve_id(payload_ty)),
                                        TypeKind::U8
                                    ) {
                                        let p = ctx.next_tmp();
                                        let raw = ctx.next_tmp();
                                        let z = ctx.next_tmp();
                                        ctx.push_line(&format!(
                                            "  {} = bitcast i8* {} to i8*",
                                            p, payload_ptr8
                                        ));
                                        ctx.push_line(&format!(
                                            "  {} = load i8, i8* {}, align 1",
                                            raw, p
                                        ));
                                        ctx.push_line(&format!("  {} = zext i8 {} to i32", z, raw));
                                        z
                                    } else {
                                        let typed_ptr = ctx.next_tmp();
                                        let loaded = ctx.next_tmp();
                                        ctx.push_line(&format!(
                                            "  {} = bitcast i8* {} to {}*",
                                            typed_ptr,
                                            payload_ptr8,
                                            payload_ll.ir()
                                        ));
                                        ctx.push_line(&format!(
                                            "  {} = load {}, {}* {}, align 1",
                                            loaded,
                                            payload_ll.ir(),
                                            payload_ll.ir(),
                                            typed_ptr
                                        ));
                                        loaded
                                    };
                                    ctx.push_line(&format!(
                                        "  store {} {}, {}* {}, align 1",
                                        payload_ll.ir(),
                                        local_val,
                                        payload_ll.ir(),
                                        local_ptr
                                    ));
                                    ctx.bind_local(bind.as_str(), local_ptr, payload_ll);
                                }
                            }
                        }
                    }
                }

                joins |= lower_join_arm(
                    types, ctx, &arm.body, result_ty, result_slot.as_deref(), &end_label, output,
                )?;
                ctx.end_scope();
            }

            if wildcard_idx.is_none() {
                ctx.push_line(&format!("{}:", default_label));
                ctx.emit_trap();
            }
            if !joins {
                return Ok(Lowered::Diverged);
            }

            ctx.push_line(&format!("{}:", end_label));
            if let Some(slot) = result_slot {
                let tmp = ctx.next_tmp();
                ctx.push_line(&format!(
                    "  {} = load {}, {}* {}, align 1",
                    tmp,
                    result_ty.ir(),
                    result_ty.ir(),
                    slot
                ));
                Ok(Lowered::Value(LlValue {
                    ty: result_ty,
                    repr: tmp,
                }))
            } else {
                Ok(Lowered::Unit)
            }
        }
        HirExprKind::Block(block) => lower_hir_block(types, ctx, block, output),
        HirExprKind::Intrinsic {
            name,
            type_args,
            args,
        } => {
            if name == "size_of" || name == "align_of" {
                if let Some(ty) = type_args.first() {
                    let size = if name == "size_of" {
                        storage_size_bytes(types, *ty) as i64
                    } else {
                        storage_align_bytes(types, *ty) as i64
                    };
                    return Ok(Lowered::Value(LlValue {
                        ty: LlTy::I32,
                        repr: format!("{}", size),
                    }));
                }
            }
            if name == "load" {
                if type_args.len() != 1 || args.len() != 1 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic load requires one type arg and one value arg in '{}'",
                        ctx.function_name
                    );
                }
                let Some(ptr_v) = continuing_value!(lower_hir_expr(types, ctx, &args[0])) else {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic load pointer must produce a value in '{}'",
                        ctx.function_name
                    );
                };
                if ptr_v.ty != LlTy::I32 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic load pointer must be i32 in '{}' (got {:?})",
                        ctx.function_name, ptr_v.ty
                    );
                }
                let ty_id = intrinsic_storage_type(types, type_args[0], expr.ty);
                let ty_kind = types.get(ty_id);
                if is_aggregate_storage_type(types, ty_id) {
                    let size = storage_size_bytes(types, ty_id) as i64;
                    let dst = ctx.aggregate_slot(size);
                    let dst_ptr = ctx.linear_i8_ptr_from_i32(dst.as_str());
                    let src_ptr = ctx.linear_i8_ptr_from_i32(ptr_v.repr.as_str());
                    for off in 0..size {
                        let src_byte_ptr = ctx.next_tmp();
                        let byte = ctx.next_tmp();
                        let dst_byte_ptr = ctx.next_tmp();
                        ctx.push_line(&format!(
                            "  {} = getelementptr i8, i8* {}, i64 {}",
                            src_byte_ptr, src_ptr, off
                        ));
                        ctx.push_line(&format!(
                            "  {} = load i8, i8* {}, align 1",
                            byte, src_byte_ptr
                        ));
                        ctx.push_line(&format!(
                            "  {} = getelementptr i8, i8* {}, i64 {}",
                            dst_byte_ptr, dst_ptr, off
                        ));
                        ctx.push_line(&format!(
                            "  store i8 {}, i8* {}, align 1",
                            byte, dst_byte_ptr
                        ));
                    }
                    return Ok(Lowered::Value(LlValue {
                        ty: LlTy::I32,
                        repr: dst,
                    }));
                }
                if matches!(ty_kind, TypeKind::U8) {
                    let p_ptr = ctx.linear_i8_ptr_from_i32(ptr_v.repr.as_str());
                    let raw = ctx.next_tmp();
                    let out = ctx.next_tmp();
                    ctx.push_line(&format!("  {} = load i8, i8* {}, align 1", raw, p_ptr));
                    ctx.push_line(&format!("  {} = zext i8 {} to i32", out, raw));
                    return Ok(Lowered::Value(LlValue {
                        ty: LlTy::I32,
                        repr: out,
                    }));
                }
                let out_ty = llty_for_type(types, ty_id);
                let p_ptr = ctx.linear_typed_ptr_from_i32(ptr_v.repr.as_str(), out_ty);
                let out = ctx.next_tmp();
                ctx.push_line(&format!(
                    "  {} = load {}, {}* {}, align 1",
                    out,
                    out_ty.ir(),
                    out_ty.ir(),
                    p_ptr
                ));
                return Ok(Lowered::Value(LlValue {
                    ty: out_ty,
                    repr: out,
                }));
            }
            if name == "store" {
                if type_args.len() != 1 || args.len() != 2 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic store requires one type arg and two value args in '{}'",
                        ctx.function_name
                    );
                }
                let Some(ptr_v) = continuing_value!(lower_hir_expr(types, ctx, &args[0])) else {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic store pointer must produce a value in '{}'",
                        ctx.function_name
                    );
                };
                let Some(val_v) = continuing_value!(lower_hir_expr(types, ctx, &args[1])) else {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic store value must produce a value in '{}'",
                        ctx.function_name
                    );
                };
                if ptr_v.ty != LlTy::I32 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic store pointer must be i32 in '{}' (got {:?})",
                        ctx.function_name, ptr_v.ty
                    );
                }
                let ty_id = intrinsic_storage_type(types, type_args[0], args[1].ty);
                let ty_kind = types.get(ty_id);
                if is_aggregate_storage_type(types, ty_id) {
                    if val_v.ty != LlTy::I32 {
                        llvm_codegen_bail!(
                            "internal compiler error: intrinsic store aggregate expects i32 handle in '{}' (got {:?})",
                            ctx.function_name, val_v.ty
                        );
                    }
                    let dst_ptr = ctx.linear_i8_ptr_from_i32(ptr_v.repr.as_str());
                    let src_ptr = ctx.linear_i8_ptr_from_i32(val_v.repr.as_str());
                    let size = storage_size_bytes(types, ty_id) as i64;
                    for off in 0..size {
                        let src_byte_ptr = ctx.next_tmp();
                        let byte = ctx.next_tmp();
                        let dst_byte_ptr = ctx.next_tmp();
                        ctx.push_line(&format!(
                            "  {} = getelementptr i8, i8* {}, i64 {}",
                            src_byte_ptr, src_ptr, off
                        ));
                        ctx.push_line(&format!(
                            "  {} = load i8, i8* {}, align 1",
                            byte, src_byte_ptr
                        ));
                        ctx.push_line(&format!(
                            "  {} = getelementptr i8, i8* {}, i64 {}",
                            dst_byte_ptr, dst_ptr, off
                        ));
                        ctx.push_line(&format!(
                            "  store i8 {}, i8* {}, align 1",
                            byte, dst_byte_ptr
                        ));
                    }
                    return Ok(Lowered::Unit);
                }
                if matches!(ty_kind, TypeKind::U8) {
                    if val_v.ty != LlTy::I32 {
                        llvm_codegen_bail!(
                            "internal compiler error: intrinsic store<u8> expects i32 value in '{}' (got {:?})",
                            ctx.function_name, val_v.ty
                        );
                    }
                    let p_ptr = ctx.linear_i8_ptr_from_i32(ptr_v.repr.as_str());
                    let b = ctx.next_tmp();
                    ctx.push_line(&format!("  {} = trunc i32 {} to i8", b, val_v.repr));
                    ctx.push_line(&format!("  store i8 {}, i8* {}, align 1", b, p_ptr));
                    return Ok(Lowered::Unit);
                }
                let store_ty = llty_for_type(types, ty_id);
                if val_v.ty != store_ty {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic store type mismatch in '{}' ({:?} vs {:?})",
                        ctx.function_name, store_ty, val_v.ty
                    );
                }
                let p_ptr = ctx.linear_typed_ptr_from_i32(ptr_v.repr.as_str(), store_ty);
                ctx.push_line(&format!(
                    "  store {} {}, {}* {}, align 1",
                    store_ty.ir(),
                    val_v.repr,
                    store_ty.ir(),
                    p_ptr
                ));
                return Ok(Lowered::Unit);
            }
            if name == "unreachable" {
                ctx.emit_trap();
                return Ok(Lowered::Diverged);
            }
            if name == "get_field" {
                if args.len() != 2 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic get_field requires two args in '{}'",
                        ctx.function_name
                    );
                }
                let field_ty = expr.ty;
                let Some(mut base_v) = continuing_value!(lower_hir_expr(types, ctx, &args[0])) else {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic get_field base must produce a value in '{}'",
                        ctx.function_name
                    );
                };
                if base_v.ty != LlTy::I32 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic get_field base must be i32 in '{}' (got {:?})",
                        ctx.function_name, base_v.ty
                    );
                }
                let offset = if let Some((_, offset)) =
                    aggregate_field_layout(types, ctx, args[0].ty, &args[1])
                {
                    offset
                } else if let Some((element, len)) = crate::layout::indexed_scalar_tuple(types, args[0].ty)
                    .filter(|(ty, _)| {
                        types.resolve_id(args[1].ty) == types.i32()
                            && types.resolve_named_type_id(field_ty) == *ty
                    })
                {
                    let Some(index) = continuing_value!(lower_hir_expr(types, ctx, &args[1])) else {
                        llvm_codegen_bail!("missing tuple index in '{}'", ctx.function_name);
                    };
                    let valid = ctx.next_tmp();
                    let ok = ctx.next_label("index_in_bounds");
                    let failed = ctx.next_label("index_out_of_bounds");
                    ctx.push_line(&format!("  {} = icmp ult i32 {}, {}", valid, index.repr, len));
                    ctx.push_line(&format!("  br i1 {}, label %{}, label %{}", valid, ok, failed));
                    ctx.push_line(&format!("{}:", failed));
                    ctx.emit_trap();
                    ctx.push_line(&format!("{}:", ok));
                    let stride = storage_size_bytes(types, element);
                    let offset = ctx.next_tmp();
                    let address = ctx.next_tmp();
                    ctx.push_line(&format!("  {} = mul i32 {}, {}", offset, index.repr, stride));
                    ctx.push_line(&format!("  {} = add i32 {}, {}", address, base_v.repr, offset));
                    base_v.repr = address;
                    0
                } else {
                    llvm_codegen_bail!(
                        "internal compiler error: unsupported get_field selector reached llvm lowering in '{}'",
                        ctx.function_name
                    );
                };
                if is_aggregate_storage_type(types, field_ty) {
                    let size = storage_size_bytes(types, field_ty) as i64;
                    let dst = ctx.aggregate_slot(size);
                    let dst_ptr8 = ctx.linear_i8_ptr_from_i32(dst.as_str());
                    let src_base8 = ctx.linear_i8_ptr_from_i32(base_v.repr.as_str());
                    emit_copy_linear_bytes_llvm(ctx, &dst_ptr8, 0, &src_base8, offset, size);
                    return Ok(Lowered::Value(LlValue {
                        ty: LlTy::I32,
                        repr: dst,
                    }));
                }
                let out_ty = llty_for_type(types, field_ty);
                if out_ty == LlTy::Void {
                    return Ok(Lowered::Unit);
                }
                let base_ptr8 = ctx.linear_i8_ptr_from_i32(base_v.repr.as_str());
                let field_ptr8 = llvm_i8_ptr_at(ctx, &base_ptr8, offset);
                if matches!(types.get_ref(types.resolve_id(field_ty)), TypeKind::U8) {
                    let byte = ctx.next_tmp();
                    let out = ctx.next_tmp();
                    ctx.push_line(&format!("  {} = load i8, i8* {}, align 1", byte, field_ptr8));
                    ctx.push_line(&format!("  {} = zext i8 {} to i32", out, byte));
                    return Ok(Lowered::Value(LlValue {
                        ty: LlTy::I32,
                        repr: out,
                    }));
                }
                let typed_ptr = ctx.next_tmp();
                let out = ctx.next_tmp();
                ctx.push_line(&format!(
                    "  {} = bitcast i8* {} to {}*",
                    typed_ptr,
                    field_ptr8,
                    out_ty.ir()
                ));
                ctx.push_line(&format!(
                    "  {} = load {}, {}* {}, align 1",
                    out,
                    out_ty.ir(),
                    out_ty.ir(),
                    typed_ptr
                ));
                return Ok(Lowered::Value(LlValue {
                    ty: out_ty,
                    repr: out,
                }));
            }
            if name == "get_field_ref" {
                if args.len() != 2 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic get_field_ref requires two args in '{}'",
                        ctx.function_name
                    );
                }
                let base_ty = match types.get(types.resolve_id(args[0].ty)) {
                    TypeKind::Reference(inner, _) => inner,
                    _ => args[0].ty,
                };
                let Some((_field_ty, offset)) =
                    aggregate_field_layout(types, ctx, base_ty, &args[1])
                else {
                    llvm_codegen_bail!(
                        "internal compiler error: unsupported get_field_ref selector reached llvm lowering in '{}'",
                        ctx.function_name
                    );
                };
                let Some(base_v) = continuing_value!(lower_place_operand(types, ctx, &args[0])) else {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic get_field_ref base must produce a value in '{}'",
                        ctx.function_name
                    );
                };
                if base_v.ty != LlTy::I32 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic get_field_ref base must be i32 in '{}' (got {:?})",
                        ctx.function_name, base_v.ty
                    );
                }
                if offset == 0 {
                    return Ok(Lowered::Value(base_v));
                }
                let out = ctx.next_tmp();
                ctx.push_line(&format!("  {} = add i32 {}, {}", out, base_v.repr, offset));
                return Ok(Lowered::Value(LlValue {
                    ty: LlTy::I32,
                    repr: out,
                }));
            }
            if name == "set_field" {
                if args.len() != 3 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic set_field requires three args in '{}'",
                        ctx.function_name
                    );
                }
                let base_ty = match types.get(types.resolve_id(args[0].ty)) {
                    TypeKind::Reference(inner, true) => inner,
                    _ => args[0].ty,
                };
                let Some((_field_ty, offset)) =
                    aggregate_field_layout(types, ctx, base_ty, &args[1])
                else {
                    llvm_codegen_bail!(
                        "internal compiler error: unsupported set_field selector reached llvm lowering in '{}'",
                        ctx.function_name
                    );
                };
                let Some(base_v) = continuing_value!(lower_place_operand(types, ctx, &args[0])) else {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic set_field base must produce a value in '{}'",
                        ctx.function_name
                    );
                };
                if base_v.ty != LlTy::I32 {
                    llvm_codegen_bail!(
                        "internal compiler error: intrinsic set_field base must be i32 in '{}' (got {:?})",
                        ctx.function_name, base_v.ty
                    );
                }
                let base = ctx.linear_i8_ptr_from_i32(base_v.repr.as_str());
                return lower_field_store(types, ctx, None, &base, offset, &args[2]);
            }
            if let Some(kind) = I32ArithmeticPrimitive::from_codegen_intrinsic_name(name) {
                return lower_i32_arithmetic_intrinsic(types, ctx, kind, args);
            }
            if let Some(kind) = ScalarIntrinsicKind::from_intrinsic_name(name) {
                return scalar_intrinsic::lower_scalar_intrinsic(types, ctx, kind, args);
            }
            if CollectionSlotBorrowPrimitive::from_intrinsic_name(name).is_some() {
                if args.len() != 2 {
                    llvm_codegen_bail!(
                        "internal compiler error: collection slot borrow intrinsic '{}' expects two args in '{}'",
                        name,
                        ctx.function_name
                    );
                }
                let Some(token_v) = continuing_value!(lower_hir_expr(types, ctx, &args[0])) else {
                    llvm_codegen_bail!(
                        "internal compiler error: collection slot borrow target must produce an address in '{}'",
                        ctx.function_name
                    );
                };
                if token_v.ty != LlTy::I32 {
                    llvm_codegen_bail!(
                        "internal compiler error: collection slot borrow target must lower to i32 in '{}' (got {:?})",
                        ctx.function_name,
                        token_v.ty
                    );
                }
                let Some(offset_v) = continuing_value!(lower_hir_expr(types, ctx, &args[1])) else {
                    llvm_codegen_bail!(
                        "internal compiler error: collection slot borrow offset must produce i32 in '{}'",
                        ctx.function_name
                    );
                };
                if offset_v.ty != LlTy::I32 {
                    llvm_codegen_bail!(
                        "internal compiler error: collection slot borrow offset must lower to i32 in '{}' (got {:?})",
                        ctx.function_name,
                        offset_v.ty
                    );
                }
                let token_ptr8 = ctx.linear_i8_ptr_from_i32(token_v.repr.as_str());
                let raw_ptr = ctx.next_tmp();
                let raw = ctx.next_tmp();
                let addr = ctx.next_tmp();
                ctx.push_line(&format!(
                    "  {} = bitcast i8* {} to i32*",
                    raw_ptr, token_ptr8
                ));
                ctx.push_line(&format!("  {} = load i32, i32* {}, align 1", raw, raw_ptr));
                ctx.push_line(&format!("  {} = add i32 {}, {}", addr, raw, offset_v.repr));
                return Ok(Lowered::Value(LlValue {
                    ty: LlTy::I32,
                    repr: addr,
                }));
            }
            if CollectionSlotLifecyclePrimitive::from_intrinsic_name(name).is_some() {
                for arg in args {
                    let _ = continuing_value!(lower_hir_expr(types, ctx, arg));
                }
                return Ok(Lowered::Unit);
            }
            Err(llvm_codegen_error(
                format!(
                    "unsupported intrinsic '{}' reached llvm lowering in '{}'",
                    name, ctx.function_name
                ),
                expr.span,
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Llvm(
                    crate::diagnostic_codes::LlvmDiagnosticCode::IntrinsicUnknown,
                )),
            ))
        }
        HirExprKind::AddrOf(inner) => {
            if let HirExprKind::Deref(reference) = &inner.kind {
                return lower_hir_expr(types, ctx, reference);
            }
            let inner_ty = types.resolve_id(inner.ty);
            if is_aggregate_storage_type(types, inner_ty) {
                if let Some(value) = ctx.stable_address(inner) {
                    return Ok(Lowered::Value(value));
                }
                let Some(v) = continuing_value!(lower_hir_expr(types, ctx, inner)) else {
                    llvm_codegen_bail!(
                        "internal compiler error: aggregate address-of must produce a value in '{}'",
                        ctx.function_name
                    );
                };
                if v.ty != LlTy::I32 {
                    llvm_codegen_bail!(
                        "internal compiler error: aggregate address-of must lower to i32 handle in '{}' (got {:?})",
                        ctx.function_name, v.ty
                    );
                }
                if let Some(name) = crate::runtime_helpers::mutable_copy_local(types, expr) {
                    let Some(binding) = ctx.lookup_local_fuzzy(name).cloned() else {
                        llvm_codegen_bail!(
                            "internal compiler error: missing mutable local '{}' in '{}'",
                            name, ctx.function_name
                        );
                    };
                    let size = storage_size_bytes(types, inner_ty) as i64;
                    let ptr = ctx.emit_alloc_call(size);
                    let dst = ctx.linear_i8_ptr_from_i32(&ptr);
                    let src = ctx.linear_i8_ptr_from_i32(&v.repr);
                    emit_copy_linear_bytes_llvm(ctx, &dst, 0, &src, 0, size);
                    ctx.push_line(&format!("  store i32 {}, i32* {}", ptr, binding.ptr));
                    return Ok(Lowered::Value(LlValue {
                        ty: LlTy::I32,
                        repr: ptr,
                    }));
                }
                return Ok(Lowered::Value(v));
            }

            let Some(v) = continuing_value!(lower_hir_expr(types, ctx, inner)) else {
                return Ok(Lowered::Value(LlValue {
                    ty: LlTy::I32,
                    repr: String::from("0"),
                }));
            };
            let size = storage_size_bytes(types, inner_ty) as i64;
            let ptr = ctx.emit_alloc_call(size);
            let ty_kind = types.get(inner_ty);
            if matches!(ty_kind, TypeKind::U8) {
                if v.ty != LlTy::I32 {
                    llvm_codegen_bail!(
                        "internal compiler error: address-of u8 expects i32 value in '{}' (got {:?})",
                        ctx.function_name, v.ty
                    );
                }
                let p_ptr = ctx.linear_i8_ptr_from_i32(ptr.as_str());
                let b = ctx.next_tmp();
                ctx.push_line(&format!("  {} = trunc i32 {} to i8", b, v.repr));
                ctx.push_line(&format!("  store i8 {}, i8* {}, align 1", b, p_ptr));
            } else {
                let store_ty = llty_for_type(types, inner_ty);
                if v.ty != store_ty {
                    llvm_codegen_bail!(
                        "internal compiler error: address-of type mismatch in '{}' ({:?} vs {:?})",
                        ctx.function_name,
                        store_ty,
                        v.ty
                    );
                }
                let p_ptr = ctx.linear_typed_ptr_from_i32(ptr.as_str(), store_ty);
                ctx.push_line(&format!(
                    "  store {} {}, {}* {}, align 1",
                    store_ty.ir(),
                    v.repr,
                    store_ty.ir(),
                    p_ptr
                ));
            }
            Ok(Lowered::Value(LlValue {
                ty: LlTy::I32,
                repr: ptr,
            }))
        }
        HirExprKind::Deref(inner) => {
            let Some(ptr_v) = continuing_value!(lower_hir_expr(types, ctx, inner)) else {
                llvm_codegen_bail!(
                    "internal compiler error: deref pointer must produce a value in '{}'",
                    ctx.function_name
                );
            };
            if ptr_v.ty != LlTy::I32 {
                llvm_codegen_bail!(
                    "internal compiler error: deref pointer must be i32 in '{}' (got {:?})",
                    ctx.function_name,
                    ptr_v.ty
                );
            }
            let ty = types.resolve_id(expr.ty);
            if is_aggregate_storage_type(types, ty) {
                let size = storage_size_bytes(types, ty) as i64;
                let dst = ctx.aggregate_slot(size);
                let dst_ptr = ctx.linear_i8_ptr_from_i32(dst.as_str());
                let src_ptr = ctx.linear_i8_ptr_from_i32(ptr_v.repr.as_str());
                emit_copy_linear_bytes_llvm(ctx, dst_ptr.as_str(), 0, src_ptr.as_str(), 0, size);
                return Ok(Lowered::Value(LlValue {
                    ty: LlTy::I32,
                    repr: dst,
                }));
            }

            let ty_kind = types.get(ty);
            if matches!(ty_kind, TypeKind::U8) {
                let p_ptr = ctx.linear_i8_ptr_from_i32(ptr_v.repr.as_str());
                let raw = ctx.next_tmp();
                let out = ctx.next_tmp();
                ctx.push_line(&format!("  {} = load i8, i8* {}, align 1", raw, p_ptr));
                ctx.push_line(&format!("  {} = zext i8 {} to i32", out, raw));
                return Ok(Lowered::Value(LlValue {
                    ty: LlTy::I32,
                    repr: out,
                }));
            }
            let out_ty = llty_for_type(types, ty);
            if out_ty == LlTy::Void {
                return Ok(Lowered::Unit);
            }
            let p_ptr = ctx.linear_typed_ptr_from_i32(ptr_v.repr.as_str(), out_ty);
            let out = ctx.next_tmp();
            ctx.push_line(&format!(
                "  {} = load {}, {}* {}, align 1",
                out,
                out_ty.ir(),
                out_ty.ir(),
                p_ptr
            ));
            Ok(Lowered::Value(LlValue {
                ty: out_ty,
                repr: out,
            }))
        }
        HirExprKind::Drop { .. } => Ok(Lowered::Unit),
    }
}

fn lower_hir_string_literal(
    _types: &TypeCtx,
    ctx: &mut LowerCtx<'_>,
    id: usize,
) -> Result<Lowered, LlvmCodegenError> {
    let Some(s) = ctx.strings.get(id) else {
        llvm_codegen_bail!(
            "internal compiler error: string literal id {} was out of bounds in '{}'",
            id,
            ctx.function_name
        );
    };
    let bytes = s.as_bytes();
    let total_len = (bytes.len() + 4) as i32;
    let ptr_tmp = ctx.emit_alloc_call(i64::from(total_len));
    let len_ptr = ctx.linear_typed_ptr_from_i32(ptr_tmp.as_str(), LlTy::I32);
    ctx.push_line(&format!(
        "  store i32 {}, i32* {}, align 1",
        bytes.len(),
        len_ptr
    ));
    for (idx, b) in bytes.iter().enumerate() {
        let off = ctx.next_tmp();
        ctx.push_line(&format!("  {} = add i32 {}, {}", off, ptr_tmp, idx + 4));
        let ptr8 = ctx.linear_i8_ptr_from_i32(off.as_str());
        ctx.push_line(&format!("  store i8 {}, i8* {}, align 1", *b as i32, ptr8));
    }
    Ok(Lowered::Value(LlValue {
        ty: LlTy::I32,
        repr: ptr_tmp,
    }))
}

fn ll_symbol(name: &str) -> String {
    let escaped = name.replace('\\', "\\5C").replace('"', "\\22");
    format!("@\"{}\"", escaped)
}

fn llvm_f32_literal(v: f32) -> String {
    // 十進表記への再変換を避け、符号付きゼロと NaN のビット列も保持する。
    format!("bitcast (i32 {} to float)", v.to_bits())
}

fn enum_variant_tag(ctx: &TypeCtx, enum_ty: TypeId, variant: &str) -> i32 {
    let name = crate::qualified_name::member_tail(variant);
    let enum_ty = ctx.resolve_named_type_id(enum_ty);
    match ctx.get(enum_ty) {
        TypeKind::Enum { variants, .. } => {
            variants.iter().position(|v| v.name == name).unwrap_or(0) as i32
        }
        TypeKind::Apply { base, .. } => enum_variant_tag(ctx, base, name),
        _ => 0,
    }
}

fn enum_match_type(ctx: &TypeCtx, ty: TypeId) -> Option<TypeId> {
    let ty = ctx.resolve_named_type_id(ctx.resolve_id(ty));
    match ctx.get(ty) {
        TypeKind::Enum { .. } => Some(ty),
        TypeKind::Apply { base, .. } => {
            if matches!(
                ctx.get(ctx.resolve_named_type_id(base)),
                TypeKind::Enum { .. }
            ) {
                Some(ty)
            } else {
                None
            }
        }
        TypeKind::Reference(target, _) => enum_match_type(ctx, target),
        _ => None,
    }
}

fn summarize_diagnostics_for_message(diags: &[crate::diagnostic::Diagnostic]) -> String {
    let errs = diags
        .iter()
        .filter(|d| matches!(d.severity, crate::diagnostic::Severity::Error))
        .collect::<Vec<_>>();
    if errs.is_empty() {
        return String::from("no diagnostic details");
    }
    let mut uniq = BTreeSet::new();
    for d in errs.iter().take(8) {
        let code_prefix = format!("[{}] ", d.code.as_str());
        uniq.insert(format!(
            "{}{} (file={}, start={}, end={})",
            code_prefix,
            d.message,
            d.primary.span.file_id.0,
            d.primary.span.start,
            d.primary.span.end
        ));
    }
    let total = errs.len();
    let mut parts = uniq.into_iter().collect::<Vec<_>>();
    if total > parts.len() {
        parts.push(format!("... and {} more diagnostics", total - parts.len()));
    }
    parts.join(" / ")
}

fn llvm_output_has_function(out: &str, name: &str) -> bool {
    out.lines()
        .filter_map(parse_declared_or_defined_function_name)
        .any(|n| n == name)
}

pub fn minify_ll_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for line in input.lines() {
        let mut in_quote = false;
        let mut comment_start = None;
        for (i, c) in line.char_indices() {
            if c == '"' {
                in_quote = !in_quote;
            } else if c == ';' && !in_quote {
                comment_start = Some(i);
                break;
            }
        }
        let content = if let Some(idx) = comment_start {
            &line[..idx]
        } else {
            line
        };
        let trimmed = content.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push_str(trimmed);
        out.push('\n');
    }
    out
}

fn append_llvmir_block(out: &mut String, block: &crate::ast::LlvmIrBlock) {
    for line in &block.lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push('\n');
}

fn lower_parsed_fn_with_gates(
    name: &str,
    signature: &TypeExpr,
    params: &[Ident],
    body: &Block,
    target: CompileTarget,
    profile: BuildProfile,
    test_mode: bool,
) -> Option<String> {
    if !params.is_empty() {
        return None;
    }

    let result_ty = match signature.as_unspanned() {
        TypeExpr::Function { result, .. } => result.as_ref(),
        _ => return None,
    };
    if !matches!(result_ty.as_unspanned(), TypeExpr::I32) {
        return None;
    }

    let active =
        target_precheck::active_stmt_indices_with_test_mode(body, target, profile, test_mode);
    if active.len() != 1 {
        return None;
    }
    let ret_value = match &body.items[active[0]] {
        Stmt::Expr(expr) => lower_i32_literal_expr(expr)?,
        _ => return None,
    };

    Some(format!(
        "define i32 @{}() {{\nentry:\n  ret i32 {}\n}}",
        name, ret_value
    ))
}

fn lower_i32_literal_expr(expr: &PrefixExpr) -> Option<i32> {
    if expr.items.len() != 1 {
        return None;
    }
    match &expr.items[0] {
        PrefixItem::Literal(Literal::Int(text), _) => crate::integer_literal::parse_i32_literal(text).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod never_tests;
#[cfg(test)]
mod raw_tests;
#[cfg(test)]
mod stack_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::Severity;
    use crate::lexer;
    use crate::parser;
    use crate::span::FileId;

    pub(super) fn parse_module(src: &str) -> Module {
        let file_id = FileId(0);
        let lexed = lexer::lex(file_id, src);
        let parsed = parser::parse_tokens(file_id, lexed);
        let has_error = parsed
            .diagnostics
            .iter()
            .any(|d| matches!(d.severity, Severity::Error));
        assert!(!has_error, "parse diagnostics: {:?}", parsed.diagnostics);
        parsed.module.expect("module should parse")
    }

    #[test]
    fn i64_literals_lower_to_llvm_immediates() {
        let mut types = TypeCtx::new();
        let ty = BackendScalarType::I64.type_id(&mut types);
        let sigs = BTreeMap::new();
        let reachable = BTreeSet::new();
        let mut module = ModuleLowering::new(&sigs, None, "");
        let mut ctx = LowerCtx::new("f", &sigs, &reachable, &[], &mut module);
        for value in [i64::MIN, -1, 0, 0x1_0000_0001, i64::MAX] {
            let expr = HirExpr {
                ty,
                kind: HirExprKind::LiteralI64(value),
                span: Span::dummy(),
            };
            let Lowered::Value(immediate) = lower_hir_expr(&types, &mut ctx, &expr).unwrap() else {
                panic!("expected an LLVM value");
            };
            assert_eq!(immediate.ty, LlTy::I64);
            assert_eq!(immediate.repr, format!("{value}"));
            assert!(ctx.out.is_empty());
        }
    }

    #[test]
    fn scalar_entry_omits_linear_memory_and_unreachable_allocator() {
        for helper in ["", "fn alloc_raw %fn i32 i32 \\n:\n    n\n"] {
            let src = format!(
                "#target llvm\n#no_prelude\n#entry main\n{helper}fn id %fn i32 i32 \\x:\n    x\nfn main %fn void i32 \\void:\n    id 579\n"
            );
            let ll = emit_ll_from_module(&parse_module(&src)).unwrap();
            assert!(llvm_output_has_function(&ll, "main"), "{ll}");
            assert!(!ll.contains("__nepl_fallback"), "{ll}");
            assert!(!ll.contains("67108864 x i8"), "{ll}");
            assert!(!ll.contains("alloc_raw"), "{ll}");
        }
    }

    #[test]
    fn aggregate_entry_uses_exactly_one_linear_memory_and_allocator() {
        for helper in ["", "fn alloc_raw %fn i32 i32 \\n:\n    16\n"] {
            let src = format!(
                "#target llvm\n#no_prelude\n#entry main\n{helper}struct Boxed:\n    n %i32\nfn main %fn void i32 \\void:\n    let b Boxed 579\n    b.n\n"
            );
            let ll = emit_ll_from_module(&parse_module(&src)).unwrap();
            assert_eq!(ll.matches("global [67108864 x i8]").count(), 1, "{ll}");
            assert_eq!(llvm_output_has_function(&ll, "__nepl_fallback_alloc"), helper.is_empty(), "{ll}");
            assert_eq!(ll.contains("alloc_raw"), !helper.is_empty(), "{ll}");
        }
    }

    #[test]
    fn raw_alloc_call_uses_a_declared_provider_or_one_fallback() {
        let call = "  %ptr = call i32 @\"alloc\" (i32 4)\n";
        let mut comment = format!("; {call}");
        emit_alloc_alias_if_needed(&mut comment);
        assert!(!llvm_output_has_function(&comment, "alloc"));

        let mut external = format!("declare i32 @alloc(i32)\n{call}");
        emit_alloc_alias_if_needed(&mut external);
        assert!(!external.contains("__nepl_fallback"));

        let mut local = String::from(call);
        emit_alloc_alias_if_needed(&mut local);
        emit_alloc_alias_if_needed(&mut local);
        assert_eq!(local.matches("define i32 @alloc(").count(), 1, "{local}");
        assert_eq!(local.matches("define internal i32 @__nepl_fallback_alloc(").count(), 1);
    }

    #[test]
    fn raw_call_to_local_extern_name_emits_one_link_declaration() {
        let src = r#"
#target llvm
#entry main
#extern "c" "abs" fn positive %fn i32 i32
#extern "c" "abs" fn absolute %fn i32 i32
#extern "c" "unused" fn unused %fn i32 i32
fn main %fn void i32 \void:
    #llvmir:
        define i32 @main() {
        entry:
            ; %ignored = call i32 @unused(i32 3)
            %x = call i32 @positive(i32 -7)
            %y = call i32 @"positive"(i32 %x)
            %z = tail call i32 @absolute(i32 %y)
            ret i32 %z
        }
"#;
        let ll = emit_ll_from_module(&parse_module(src)).unwrap();
        assert!(llvm_output_has_function(&ll, "abs"), "{ll}");
        assert!(llvm_output_has_function(&ll, "positive"));
        assert!(llvm_output_has_function(&ll, "absolute"));
        assert!(!llvm_output_has_function(&ll, "unused"));
        assert_eq!(
            ll.lines()
                .filter_map(parse_declared_or_defined_function_name)
                .filter(|name| *name == "abs")
                .count(),
            1
        );
    }

    #[test]
    fn raw_link_declaration_and_nepl_call_share_the_symbol() {
        let src = r#"
#target llvm
#entry main
#extern "c" "abs" fn positive %fn i32 i32
#llvmir:
    declare i32 @abs(i32)
fn main %fn void i32 \void:
    positive -7
"#;
        let ll = emit_ll_from_module(&parse_module(src)).unwrap();
        assert!(llvm_output_has_function(&ll, "positive"), "{ll}");
        assert_eq!(
            ll.lines()
                .filter_map(parse_declared_or_defined_function_name)
                .filter(|name| *name == "abs")
                .count(),
            1
        );
    }

    #[test]
    fn emit_ll_collects_top_and_fn_blocks() {
        let src = r#"
#indent 4
#target llvm

#llvmir:
    ; module header
    target triple = "x86_64-pc-linux-gnu"

fn body %fn void i32 \void:
    #llvmir:
        define i32 @body() {
        entry:
            ret i32 7
        }
"#;
        let module = parse_module(src);
        let ll = emit_ll_from_module(&module).expect("llvm ir should be emitted");
        assert!(ll.contains("; module header"));
        assert!(ll.contains("define i32 @body()"));
        assert!(ll.contains("    ret i32 7"));
    }

    #[test]
    fn emit_ll_skips_unsupported_parsed_function_body() {
        // Functions with parameters are not lowered by lower_parsed_fn_with_gates
        // (only zero-parameter i32-returning functions with a literal body are supported).
        // The function typechecks fine but must not appear in the LLVM output.
        let src = r#"
#target llvm
fn body %fn i32 i32 \x:
    x
"#;
        let module = parse_module(src);
        let ll =
            emit_ll_from_module(&module).expect("unsupported parsed function should be skipped");
        assert!(!ll.contains("define i32 @body("));
    }

    #[test]
    fn emit_ll_supports_parsed_const_i32_function() {
        let src = r#"
#target llvm
fn c %fn void i32 \void:
    123
"#;
        let module = parse_module(src);
        let ll = emit_ll_from_module(&module).expect("const i32 function should be lowered");
        assert!(ll.contains("define i32 @c()"));
        assert!(ll.contains("ret i32 123"));
    }

    #[test]
    fn emit_ll_respects_if_target_gate() {
        let src = r#"
#target llvm
#if[target=wasm]
fn w %fn void i32 \void:
    #wasm:
        i32.const 1

#if[target=llvm]
fn l %fn void i32 \void:
    #llvmir:
        define i32 @l() {
        entry:
            ret i32 9
        }
"#;
        let module = parse_module(src);
        let ll = emit_ll_from_module_for_target(
            &module,
            CompileTarget::Llvm,
            BuildProfile::Debug,
            false,
        )
        .expect("llvm-gated items should compile");
        assert!(ll.contains("define i32 @l()"));
        assert!(!ll.contains("define i32 @w()"));
    }

    #[test]
    fn emit_ll_supports_function_body_if_target_raw() {
        let src = r#"
#target llvm
fn f %fn void i32 \void:
    #if[target=wasm]
    #wasm:
        i32.const 1
    #if[target=llvm]
    #llvmir:
        define i32 @f() {
        entry:
            ret i32 42
        }
"#;
        let module = parse_module(src);
        let ll = emit_ll_from_module_for_target(
            &module,
            CompileTarget::Llvm,
            BuildProfile::Debug,
            false,
        )
        .expect("llvm raw function body should be selected");
        assert!(ll.contains("define i32 @f()"));
        assert!(ll.contains("ret i32 42"));
    }

    #[test]
    fn emit_ll_rejects_entry_with_wasm_body() {
        let src = r#"
#target llvm
#entry main
fn main %fn void i32 \void:
    #wasm:
        i32.const 1
"#;
        let module = parse_module(src);
        let err = emit_ll_from_module(&module).expect_err("entry with #wasm body must fail");
        assert!(matches!(err, LlvmCodegenError::TypecheckFailed { .. }));
    }

    #[test]
    fn emit_ll_generates_main_bridge_from_entry() {
        let src = r#"
#target llvm
#entry boot
fn boot %fn void i32 \void:
    #llvmir:
        define i32 @boot() {
        entry:
            ret i32 9
        }
"#;
        let module = parse_module(src);
        let ll = emit_ll_from_module(&module).expect("entry bridge should be emitted");
        assert!(llvm_output_has_function(&ll, "boot"), "{ll}");
        let (_, wrapper) = ll.split_once("define i32 @main()").unwrap();
        assert!(wrapper.contains("call i32 @\"boot__void__i32__pure\"()"), "{ll}");
    }

    #[test]
    fn emit_ll_accepts_top_level_raw_main_entry() {
        let src = r#"
#target llvm
#entry main
#llvmir:
    define i32 @main() {
    entry:
        ret i32 7
    }
"#;
        let module = parse_module(src);
        let ll = emit_ll_from_module(&module).expect("raw top-level main should satisfy #entry");
        assert!(ll.contains("define i32 @main()"));
        assert!(ll.contains("ret i32 7"));
    }

    #[test]
    fn emit_ll_bridges_top_level_raw_non_main_entry() {
        let src = r#"
#target llvm
#entry boot
#llvmir:
    define i32 @boot() {
    entry:
        ret i32 11
    }
"#;
        let module = parse_module(src);
        let ll = emit_ll_from_module(&module).expect("raw top-level entry should be bridged");
        assert!(ll.contains("define i32 @boot()"));
        assert!(ll.contains("define i32 @main()"));
        assert!(ll.contains("call i32 @boot()"));
    }
}
