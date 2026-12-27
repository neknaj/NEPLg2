use alloc::boxed::Box;
use alloc::format;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{Effect, TypeExpr};
use crate::diagnostic_codes::{DiagnosticCode, ParserDiagnosticCode};
use crate::lexer::TokenKind;
use crate::qualified_name::member_tail;
use crate::span::Span;

use super::push_type_arity_hint;
use super::Parser;

struct Neplg21ParsedType {
    ty: TypeExpr,
    grouped: bool,
}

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

    pub(super) fn register_type_arity_hint(&mut self, name: &str, arity: usize) {
        push_type_arity_hint(&mut self.type_arity_hints, name.to_string(), arity);
    }

    fn parse_neplg21_type_expr_internal(&mut self) -> Option<TypeExpr> {
        Some(self.parse_neplg21_type_expr_marked()?.ty)
    }

    fn parse_neplg21_type_expr_marked(&mut self) -> Option<Neplg21ParsedType> {
        match self.peek_kind()? {
            TokenKind::UnitLiteral => {
                self.next();
                Some(Neplg21ParsedType {
                    ty: TypeExpr::Unit,
                    grouped: false,
                })
            }
            TokenKind::KwFn => {
                self.next();
                Some(Neplg21ParsedType {
                    ty: self.parse_neplg21_function_type(Effect::Pure)?,
                    grouped: false,
                })
            }
            TokenKind::Ident(ref name)
                if name == "impure" && matches!(self.peek_kind_at(1), Some(TokenKind::KwFn)) =>
            {
                self.next();
                self.next();
                Some(Neplg21ParsedType {
                    ty: self.parse_neplg21_function_type(Effect::Impure)?,
                    grouped: false,
                })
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
                        return Some(Neplg21ParsedType {
                            ty: TypeExpr::Boxed(Box::new(inner)),
                            grouped: false,
                        });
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
                            None | Some(TokenKind::RParen | TokenKind::Newline | TokenKind::Dedent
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
                Some(Neplg21ParsedType { ty, grouped: false })
            }
            TokenKind::Dot => Some(Neplg21ParsedType {
                ty: self.parse_type_label()?,
                grouped: false,
            }),
            TokenKind::LParen => {
                self.next();
                if self.consume_if(&TokenKind::RParen) {
                    Some(Neplg21ParsedType {
                        ty: TypeExpr::Unit,
                        grouped: false,
                    })
                } else {
                    let inner = self.parse_neplg21_type_expr()?;
                    if let TypeExpr::Apply(base, args) = inner.as_unspanned() {
                        if let TypeExpr::Named(name) = base.as_unspanned() {
                            self.reject_extra_type_arguments(name, args.len(), inner.span());
                        }
                    }
                    self.expect(&TokenKind::RParen)?;
                    Some(Neplg21ParsedType {
                        ty: inner,
                        grouped: true,
                    })
                }
            }
            TokenKind::Ampersand => {
                let _ = self.next();
                let is_mut = self.consume_if(&TokenKind::KwMut);
                let inner = self.parse_neplg21_type_expr()?;
                Some(Neplg21ParsedType {
                    ty: TypeExpr::Reference(Box::new(inner), is_mut),
                    grouped: false,
                })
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
        let result = self.parse_neplg21_type_expr_marked()?;
        Some(Self::combine_neplg21_function_type(
            params,
            result.ty,
            effect,
            !result.grouped,
        ))
    }

    fn combine_neplg21_function_type(
        params: Vec<TypeExpr>,
        result: TypeExpr,
        effect: Effect,
        flatten_nested: bool,
    ) -> TypeExpr {
        // 関数を結合しても、戻り型の名前解決と診断には宣言元のファイルと位置が必要である。
        match result {
            TypeExpr::Function {
                params: mut nested_params,
                result: nested_result,
                effect: nested_effect,
            } if flatten_nested
                && effect == nested_effect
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

    /// Only parentheses delimit the end of a type unambiguously. After an
    /// ungrouped annotation the next identifier can start a value expression.
    fn reject_extra_type_arguments(&mut self, name: &str, arity: usize, complete: Span) {
        let mut depth = 0usize;
        let mut offset = 0;
        loop {
            match self.peek_kind_at(offset) {
                Some(TokenKind::RParen) if depth == 0 => break,
                Some(TokenKind::RParen) => depth -= 1,
                Some(TokenKind::LParen) => depth += 1,
                None | Some(TokenKind::Newline | TokenKind::Dedent | TokenKind::Semicolon | TokenKind::Eof) => return,
                _ => {}
            }
            offset += 1;
        }
        if offset == 0 {
            return;
        }
        let unexpected = self.peek_span().unwrap_or(complete);
        let noun = if arity == 1 { "argument" } else { "arguments" };
        let error = self.error_with_code(
            DiagnosticCode::Parser(ParserDiagnosticCode::TypeExprInvalid),
            format!("unexpected input after the {arity} type {noun} of `{name}`"),
            unexpected,
        ).with_secondary_label(complete, Some("this type is complete".into()))
         .with_help("close the parentheses after the last type argument");
        self.diagnostics.push(error);
        for _ in 0..offset {
            self.next();
        }
    }

    pub(super) fn neplg21_type_arity(&self, name: &str) -> usize {
        let name_tail = member_tail(name);
        for (known, arity) in self.type_arity_hints.iter().rev() {
            if known == name || known == name_tail {
                return *arity;
            }
        }
        0
    }
}
