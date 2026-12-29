use crate::ast::{Block, Directive, Stmt};
use crate::compiler::{BuildProfile, CompileTarget};
use crate::diagnostic::Diagnostic;
use crate::integer_literal::{parse_i32_literal, parse_i64_literal, IntegerError};
use crate::span::Span;

pub(super) fn split_qualified_name(name: &str) -> Option<(&str, &str)> {
    crate::qualified_name::split_leading_qualifier(name)
}

pub(super) fn variant_member_tail(name: &str) -> &str {
    crate::qualified_name::member_tail(name)
}

pub(super) fn checked_integer(text: &str, span: Span) -> Result<i32, Diagnostic> {
    parse_i32_literal(text)
        .map_err(|error| integer_diagnostic(text, span, error, "i32", i32::MIN, i32::MAX))
}

pub(super) fn checked_integer_i64(text: &str, span: Span) -> Result<i64, Diagnostic> {
    parse_i64_literal(text)
        .map_err(|error| integer_diagnostic(text, span, error, "i64", i64::MIN, i64::MAX))
}

/// 負号の直後に空白がある場合も、字句の末尾から不正な桁の位置を求める。
fn integer_diagnostic<T: core::fmt::Display>(
    text: &str,
    span: Span,
    error: IntegerError,
    ty: &str,
    min: T,
    max: T,
) -> Diagnostic {
    use super::diagnostics::type_error;
    use crate::diagnostic_codes::TypeDiagnosticCode;

    let code = TypeDiagnosticCode::LiteralIntInvalid;
    let allowed = |radix| match radix {
        2 => "`0` and `1`",
        8 => "`0` through `7`",
        16 => "`0` through `9` and `a` through `f` (either case)",
        _ => "`0` through `9`",
    };
    match error {
        IntegerError::MissingDigits { radix } => type_error(
            code,
            alloc::format!("missing digits after the base-{radix} prefix"),
            span,
        )
        .with_help(alloc::format!(
            "add one or more digits using {}",
            allowed(radix)
        )),
        IntegerError::InvalidDigit {
            radix,
            digit,
            offset,
        } => {
            let tail = text.len() - offset;
            let label = if tail <= span.len() as usize {
                let start = span.end - tail as u32;
                Span::new(span.file_id, start, start + digit.len_utf8() as u32)
            } else {
                span
            };
            type_error(
                code,
                alloc::format!("`{digit}` is not a base-{radix} digit"),
                label,
            )
            .with_help(alloc::format!(
                "use {} for a base-{radix} integer",
                allowed(radix)
            ))
        }
        IntegerError::OutOfRange => type_error(
            code,
            alloc::format!("integer literal is outside the range of `{ty}`"),
            span,
        )
        .with_help(alloc::format!("use an integer from {min} through {max}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::FileId;

    #[test]
    fn integer_width_controls_range_diagnostics_but_keeps_digit_positions() {
        let file = FileId(3);
        let span = Span::new(file, 4, 14);
        let narrow = checked_integer("2147483648", span).unwrap_err();
        assert_eq!(narrow.primary.span, span);
        assert!(narrow.message.contains("`i32`"));
        assert_eq!(checked_integer_i64("2147483648", span), Ok(2147483648));

        let span = Span::new(file, 4, 23);
        let wide = checked_integer_i64("9223372036854775808", span).unwrap_err();
        assert_eq!(wide.code.as_str(), "type.literal.int_invalid");
        assert_eq!(wide.primary.span, span);
        assert!(wide.message.contains("`i64`"));
        assert_eq!(
            wide.helps[0],
            "use an integer from -9223372036854775808 through 9223372036854775807"
        );

        // 元の式は `- 0X7z` であり、構文解析で空白を除いても末尾の z だけを示す。
        let span = Span::new(file, 4, 10);
        let bad = checked_integer_i64("-0X7z", span).unwrap_err();
        assert_eq!(bad.primary.span, Span::new(file, 9, 10));
        assert_eq!(bad, checked_integer("-0X7z", span).unwrap_err());
    }

    #[test]
    fn split_qualified_name_uses_first_separator() {
        assert_eq!(split_qualified_name("Result::Ok"), Some(("Result", "Ok")));
        assert_eq!(
            split_qualified_name("dep::Result::Ok"),
            Some(("dep", "Result::Ok"))
        );
        assert_eq!(split_qualified_name("Ok"), None);
    }

    #[test]
    fn variant_member_tail_uses_last_separator() {
        assert_eq!(variant_member_tail("Result::Ok"), "Ok");
        assert_eq!(variant_member_tail("module::Result::Ok"), "Ok");
        assert_eq!(variant_member_tail("Ok"), "Ok");
    }
}

pub(super) fn gate_allows(
    d: &Directive,
    target: CompileTarget,
    active_profile: BuildProfile,
    test_mode: bool,
) -> Option<bool> {
    crate::target_gate::directive_gate_allows(d, target, active_profile, test_mode)
}

/// 宣言の事前登録、関数型の境界推論、本体の検査で同一の文を選択する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StatementGates {
    pub(super) target: CompileTarget,
    pub(super) profile: BuildProfile,
    pub(super) test_mode: bool,
}

impl StatementGates {
    pub(super) fn active(self, block: &Block) -> impl Iterator<Item = &Stmt> + Clone {
        let mut pending_if = None;
        block.items.iter().filter_map(move |stmt| {
            if let Stmt::Directive(d) = stmt {
                if let Some(allowed) = gate_allows(d, self.target, self.profile, self.test_mode) {
                    pending_if = Some(allowed);
                    return None;
                }
            }
            pending_if.take().unwrap_or(true).then_some(stmt)
        })
    }
}
