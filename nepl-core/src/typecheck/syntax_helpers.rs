use crate::ast::{Block, Directive, Stmt};
use crate::compiler::{BuildProfile, CompileTarget};

pub(super) fn split_qualified_name(name: &str) -> Option<(&str, &str)> {
    crate::qualified_name::split_leading_qualifier(name)
}

pub(super) fn variant_member_tail(name: &str) -> &str {
    crate::qualified_name::member_tail(name)
}

/// 負号の直後に空白がある場合も、字句の末尾から不正な桁の位置を求める。
pub(super) fn checked_integer(
    text: &str,
    span: crate::span::Span,
) -> Result<i32, crate::diagnostic::Diagnostic> {
    use super::diagnostics::type_error;
    use crate::diagnostic_codes::TypeDiagnosticCode;
    use crate::integer_literal::{parse_i32_literal, IntegerError};

    let code = TypeDiagnosticCode::LiteralIntInvalid;
    let allowed = |radix| match radix {
        2 => "`0` and `1`",
        8 => "`0` through `7`",
        16 => "`0` through `9` and `a` through `f` (either case)",
        _ => "`0` through `9`",
    };
    parse_i32_literal(text).map_err(|error| match error {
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
                crate::span::Span::new(span.file_id, start, start + digit.len_utf8() as u32)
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
        IntegerError::OutOfRange => {
            type_error(code, "integer literal is outside the range of `i32`", span)
                .with_help("use an integer from -2147483648 through 2147483647")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
