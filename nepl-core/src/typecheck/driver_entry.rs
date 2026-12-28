use alloc::string::String;
use alloc::vec::Vec;

use crate::ast::{Ident, Module, Stmt};
use crate::compiler::{BuildProfile, CompileTarget};
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::ResolveDiagnosticCode;

use super::diagnostics::resolve_error;
use super::env::{Binding, BindingKind};

pub(super) fn resolve_entry_function(
    module: &Module,
    target: CompileTarget,
    profile: BuildProfile,
    test_mode: bool,
    entry: Option<(Ident, Vec<&Binding>)>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<String> {
    if let Some((id, bindings)) = entry {
        let mut func_symbols = Vec::new();
        for b in bindings {
            if let BindingKind::Func { symbol, .. } = &b.kind {
                func_symbols.push(symbol.clone());
            }
        }
        if func_symbols.len() == 1 {
            Some(func_symbols.remove(0))
        } else if top_level_llvmir_defines_entry(module, target, profile, test_mode, &id.name)
        {
            None
        } else {
            diagnostics.push(resolve_error(
                ResolveDiagnosticCode::EntryFunctionMissingOrAmbiguous,
                "entry function is missing or ambiguous",
                id.span,
            ));
            None
        }
    } else {
        None
    }
}

fn top_level_llvmir_defines_entry(
    module: &Module,
    target: CompileTarget,
    profile: BuildProfile,
    test_mode: bool,
    entry: &str,
) -> bool {
    if !target.is_llvm() {
        return false;
    }
    for idx in crate::target_precheck::active_stmt_indices_with_test_mode(
        &module.root,
        target,
        profile,
        test_mode,
    ) {
        if let Stmt::LlvmIr(block) = &module.root.items[idx] {
            for line in &block.lines {
                if crate::llvm_ir::parse_defined_function_name(line) == Some(entry) {
                    return true;
                }
            }
        }
    }
    false
}
