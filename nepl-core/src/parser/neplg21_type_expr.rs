use alloc::boxed::Box;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{Effect, TypeExpr};
use crate::diagnostic_codes::{DiagnosticCode, ParserDiagnosticCode};
use crate::lexer::TokenKind;
use crate::span::Span;

use super::Parser;

impl Parser {
    pub(super) fn is_neplg21_prefix_type_expr_start(&self) -> bool {
        match self.peek_kind() {
            Some(TokenKind::KwFn) => true,
            Some(TokenKind::Ident(ref name))
                if name == "impure" && matches!(self.peek_kind_at(1), Some(TokenKind::KwFn)) =>
            {
                true
            }
            Some(TokenKind::Ident(ref name))
                if !matches!(self.peek_kind_at(1), Some(TokenKind::LAngle))
                    && self.neplg21_type_arity(name) > 0 =>
            {
                true
            }
            _ => false,
        }
    }

    pub(super) fn parse_neplg21_type_expr(&mut self) -> Option<TypeExpr> {
        let start_span = self.peek_span().unwrap_or_else(Span::dummy);
        let ty = self.parse_neplg21_type_expr_internal()?;
        let end_span = self.previous_span().unwrap_or(start_span);
        let span = start_span.join(end_span).unwrap_or(start_span);
        Some(ty.with_span(span))
    }

    fn parse_neplg21_type_expr_internal(&mut self) -> Option<TypeExpr> {
        match self.peek_kind()? {
            TokenKind::UnitLiteral => {
                self.next();
                Some(TypeExpr::Unit)
            }
            TokenKind::KwFn => {
                self.next();
                Some(self.parse_neplg21_function_type(Effect::Pure)?)
            }
            TokenKind::Ident(ref name)
                if name == "impure" && matches!(self.peek_kind_at(1), Some(TokenKind::KwFn)) =>
            {
                self.next();
                self.next();
                Some(self.parse_neplg21_function_type(Effect::Impure)?)
            }
            TokenKind::Ident(_) => {
                let (name, name_span) = self.parse_path_ident()?;
                let mut ty = match name.as_str() {
                    "i32" => TypeExpr::I32,
                    "u8" => TypeExpr::U8,
                    "f32" => TypeExpr::F32,
                    "bool" => TypeExpr::Bool,
                    "char" => TypeExpr::Char,
                    "never" => TypeExpr::Never,
                    "str" => TypeExpr::Str,
                    "Box" => {
                        let inner = self.parse_neplg21_type_expr()?;
                        return Some(TypeExpr::Boxed(Box::new(inner)));
                    }
                    _ => TypeExpr::Named(name.clone()),
                };

                let arity = self.neplg21_type_arity(&name);
                if arity > 0 {
                    let base = ty.with_span(name_span);
                    let mut args = Vec::new();
                    for index in 0..arity {
                        if matches!(
                            self.peek_kind(),
                            None | Some(TokenKind::Newline | TokenKind::Dedent
                                | TokenKind::Semicolon | TokenKind::Eof)
                        ) {
                            let span = self.peek_span().unwrap_or(name_span);
                            let noun = if arity == 1 { "argument" } else { "arguments" };
                            let error = self.error_with_code(
                                DiagnosticCode::Parser(ParserDiagnosticCode::TypeExprInvalid),
                                format!("`{name}` needs {arity} type {noun}, found {index}"),
                                span,
                            ).with_secondary_label(name_span, Some("the type application starts here".into())).with_help("supply the missing type or write `.` if the expression determines it");
                            self.diagnostics.push(error);
                            return None;
                        }
                        args.push(self.parse_neplg21_type_expr()?);
                    }
                    ty = TypeExpr::Apply(Box::new(base), args);
                } else {
                    ty = ty.with_span(name_span);
                }
                Some(ty)
            }
            TokenKind::Dot => Some(self.parse_type_label()?),
            TokenKind::Ampersand => {
                let _ = self.next();
                let is_mut = self.consume_if(&TokenKind::KwMut);
                let inner = self.parse_neplg21_type_expr()?;
                Some(TypeExpr::Reference(Box::new(inner), is_mut))
            }
            _ => {
                let span = self.peek_span().unwrap_or_else(Span::dummy);
                self.push_error_with_code(
                    DiagnosticCode::Parser(ParserDiagnosticCode::TypeExprInvalid),
                    "invalid NEPLg2.1 prefix type expression",
                    span,
                );
                self.next();
                None
            }
        }
    }

    fn parse_neplg21_function_type(&mut self, effect: Effect) -> Option<TypeExpr> {
        let params = if self.consume_if(&TokenKind::VoidMarker) {
            Vec::new()
        } else {
            vec![self.parse_neplg21_type_expr()?]
        };
        let result = self.parse_neplg21_type_expr_internal()?;
        Some(Self::combine_neplg21_function_type(params, result, effect))
    }

    /// 宣言の仮引数に対応する部分だけを一度に受け取る。同じ effect の連鎖の
    /// 残りは呼び出しの結果となる。引数自体の型と、引数のない関数の境界は保持する。
    pub(super) fn bind_neplg21_parameters(signature: TypeExpr, arity: usize) -> TypeExpr {
        let span = signature.span();
        let ty = match signature.into_unspanned() {
            TypeExpr::Function {
                mut params,
                result,
                effect,
            } if arity > 0 && arity < params.len() => {
                let returned = TypeExpr::Function {
                    params: params.split_off(arity),
                    result,
                    effect,
                };
                TypeExpr::Function {
                    params,
                    result: Box::new(returned),
                    effect,
                }
            }
            other => other,
        };
        ty.with_span(span)
    }

    fn combine_neplg21_function_type(
        params: Vec<TypeExpr>,
        result: TypeExpr,
        effect: Effect,
    ) -> TypeExpr {
        // 関数を結合しても、戻り型の名前解決と診断には宣言元のファイルと位置が必要である。
        match result {
            TypeExpr::Function {
                params: mut nested_params,
                result: nested_result,
                effect: nested_effect,
            } if effect == nested_effect
                && !params.is_empty()
                && !nested_params.is_empty() =>
            {
                let mut all_params = params;
                all_params.append(&mut nested_params);
                TypeExpr::Function {
                    params: all_params,
                    result: nested_result,
                    effect,
                }
            }
            other => TypeExpr::Function {
                params,
                result: Box::new(other),
                effect,
            },
        }
    }
}
