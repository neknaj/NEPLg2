//! 関数型の各引数の直前に、関数の返却が必要かを解く。
//! 宣言自身の仮引数の個数は確定している。関数型の仮引数と注釈では、
//! 明示的な返却境界だけを伝播し、残りを同時に受け取る引数として扱う。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::ast::{Effect, TypeExpr};
use crate::span::Span;

use super::super::driver_span::span_key;

type Key = (u32, u32, u32);

#[derive(Debug, Clone, Default)]
pub(in crate::typecheck) struct Boundaries(BTreeSet<Key>);

impl Boundaries {
    pub(in crate::typecheck) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn outside(&self, file: u32) -> impl Iterator<Item = Key> + '_ {
        self.0.iter().copied().filter(move |key| key.0 != file)
    }

    pub(in crate::typecheck) fn before(&self, param: &TypeExpr) -> bool {
        self.0.contains(&span_key(param.span()))
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Constraints {
    returned: Boundaries,
    linked: BTreeMap<Key, Vec<Key>>,
}

#[derive(Clone, Copy)]
enum Boundary {
    Argument,
    Return,
    Open(Key),
}

#[derive(Clone, Copy)]
pub(super) struct Function<'a> {
    params: &'a [TypeExpr],
    returned: &'a [TypeExpr],
    result: &'a TypeExpr,
    effect: Effect,
    declared: bool,
}

impl<'a> Function<'a> {
    pub(super) fn declared(ty: &'a TypeExpr) -> Option<Self> {
        Self::new(ty, true)
    }

    pub(super) fn inferred(ty: &'a TypeExpr) -> Option<Self> {
        Self::new(ty, false)
    }

    fn new(ty: &'a TypeExpr, declared: bool) -> Option<Self> {
        let TypeExpr::Function { params, effect, result } = ty.as_unspanned() else {
            return None;
        };
        // 引数なしの関数と effect の切替位置は構文から既に確定している。
        let returned = match result.as_unspanned() {
            TypeExpr::Function { params: inner, effect: next, .. }
                if !params.is_empty() && next == effect => inner.as_slice(),
            _ => &[],
        };
        Some(Self { params, returned, result, effect: *effect, declared })
    }

    pub(super) fn has_parameters(self) -> bool {
        !self.params.is_empty()
    }

    pub(super) fn arity(self) -> usize {
        self.params.len()
    }

    pub(super) fn result_function(self) -> Option<Self> {
        Self::inferred(self.result)
    }

    pub(super) fn returns_function(self) -> bool {
        !self.returned.is_empty()
            || self.result_function().is_some_and(|result| result.width() > 1)
    }

    /// 同名の候補すべてが同じ個数の仮引数と返却位置を持つ場合に限り、
    /// その形を利用する。未確定の境界に特定候補の位置を流用しない。
    pub(super) fn same_fixed_shape(self, other: Self) -> bool {
        let same_type = |a, b| match (Self::inferred(a), Self::inferred(b)) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                a.width() <= 1 && a.width() == b.width() && a.effect == b.effect
            }
            _ => false,
        };
        self.effect == other.effect
            && self.params.len() == other.params.len()
            && self.returned.len() == other.returned.len()
            && same_type(self.result, other.result)
            && (0..self.width()).all(|i| same_type(self.parameter(i), other.parameter(i)))
    }

    pub(super) fn needs_boundaries(self) -> bool {
        self.returns_function()
            || self.params.iter().any(|param| {
                Self::inferred(param).is_some_and(|callback| callback.width() > 1)
            })
    }

    pub(super) fn width(self) -> usize {
        self.params.len() + self.returned.len()
    }

    pub(super) fn parameter(self, index: usize) -> &'a TypeExpr {
        if index < self.params.len() {
            &self.params[index]
        } else {
            &self.returned[index - self.params.len()]
        }
    }

    fn boundary(self, index: usize) -> Boundary {
        if index == self.params.len() {
            return Boundary::Return;
        }
        if self.declared && index < self.params.len() {
            return Boundary::Argument;
        }
        let span = self.parameter(index).span();
        if span == Span::dummy() {
            Boundary::Argument
        } else {
            Boundary::Open(span_key(span))
        }
    }
}

impl Constraints {
    fn connect(&mut self, left: Boundary, right: Boundary) {
        match (left, right) {
            (Boundary::Open(key), Boundary::Return) | (Boundary::Return, Boundary::Open(key)) => {
                self.returned.0.insert(key);
            }
            (Boundary::Open(a), Boundary::Open(b)) if a != b => {
                self.linked.entry(a).or_default().push(b);
                self.linked.entry(b).or_default().push(a);
            }
            // 引数の個数が確定した関数を部分適用しない。適合性は型検査で判定する。
            _ => {}
        }
    }

    /// 関数そのものを渡すときは対応する境界を共有する。適用結果が必要な
    /// ときは、残る型列の直前に返却を要求する。型の同一性は変更しない。
    pub(super) fn align(
        &mut self,
        source: Function<'_>,
        expected: Function<'_>,
        reference: bool,
    ) -> Option<usize> {
        if source.effect != expected.effect || expected.width() == 0 {
            return None;
        }
        let consumed = source.width().checked_sub(expected.width())?;
        if consumed != 0 {
            if reference || matches!(source.boundary(consumed), Boundary::Argument) {
                return None;
            }
            self.connect(source.boundary(consumed), Boundary::Return);
        }
        for index in 1..expected.width() {
            self.connect(source.boundary(consumed + index), expected.boundary(index));
        }
        Some(consumed)
    }

    /// 右辺全体が仮引数への呼び出しで終わる場合、その位置で返す
    /// 関数型を同じ構文木上の引数列から取り出す。個数が確定した宣言は分割しない。
    pub(super) fn bound_result<'a>(
        &mut self,
        source: Function<'a>,
        remaining: usize,
    ) -> Option<Function<'a>> {
        let consumed = source.arity().checked_sub(remaining)?;
        if consumed == 0 || remaining == 0 {
            return None;
        }
        let cut = source.boundary(consumed);
        if !matches!(cut, Boundary::Open(_)) {
            return None;
        }
        self.connect(cut, Boundary::Return);
        Some(Function { params: &source.params[consumed..], ..source })
    }

    pub(super) fn finish(mut self) -> Boundaries {
        let mut pending: Vec<_> = self.returned.0.iter().copied().collect();
        while let Some(key) = pending.pop() {
            if let Some(neighbors) = self.linked.remove(&key) {
                for neighbor in neighbors {
                    if self.returned.0.insert(neighbor) {
                        pending.push(neighbor);
                    }
                }
            }
        }
        self.returned
    }
}
