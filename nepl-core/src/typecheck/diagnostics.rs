use alloc::string::String;

use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::{
    DiagnosticCode, EffectDiagnosticCode, ResolveDiagnosticCode, TypeDiagnosticCode,
};
use crate::span::Span;

pub(super) fn type_error(
    code: TypeDiagnosticCode,
    message: impl Into<String>,
    span: Span,
) -> Diagnostic {
    Diagnostic::error_with_code(DiagnosticCode::Type(code), message, span)
}

pub(super) fn effect_error(
    code: EffectDiagnosticCode,
    message: impl Into<String>,
    span: Span,
) -> Diagnostic {
    Diagnostic::error_with_code(DiagnosticCode::Effect(code), message, span)
}

pub(super) fn resolve_error(
    code: ResolveDiagnosticCode,
    message: impl Into<String>,
    span: Span,
) -> Diagnostic {
    Diagnostic::error_with_code(DiagnosticCode::Resolve(code), message, span)
}

pub(super) fn resolve_warning(
    code: ResolveDiagnosticCode,
    message: impl Into<String>,
    span: Span,
) -> Diagnostic {
    Diagnostic::warning_with_code(DiagnosticCode::Resolve(code), message, span)
}

/// ソースを読み込んだ trait では必須メソッドの宣言を指す。
/// メタデータ経由で宣言の位置がない場合も、必要なシグネチャを示す。
pub(super) fn with_trait_requirement(
    diagnostic: Diagnostic,
    items: &[crate::ast::Stmt],
    trait_span: Span,
    method: &str,
    signature: &str,
) -> Diagnostic {
    let declaration = items.iter().find_map(|item| match item {
        crate::ast::Stmt::Trait(trait_def) if trait_def.name.span == trait_span => trait_def
            .methods
            .iter()
            .find(|decl| decl.name.name == method)
            .map(|decl| decl.name.span),
        _ => None,
    });
    let message = alloc::format!("the trait requires `fn {method} %{signature}`");
    if let Some(span) = declaration {
        diagnostic.with_secondary_label(span, Some(message))
    } else {
        diagnostic.with_note(message)
    }
}
