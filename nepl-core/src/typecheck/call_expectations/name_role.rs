//! 同名の値と関数、または引数の個数が異なる候補について、前置式の区切りを求める。
//! 未充足の引数の個数で決まらない場合は、部分式の終端と型を照合する。

mod chart;

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use super::argument_shape::Argument;
use super::{
    earlier_argument_types, Binding, BindingKind, BlockChecker, CallSignature, NameRole, PrefixItem,
    StackEntry, Symbol, TypeExpectation, TypeId, TypeKind,
};
use crate::typecheck::type_expr::type_from_expr;

/// 型が不明な値と、与えられた型を返す呼び出しを区別する。
enum Form {
    Value(Option<TypeId>),
    Declared(Binding),
    Indirect(TypeId),
}

struct Term {
    forms: Vec<Form>,
    explicit: Vec<TypeId>,
    expected: Option<TypeId>,
    supplied: usize,
    known: Vec<(usize, TypeId)>,
    end: usize,
}

impl Form {
    fn signature<'a>(&'a self, explicit: &'a [TypeId]) -> Option<CallSignature<'a>> {
        match self {
            Self::Value(_) => None,
            Self::Declared(binding) => Some(CallSignature::Declared(binding, explicit)),
            Self::Indirect(ty) => Some(CallSignature::Value(*ty)),
        }
    }
}

impl BlockChecker<'_> {
    /// 先行する引数を保持し、未完了の各呼び出しを一つの項にする。
    /// 外側と内側の候補の組をこの段階で列挙する必要はない。
    fn pending_terms(
        &mut self,
        stack: &[StackEntry],
        base: usize,
        expected: Option<TypeExpectation>,
    ) -> Vec<Term> {
        let mut terms = Vec::new();
        let mut end = stack.len();
        while let Some(pos) = self.pending_consumer(stack, end, base) {
            let entry = &stack[pos];
            let previous = &stack[pos + 1..end];
            let forms = entry.call_signatures().into_iter().map(|s| match s {
                CallSignature::Declared(b, _) => Form::Declared(b.clone()),
                CallSignature::Value(ty) => Form::Indirect(ty),
            }).collect();
            terms.push(Term {
                forms,
                explicit: entry.type_args.clone(),
                expected: expected.filter(|e| e.base_depth() == pos).map(|e| e.target()),
                supplied: previous.len(),
                known: earlier_argument_types(previous).collect(),
                end: 0,
            });
            end = pos;
        }
        terms.reverse();
        terms
    }

    fn term_arities(&self, term: &Term) -> BTreeSet<usize> {
        term.forms.iter().filter_map(|form| {
            let arity = match form {
                Form::Value(_) => 0,
                Form::Declared(binding) => match binding.kind {
                    BindingKind::Func { arity, .. } => arity,
                    _ => return None,
                },
                Form::Indirect(ty) => match self.ctx.get_ref(self.ctx.resolve_id(*ty)) {
                    TypeKind::Function { params, .. } => params.len(),
                    _ => return None,
                },
            };
            let remaining = arity.checked_sub(term.supplied)?;
            (term.end != 0 || remaining != 0).then_some(remaining)
        }).collect()
    }

    /// 関数値を取る位置については、呼び出しのほかに自動適用を抑止した形も検討する。
    fn expects_callable_operand(&self, term: &Term) -> bool {
        let function = |ty| matches!(self.ctx.get_ref(self.ctx.resolve_id(ty)), TypeKind::Function { .. });
        term.expected.is_some_and(function) || term.forms.iter().any(|form| {
            let ty = match form {
                Form::Declared(b) => b.ty,
                Form::Indirect(ty) => *ty,
                Form::Value(_) => return false,
            };
            matches!(self.ctx.get_ref(self.ctx.resolve_id(ty)), TypeKind::Function { params, .. }
                if params.iter().skip(term.supplied).copied().any(function))
        })
    }

    /// 一つのパイプ区間を読み、定義は名前ごとに一度だけ検索する。
    fn append_terms(
        &mut self,
        terms: &mut Vec<Term>,
        items: &[PrefixItem],
        direct: Option<TypeId>,
    ) -> Option<()> {
        let end = items.iter().position(|it| matches!(it, PrefixItem::Pipe(_))).unwrap_or(items.len());
        let mut accepts_callable = terms.iter().any(|term| self.expects_callable_operand(term));
        let mut index = 0;
        while index < end {
            let first = index == 0;
            let (count, annotation) = self.leading_ascriptions(&items[index..end])?;
            index += count;
            let item = items.get(index).filter(|_| index < end)?;
            index += 1;
            let mut term = Term {
                forms: Vec::new(),
                explicit: Vec::new(),
                expected: annotation.or(if first { direct } else { None }),
                supplied: 0,
                known: Vec::new(),
                end: index,
            };
            accepts_callable |= self.expects_callable_operand(&term);
            match item {
                PrefixItem::Symbol(Symbol::Ident(id, args, forced)) => {
                    let value = self.lookup_unqualified_value_for_read(id, true).map(|b| b.ty);
                    let function = value.is_some_and(|ty| {
                        matches!(self.ctx.get_ref(self.ctx.resolve_id(ty)), TypeKind::Function { .. })
                    });
                    if let Some(ty) = value {
                        if !function || *forced || accepts_callable {
                            term.forms.push(Form::Value(Some(ty)));
                        }
                        if function && !forced {
                            term.forms.push(Form::Indirect(ty));
                        }
                    }
                    if value.is_none() || (!forced && !function) {
                        let mark = self.labels.mark();
                        term.explicit = args.iter()
                            .map(|arg| type_from_expr(self.ctx, self.labels, arg))
                            .collect();
                        self.labels.restore(mark);
                        let lookup = self.lookup_callable_apply_bindings(&id.name, false, id.span);
                        for binding in lookup.bindings {
                            if *forced || accepts_callable {
                                term.forms.push(Form::Value(Some(binding.ty)));
                            }
                            if !forced && !(value.is_some()
                                && matches!(binding.kind, BindingKind::Func { arity: 0, .. }))
                            {
                                term.forms.push(Form::Declared(binding));
                            }
                        }
                    }
                }
                PrefixItem::Symbol(symbol) => {
                    term.forms.push(Form::Indirect(self.prefix_operator_type(symbol)?));
                }
                _ => term.forms.push(Form::Value(self.argument_atom(item)?.ty)),
            }
            if term.forms.is_empty() {
                return None;
            }
            accepts_callable |= self.expects_callable_operand(&term);
            terms.push(term);
        }
        Some(())
    }

    /// 必要な引数を一つ消費し、現在の項の引数を加える。保持する整数の個数は
    /// 残りの項数以下であり、同じ個数に至る宣言の組合せには依存しない。
    fn arity_allows(&self, terms: &[Term], at: usize, role: NameRole) -> bool {
        let mut pending = BTreeSet::from([1usize]);
        for (i, term) in terms.iter().enumerate() {
            let remaining = terms.len() - i - 1;
            let arities = self.term_arities(term);
            let mut next = BTreeSet::new();
            for n in pending {
                for &arity in &arities {
                    if i == at && (arity == 0) != (role == NameRole::Value) {
                        continue;
                    }
                    let needed = n - 1 + arity;
                    if needed <= remaining && (needed != 0 || remaining == 0) {
                        next.insert(needed);
                    }
                }
            }
            if next.is_empty() {
                return false;
            }
            pending = next;
        }
        pending.contains(&0)
    }

    /// 仮の照合で生じた型変数と束縛を本検査に残さない。
    pub(in crate::typecheck) fn nested_name_role(
        &mut self,
        stack: &[StackEntry],
        base: usize,
        expected: Option<TypeExpectation>,
        items: &[PrefixItem],
    ) -> NameRole {
        let mark = self.ctx.checkpoint();
        let mut terms = self.pending_terms(stack, base, expected);
        let at = terms.len();
        let direct = expected.filter(|e| e.base_depth() == stack.len()).map(|e| e.target());
        let result = if self.append_terms(&mut terms, items, direct).is_none() {
            NameRole::Value
        } else if !self.arity_allows(&terms, at, NameRole::Call) {
            NameRole::Value
        } else if !self.arity_allows(&terms, at, NameRole::Value) {
            NameRole::Call
        } else {
            self.typed_role(&terms, at)
        };
        self.ctx.rollback(mark);
        result
    }

    /// 簡約直前の呼び出しを一つの項にまとめる。先行する実引数と型引数を
    /// 受理する宣言だけを使う。検査前のブロックなどは結果型が未定の一項とする。
    fn pending_operand(&mut self, inner: &[StackEntry]) -> Option<Term> {
        let mut forms = Vec::new();
        if let Some((entry, args)) = inner.split_first() {
            let known = earlier_argument_types(args).collect::<Vec<_>>();
            for signature in entry.call_signatures() {
                let Some((_, ty)) =
                    self.projected_signature(signature, None, None, &known, Some(args.len()))
                else {
                    continue;
                };
                let ty = self.ctx.resolve_id(ty);
                // 戻り値に後続の引数を適用する可能性がある。
                if matches!(self.ctx.get_ref(ty), TypeKind::Function { .. }) {
                    return None;
                }
                forms.push(Form::Value(Some(ty)));
            }
            if forms.is_empty() {
                return None;
            }
        } else {
            forms.push(Form::Value(None));
        }
        Some(Term {
            forms,
            explicit: Vec::new(),
            expected: None,
            supplied: 0,
            known: Vec::new(),
            end: 1,
        })
    }

    /// 各候補が後続のどの式まで受け取るかは外側の呼び出しにも依存する。
    /// パイプの手前までをちょうど消費する解の間で、直近の仮引数型を照合する。
    pub(super) fn pending_argument_type(
        &mut self,
        stack: &[StackEntry],
        inner_pos: usize,
        base: usize,
        expected: Option<TypeExpectation>,
        following: &[PrefixItem],
    ) -> Option<TypeId> {
        let mark = self.ctx.checkpoint();
        let result = (|| {
            let mut terms = self.pending_terms(&stack[..inner_pos], base, expected);
            let consumer = terms.len().checked_sub(1)?;
            terms.push(self.pending_operand(&stack[inner_pos..])?);
            self.append_terms(&mut terms, following, None)?;
            self.typed_parameter(&terms, consumer)
        })();
        if result.is_some() {
            self.ctx.commit(mark);
        } else {
            self.ctx.rollback(mark);
        }
        result
    }

    /// 後続引数の先読みでも、同名の変数を一語の値と仮定せず、残る全引数との整合性を調べる。
    pub(super) fn following_named_operand(
        &mut self,
        items: &[PrefixItem],
        remaining: usize,
    ) -> Option<Argument> {
        let mark = self.ctx.checkpoint();
        let mut terms = Vec::new();
        let result = self.append_terms(&mut terms, items, None)
            .and_then(|_| self.typed_operand(&terms, remaining));
        if result.as_ref().is_some_and(|arg| arg.ty.is_some()) {
            self.ctx.commit(mark);
        } else {
            self.ctx.rollback(mark);
        }
        result
    }
}
