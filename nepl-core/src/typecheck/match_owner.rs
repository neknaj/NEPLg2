//! match の照合対象の推論と、各分岐の検査で同じ列挙型の宣言を参照する。

use alloc::format;

use crate::ast::{Ident, Visibility};
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::{ResolveDiagnosticCode, TypeDiagnosticCode};
use crate::qualified_name::split_member_tail;
use crate::span::Span;

use super::diagnostics::{resolve_error, type_error};
use super::env::BindingKind;
use super::BlockChecker;

impl BlockChecker<'_> {
    /// バリアント名単独では列挙型を制約しない。`E::V` と `dep::E::V` では
    /// 型の宣言を、`dep::V` ではモジュールが公開したコンストラクタを参照する。
    pub(super) fn match_variant_owner<'b>(
        &'b self,
        variant: &'b Ident,
        subject: Option<&str>,
    ) -> Result<Option<&'b str>, Diagnostic> {
        let Some((prefix, member)) = split_member_tail(&variant.name) else {
            return Ok(None);
        };
        let span = || self.pattern_qualifier_span(variant, prefix);
        let ambiguous = || {
            resolve_error(
                ResolveDiagnosticCode::ImportAmbiguous,
                format!("more than one enum can supply `{}`", variant.name),
                span(),
            )
            .with_help("use a distinct module alias and qualify the enum name")
        };
        let visible = match self.labels.import_entry(prefix, variant.span) {
            Some(Some(original)) => original.as_str(),
            Some(None) => return Err(ambiguous()),
            None => prefix,
        };
        if let Some(info) = self.enums.get(visible) {
            if info.visibility == Visibility::Pub
                || self
                    .import_resolution
                    .same_module(variant.span.file_id.0, info.span.file_id.0)
            {
                return Ok(Some(visible));
            }
        }
        if let Some((module, name)) = split_member_tail(prefix) {
            if self
                .import_resolution
                .qualified_lookup_names(variant.span.file_id.0, module, name)
                .is_none()
            {
                let mut module_span = variant.span;
                module_span.end = module_span.start + (module.len() as u32).min(module_span.len());
                return Err(resolve_error(
                    ResolveDiagnosticCode::IdentifierUndefined,
                    format!("unknown module alias `{module}` in this pattern"),
                    module_span,
                )
                .with_help("check the module alias in the import declaration"));
            }
        } else if let Some((_, bindings)) = self.lookup_qualified_bindings(variant) {
            let mut owner = None;
            let mut multiple = false;
            for binding in bindings {
                if !binding.kind.is_enum_variant() {
                    continue;
                }
                let BindingKind::Func { symbol, .. } = &binding.kind else {
                    continue;
                };
                let Some((name, _)) = split_member_tail(symbol) else {
                    continue;
                };
                let Some((name, _)) = self.enums.get_key_value(name) else {
                    continue;
                };
                if subject == Some(name.as_str()) {
                    return Ok(Some(name.as_str()));
                }
                multiple |= owner.is_some() && owner != Some(name.as_str());
                owner = Some(name.as_str());
            }
            if multiple {
                return Err(ambiguous());
            }
            if owner.is_some() {
                return Ok(owner);
            }
            return Err(resolve_error(
                ResolveDiagnosticCode::IdentifierUndefined,
                format!("module `{prefix}` has no public variant named `{member}`"),
                Self::pattern_member_span(variant, member),
            )
            .with_help("check the module alias and the variant it exports"));
        }
        if self.structs.contains_key(visible) {
            return Err(type_error(
                TypeDiagnosticCode::MatchVariantUnknown,
                format!("`{prefix}` is a struct and has no enum variants"),
                span(),
            )
            .with_help("qualify the variant with its enum name"));
        }
        Err(resolve_error(
            ResolveDiagnosticCode::IdentifierUndefined,
            format!("cannot find an enum named `{prefix}` in this scope"),
            span(),
        )
        .with_help("check the enum name and the alias used to import it"))
    }

    pub(super) fn pattern_member_span(variant: &Ident, member: &str) -> Span {
        let mut span = variant.span;
        span.start = span.end.saturating_sub(member.len() as u32).max(span.start);
        span
    }

    /// 識別子間に空白があっても、最後の `::` の直前までをバイト単位で示す。
    pub(super) fn pattern_qualifier_span(&self, variant: &Ident, prefix: &str) -> Span {
        let span = variant.span;
        let width = self
            .source_map
            .and_then(|map| map.get(span.file_id))
            .and_then(|src| src.get(span.start as usize..span.end as usize))
            .and_then(split_member_tail)
            .map_or(prefix.len(), |(raw, _)| raw.trim_end().len());
        Span::new(
            span.file_id,
            span.start,
            span.start + (width as u32).min(span.len()),
        )
    }
}
