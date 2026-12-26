use alloc::format;

use crate::ast::Effect;
use crate::compiler::CompileTarget;
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::EffectDiagnosticCode;
use crate::effects::{internal_effect_surface_fold, raw_callee_internal_effect, InternalEffect};
use crate::span::Span;

use super::diagnostics::effect_error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExternImportModule {
    WasiSnapshotPreview1,
}

impl ExternImportModule {
    pub(super) fn from_module_name(name: &str) -> Option<Self> {
        match name {
            "wasi_snapshot_preview1" => Some(Self::WasiSnapshotPreview1),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) const fn module_name(self) -> &'static str {
        match self {
            Self::WasiSnapshotPreview1 => "wasi_snapshot_preview1",
        }
    }

    pub(super) const fn is_allowed_for_target(self, target: CompileTarget) -> bool {
        match self {
            Self::WasiSnapshotPreview1 => {
                matches!(target, CompileTarget::Wasi | CompileTarget::Wasix)
            }
        }
    }
}

/// 外部シンボルが要求する effect を宣言時に確認する。
/// 関数値の型にも同じ制約を適用し、局所名による別名の影響を受けない。
pub(super) fn check_declared_effect(
    module: &str,
    symbol: &str,
    effect: Effect,
    signature_span: Span,
) -> Option<Diagnostic> {
    if effect == Effect::Impure {
        return None;
    }
    let operation = raw_callee_internal_effect(symbol)?;
    if internal_effect_surface_fold(&operation) != Some(Effect::Impure) {
        return None;
    }
    let reason = match operation {
        InternalEffect::ExternalIo { .. } => "performs external I/O",
        InternalEffect::Nondet { .. } => "can return different values for the same arguments",
        _ => "accesses mutable state",
    };
    Some(
        effect_error(
            EffectDiagnosticCode::ExternRequiresImpure,
            format!("external function `{module}::{symbol}` {reason} and cannot be declared pure"),
            signature_span,
        )
        .with_help("Use `%impure fn` for this declaration and `impure fn` between its parameters."),
    )
}

#[cfg(test)]
mod tests {
    use super::ExternImportModule;
    use crate::compiler::CompileTarget;

    #[test]
    fn wasi_import_module_round_trips_through_typed_domain() {
        let module = ExternImportModule::WasiSnapshotPreview1;
        assert_eq!(
            ExternImportModule::from_module_name(module.module_name()),
            Some(module)
        );
        assert_eq!(ExternImportModule::from_module_name("env"), None);
    }

    #[test]
    fn wasi_import_module_declares_allowed_targets() {
        let module = ExternImportModule::WasiSnapshotPreview1;
        assert!(!module.is_allowed_for_target(CompileTarget::Wasm));
        assert!(module.is_allowed_for_target(CompileTarget::Wasi));
        assert!(module.is_allowed_for_target(CompileTarget::Wasix));
        assert!(!module.is_allowed_for_target(CompileTarget::Llvm));
    }
}
