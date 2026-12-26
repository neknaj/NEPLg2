//! 同じ前置式の中で位置が定まる引数から型を集める。
//! ここでは値や関数を評価せず、副作用や所有権の検査は通常の呼び出しに任せる。

use alloc::vec::Vec;
use core::ops::Range;

use crate::ast::{Literal, PrefixItem, Symbol};
use crate::types::{TypeId, TypeKind};

use super::{BindingKind, BlockChecker, CallSignature};
use crate::typecheck::hir_finalize::type_contains_unbound_var_outside;
use crate::typecheck::type_expr::{type_from_expr, undeclared_type_name};

/// 位置が分かっても、文字リテラルのように型が文脈に依存する引数がある。
struct Argument {
    ty: Option<TypeId>,
    len: usize,
}

impl BlockChecker<'_> {
    /// 式の区切りが不明なら、そこまでに得た情報だけを使う。
    pub(super) fn collect_argument_types(
        &mut self,
        items: &mut &[PrefixItem],
        positions: Range<usize>,
        signatures: &[CallSignature<'_>],
        known: &mut Vec<(usize, TypeId)>,
    ) -> Option<usize> {
        let mut next = positions.start;
        for pos in positions {
            if items.is_empty() {
                break;
            }
            let arg = self.following_argument(items, signatures, pos)?;
            if let Some(ty) = arg.ty {
                known.push((pos, ty));
            }
            *items = &items[arg.len..];
            next = pos + 1;
        }
        Some(next)
    }

    fn following_argument(
        &mut self,
        items: &[PrefixItem],
        signatures: &[CallSignature<'_>],
        pos: usize,
    ) -> Option<Argument> {
        let (annotation, body) = match items {
            [PrefixItem::TypeAnnotation(ty, _), rest @ ..] => (Some(ty), rest),
            _ => (None, items),
        };
        let (item, rest) = body.split_first()?;
        let mut arg = match self.argument_atom(item) {
            Some(arg) => arg,
            None => {
                let PrefixItem::Symbol(Symbol::Ident(id, type_args, false)) = item else {
                    return None;
                };
                // 関数そのものを渡せる位置では、呼び出しの長さを決められない。
                if !type_args.is_empty() || self.accepts_function_argument(signatures, pos) {
                    return None;
                }
                let lookup = self.lookup_callable_apply_bindings(&id.name, false, id.span);
                if lookup.has_function_value_binding {
                    return None;
                }
                let BindingKind::Func { arity, .. } = lookup.bindings.first()?.kind else {
                    return None;
                };
                if !lookup.bindings.iter().all(|binding| {
                    matches!(binding.kind, BindingKind::Func { arity: n, .. } if n == arity)
                }) {
                    return None;
                }
                let mut known = Vec::new();
                for (i, operand) in rest.get(..arity)?.iter().enumerate() {
                    if let Some(ty) = self.argument_atom(operand)?.ty {
                        known.push((i, ty));
                    }
                }
                let candidates = lookup
                    .bindings
                    .iter()
                    .map(|binding| CallSignature::Declared(binding, &[]))
                    .collect::<Vec<_>>();
                let ty = self.project_call_type(&candidates, None, None, &known, Some(arity));
                if ty.is_some_and(|ty| matches!(self.ctx.get_ref(ty), TypeKind::Function { .. })) {
                    return None;
                }
                Argument { ty, len: arity + 1 }
            }
        };
        if let Some(annotation) = annotation {
            // ラベルの宣言はこの引数を実際に検査する位置で行う。
            let mark = self.labels.mark();
            let ty = type_from_expr(self.ctx, self.labels, annotation);
            self.labels.restore(mark);
            if !type_contains_unbound_var_outside(self.ctx, ty, &[])
                && undeclared_type_name(self.ctx, ty).is_none()
            {
                arg.ty = Some(ty);
            }
            arg.len += 1;
        }
        Some(arg)
    }

    fn argument_atom(&mut self, item: &PrefixItem) -> Option<Argument> {
        let ty = match item {
            PrefixItem::Literal(Literal::Int(_), _) => Some(self.ctx.i32()),
            PrefixItem::Literal(Literal::Float(_), _) => Some(self.ctx.f32()),
            PrefixItem::Literal(Literal::Bool(_), _) => Some(self.ctx.bool()),
            PrefixItem::Literal(Literal::Str(_), _) => Some(self.ctx.str()),
            PrefixItem::Literal(Literal::Unit, _) => Some(self.ctx.unit()),
            PrefixItem::Symbol(Symbol::Ident(id, _, false)) => {
                let value = self.lookup_unqualified_value_for_read(id, false)?;
                if matches!(
                    self.ctx.get_ref(self.ctx.resolve_id(value.ty)),
                    TypeKind::Function { .. }
                ) {
                    return None;
                }
                Some(value.ty)
            }
            PrefixItem::Group(expr, _) => self
                .following_argument(&expr.items, &[], 0)
                .filter(|arg| arg.len == expr.items.len())
                .and_then(|arg| arg.ty),
            PrefixItem::Literal(Literal::Char(_), _)
            | PrefixItem::Symbol(Symbol::Ident(_, _, true))
            | PrefixItem::Tuple(..)
            | PrefixItem::Block(..)
            | PrefixItem::Match(..)
            | PrefixItem::Intrinsic(..) => None,
            _ => return None,
        };
        Some(Argument { ty, len: 1 })
    }

    fn accepts_function_argument(&self, signatures: &[CallSignature<'_>], pos: usize) -> bool {
        signatures.iter().any(|signature| {
            let ty = match signature {
                CallSignature::Declared(binding, _) => binding.ty,
                CallSignature::Value(ty) => *ty,
            };
            let TypeKind::Function { params, .. } = self.ctx.get_ref(self.ctx.resolve_id(ty))
            else {
                return false;
            };
            params.get(pos).is_some_and(|&ty| {
                matches!(
                    self.ctx.get_ref(self.ctx.resolve_id(ty)),
                    TypeKind::Function { .. }
                )
            })
        })
    }
}
