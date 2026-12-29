//! 同じ前置式の中で位置が定まる引数から型を集める。
//! ここでは値や関数を評価せず、副作用や所有権の検査は通常の呼び出しに任せる。

use alloc::vec::Vec;
use core::ops::Range;

use crate::ast::{Block, Literal, PrefixItem, Stmt, Symbol};
use crate::integer_literal::parse_i64_literal;
use crate::types::{TypeId, TypeKind};

use super::{Binding, BindingKind, BlockChecker, CallSignature, ProjectedArgument};
use crate::typecheck::hir_finalize::type_contains_unbound_var_outside;
use crate::typecheck::integer::LiteralArgument;
use crate::typecheck::type_expr::{type_from_expr, undeclared_type_name};
use crate::typecheck::type_expectation::TypeExpectation;
use crate::typecheck::StackEntry;

/// 位置が分かっても、文字リテラルのように型が文脈に依存する引数がある。
pub(super) struct Argument {
    pub(super) ty: Option<TypeId>,
    pub(super) len: usize,
}

/// 未完了の外側の呼び出しと、現在の呼び出しに残る引数の数。
struct Tail<'a> {
    outer: &'a [StackEntry],
    base: usize,
    slots: usize,
}

/// 後続引数に含まれる呼び出し。各引数の式全体を読み終えた時点で次の位置へ進む。
struct PendingCall {
    span: crate::span::Span,
    candidates: Vec<Binding>,
    arity: usize,
    next: usize,
    known: Vec<(usize, TypeId)>,
    literals: Vec<LiteralArgument>,
    annotation: Option<TypeId>,
}

/// 直接の引数と単独の式を返すブロックでは同じ字面の制約を使う。
/// 不正な字面の診断は、そのリテラルを実際に型検査する位置で行う。
fn literal_argument(mut item: &PrefixItem, index: usize) -> Option<LiteralArgument> {
    while let PrefixItem::Block(block, _) = item {
        let [Stmt::Expr(expr)] = block.items.as_slice() else {
            return None;
        };
        let [inner] = expr.items.as_slice() else {
            return None;
        };
        item = inner;
    }
    match item {
        PrefixItem::Literal(Literal::Int(text), span) => {
            Some(LiteralArgument::integer(index, parse_i64_literal(text).ok()?, *span))
        }
        PrefixItem::Literal(Literal::Char(value), _) => {
            Some(LiteralArgument::character(index, i32::try_from(*value).ok()?))
        }
        _ => None,
    }
}

impl BlockChecker<'_> {
    /// 連続する注釈は一つの式に属する。仮の先読みでは確定した型だけを伝え、
    /// 型ラベルは実際にその式を検査する位置で宣言する。
    pub(super) fn leading_ascriptions(
        &mut self,
        items: &[PrefixItem],
    ) -> Option<(usize, Option<TypeId>)> {
        let mut annotation = None;
        let mut cursor = 0;
        while let Some(PrefixItem::TypeAnnotation(ty, _)) = items.get(cursor) {
            cursor += 1;
            let mark = self.labels.mark();
            let ty = type_from_expr(self.ctx, self.labels, ty);
            self.labels.restore(mark);
            if !type_contains_unbound_var_outside(self.ctx, ty, &[])
                && undeclared_type_name(self.ctx, ty).is_none()
            {
                if annotation.is_some_and(|other| !self.ctx.same_type(ty, other)) {
                    return None;
                }
                annotation = Some(ty);
            }
        }
        Some((cursor, annotation))
    }

    /// 入れ子の式に対し、既に課された制約を求める。
    /// 引数の終端が確定する場合は、後続の引数も型推論に用いる。
    pub(in crate::typecheck) fn nested_expression_expectation(
        &mut self,
        stack: &[StackEntry],
        base: usize,
        expected: Option<TypeExpectation>,
        items: &[PrefixItem],
    ) -> Option<TypeId> {
        if let Some(e) = expected.filter(|e| e.base_depth() == stack.len()) {
            return Some(e.target());
        }
        if let Some(pos) = self.pending_consumer(stack, stack.len(), base) {
            let entry = &stack[pos];
            let index = stack.len() - pos - 1;
            if entry.assign.is_none() && items.len() > 1 {
                // 現在のブロックは構文上の一項である。後続引数の開始位置を
                // 求めるために、これから検査する本体を再度走査する必要はない。
                let after = match items.first() {
                    Some(PrefixItem::Block(..)) => Some(&items[1..]),
                    _ => self
                        .following_argument(
                            items, &entry.call_signatures(), index,
                            Some(Tail { outer: stack, base, slots: 0 }), false,
                        )
                        .map(|(arg, _)| &items[arg.len..]),
                };
                if let Some(ty) = after.and_then(|following| {
                    self.following_argument_expectation(
                        stack, stack.len(), base, expected, following,
                        literal_argument(&items[0], index),
                    )
                }) {
                    return Some(ty);
                }
            }
        }
        self.infer_expected_from_outer_consumer(stack, stack.len(), base, expected)
    }

    /// 式の区切りが不明なら、そこまでに得た情報だけを使う。
    pub(super) fn collect_argument_types(
        &mut self,
        items: &mut &[PrefixItem],
        positions: Range<usize>,
        signatures: &[CallSignature<'_>],
        known: &mut Vec<(usize, TypeId)>,
        literals: &mut Vec<LiteralArgument>,
        outer: Option<(&[StackEntry], usize)>,
    ) -> Option<usize> {
        let mut next = positions.start;
        let end = positions.end;
        let mut prior_character = literals.iter().any(|arg| arg.character.is_some());
        for pos in positions {
            if items.is_empty() {
                break;
            }
            let tail = outer.map(|(outer, base)| Tail { outer, base, slots: end - pos - 1 });
            let (arg, literal) = self.following_argument(items, signatures, pos, tail, prior_character)?;
            if let Some(ty) = arg.ty {
                known.push((pos, ty));
            } else if let Some(mut literal) = literal {
                literal.index = pos;
                prior_character |= literal.character.is_some();
                literals.push(literal);
            }
            *items = &items[arg.len..];
            next = pos + 1;
        }
        Some(next)
    }

    /// 現在の引数に続く式を、外側の呼び出しに残す個数も含めて数える。
    fn following_slots(
        &mut self,
        tail: Option<Tail<'_>>,
        signatures: &[CallSignature<'_>],
        pos: usize,
    ) -> Option<usize> {
        let Some(Tail { outer, base, mut slots }) = tail else {
            // パイプの右辺では、左辺が第一引数を既に供給している。
            let mut common = None;
            for signature in signatures {
                let ty = match signature {
                    CallSignature::Declared(binding, _) => binding.ty,
                    CallSignature::Value(ty) => *ty,
                };
                let TypeKind::Function { params, .. } = self.ctx.get_ref(self.ctx.resolve_id(ty))
                else {
                    return None;
                };
                if common.is_some_and(|arity| arity != params.len()) {
                    return None;
                }
                common = Some(params.len());
            }
            return common?.checked_sub(pos + 1);
        };
        let mut end = outer.len();
        while let Some(index) = self.pending_consumer(outer, end, base) {
            let entry = &outer[index];
            let TypeKind::Function { params, .. } = self.ctx.get_ref(self.ctx.resolve_id(entry.ty))
            else {
                return None;
            };
            if entry.call_candidates().iter().any(
                |b| !matches!(b.kind, BindingKind::Func { arity, .. } if arity == params.len()),
            ) {
                return None;
            }
            slots += params.len().checked_sub(end - index)?;
            end = index;
        }
        Some(slots)
    }

    fn following_argument(
        &mut self,
        items: &[PrefixItem],
        signatures: &[CallSignature<'_>],
        pos: usize,
        tail: Option<Tail<'_>>,
        prior_character: bool,
    ) -> Option<(Argument, Option<LiteralArgument>)> {
        let mut pending = Vec::<PendingCall>::new();
        let mut cursor = 0;
        loop {
            let (count, annotation) = self.leading_ascriptions(&items[cursor..])?;
            cursor += count;
            let item = items.get(cursor)?;
            cursor += 1;
            let (mut ty, mut literal) = if let Some((atom, literal)) = self.atom_type(item) {
                if let PrefixItem::Symbol(Symbol::Ident(id, _, false)) = item {
                    if items.get(cursor).is_some_and(|it| !matches!(it, PrefixItem::Pipe(_)))
                        && self.lookup_unqualified_callable_any(id).is_some()
                    {
                        let slots = self.following_slots(tail, signatures, pos)?;
                        return self.following_named_operand(items, slots).map(|arg| (arg, None));
                    }
                }
                (annotation.or(atom), literal.filter(|_| annotation.is_none()))
            } else {
                let PrefixItem::Symbol(Symbol::Ident(id, type_args, false)) = item else {
                    return None;
                };
                // 関数値を渡せる位置では、識別子だけから式の長さを決められない。
                let accepts_function = match pending.last() {
                    Some(parent) => parent
                        .candidates
                        .iter()
                        .any(|binding| self.accepts_function_argument(binding.ty, parent.next)),
                    None => signatures.iter().any(|signature| {
                        let ty = match signature {
                            CallSignature::Declared(binding, _) => binding.ty,
                            CallSignature::Value(ty) => *ty,
                        };
                        self.accepts_function_argument(ty, pos)
                    }),
                };
                if !type_args.is_empty() || accepts_function {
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
                    // 先頭候補の引数が不足していても、別の候補で式が完結し得る。
                    // 内側で個数が分かれる場合も、現在の実引数全体の終端を求める。
                    let slots = self.following_slots(tail, signatures, pos)?;
                    return self.following_named_operand(items, slots).map(|arg| (arg, None));
                }
                if arity > items.len() - cursor {
                    return None;
                }
                let call = PendingCall {
                    span: id.span,
                    candidates: lookup.bindings,
                    arity,
                    next: 0,
                    known: Vec::new(),
                    literals: Vec::new(),
                    annotation,
                };
                if arity != 0 {
                    pending.push(call);
                    continue;
                }
                self.completed_call_type(&call, prior_character)?
            };
            // 引数なしの関数を含め、式が完結した分だけ外側の呼び出しへ戻る。
            loop {
                let Some(parent) = pending.last_mut() else {
                    return Some((Argument { ty, len: cursor }, literal));
                };
                if let Some(ty) = ty {
                    parent.known.push((parent.next, ty));
                } else if let Some(mut literal) = literal.take() {
                    literal.index = parent.next;
                    parent.literals.push(literal);
                }
                parent.next += 1;
                if parent.next < parent.arity {
                    break;
                }
                (ty, literal) = self.completed_call_type(&pending.pop()?, prior_character)?;
            }
        }
    }

    /// 戻り値が関数なら、さらに引数を消費する可能性がある。
    fn completed_call_type(
        &mut self,
        call: &PendingCall,
        prior_character: bool,
    ) -> Option<(Option<TypeId>, Option<LiteralArgument>)> {
        let candidates = call
            .candidates
            .iter()
            .map(|binding| CallSignature::Declared(binding, &[]))
            .collect::<Vec<_>>();
        if call.annotation.is_none() {
            if let Some(literal) = self.forwarded_argument(
                &candidates, &call.known, &call.literals, Some(call.arity),
            ).literal {
                return Some((None, Some(literal)));
            }
        }
        let ty = self.project_call_type(
            &candidates, None, None, call.annotation, &call.known, &call.literals, Some(call.arity),
        );
        let ty = call.annotation.or(ty);
        // 先行する文字と後続の呼び出しが型変数を共有する場合に備え、
        // 共通の結果型を持たない候補も、具体型が既知の間は個別に保持する。
        if prior_character && ty.is_none() && candidates.len() > 1
            && call.known.len() + call.literals.len() == call.arity
        {
            let mut types = Vec::new();
            for &signature in &candidates {
                let Some((params, result)) = self.projected_signature(
                    signature, None, None, &call.known, Some(call.arity),
                ) else {
                    continue;
                };
                let result = self.ctx.resolve_id(result);
                if type_contains_unbound_var_outside(self.ctx, result, &[])
                    || matches!(self.ctx.get_ref(result), TypeKind::Function { .. })
                {
                    return Some((None, None));
                }
                if self.literal_arguments_fit(&call.literals, &params)
                    && !types.iter().any(|&ty| self.ctx.same_type(ty, result))
                {
                    types.push(result);
                }
            }
            if !types.is_empty() {
                return Some((None, Some(LiteralArgument::results(call.span, types))));
            }
        }
        if ty.is_some_and(|ty| {
            matches!(
                self.ctx.get_ref(self.ctx.resolve_id(ty)),
                TypeKind::Function { .. }
            )
        }) {
            return None;
        }
        Some((ty, None))
    }

    /// 一つの引数で式が完結するとき、確定した型または字面の表現範囲を伝える。
    /// パイプや追加の引数が残るとき、先頭の式だけの型は式全体の型を表さない。
    pub(super) fn expression_argument(&mut self, items: &[PrefixItem]) -> ProjectedArgument {
        self.following_argument(
            items, &[], 0, Some(Tail { outer: &[], base: 0, slots: 0 }), false,
        )
        .filter(|(arg, _)| arg.len == items.len())
        .map(|(arg, literal)| ProjectedArgument { ty: arg.ty, literal })
        .unwrap_or_default()
    }

    /// 後続のブロックが単独の式を返す場合は、通常の引数と同じ規則で結果型を求める。
    /// 局所宣言や条件付きの文を含む本体の名前解決は、そのスコープの検査時に行う。
    fn block_argument_type(&mut self, block: &Block) -> (Option<TypeId>, Option<LiteralArgument>) {
        let expr = match block.items.as_slice() {
            [Stmt::ExprSemi(..)] => return (Some(self.ctx.unit()), None),
            [Stmt::Expr(expr)] => expr,
            _ => return (None, None),
        };
        let argument = self.expression_argument(&expr.items);
        (argument.ty, argument.literal)
    }

    pub(super) fn argument_atom(&mut self, item: &PrefixItem) -> Option<Argument> {
        self.atom_type(item).map(|(ty, _)| Argument { ty, len: 1 })
    }

    fn atom_type(&mut self, item: &PrefixItem) -> Option<(Option<TypeId>, Option<LiteralArgument>)> {
        let ty = match item {
            PrefixItem::Literal(Literal::Int(_) | Literal::Char(_), _) => {
                return Some((None, literal_argument(item, 0)));
            }
            PrefixItem::Literal(Literal::Float(_), _) => Some(self.ctx.f32()),
            PrefixItem::Literal(Literal::Bool(_), _) => Some(self.ctx.bool()),
            PrefixItem::Literal(Literal::Str(_), _) => Some(self.ctx.str()),
            PrefixItem::Literal(Literal::Unit, _) => Some(self.ctx.unit()),
            PrefixItem::Block(block, _) => return Some(self.block_argument_type(block)),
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
            PrefixItem::Symbol(Symbol::Ident(_, _, true))
            | PrefixItem::Tuple(..)
            | PrefixItem::Match(..)
            | PrefixItem::Intrinsic(..) => None,
            _ => return None,
        };
        Some((ty, None))
    }

    fn accepts_function_argument(&self, ty: TypeId, pos: usize) -> bool {
        let TypeKind::Function { params, .. } = self.ctx.get_ref(self.ctx.resolve_id(ty)) else {
            return false;
        };
        params.get(pos).is_some_and(|&ty| {
            matches!(
                self.ctx.get_ref(self.ctx.resolve_id(ty)),
                TypeKind::Function { .. }
            )
        })
    }
}
