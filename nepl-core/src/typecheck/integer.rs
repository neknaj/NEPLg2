//! 整数の字面と整数型の値を分ける。候補の照合では型と表現範囲だけを調べ、
//! 確定した一つの候補についてのみ定数または通常の関数呼び出しを生成する。

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{Effect, Ident};
use crate::backend_scalar_type::BackendScalarType;
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::HirExprKind;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::call_expectations::CallSignature;
use super::diagnostics::type_error;
use super::env::{Binding, BindingKind};
use super::model::EntryOrigin;
use super::syntax_helpers::{checked_integer, checked_integer_i64};
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, StackEntry};

const CONSTRUCTOR: &str = "from_integer_literal";

/// 文脈から型を確定できないときは、字面を保持できる既定の整数型を優先する。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum IntegerPreference {
    Other,
    Builtin,
    Default,
}

/// 型の確定前に調べられる字面の制約。総称関数が同じ型変数で複数の
/// 引数を結び付ける場合、整数の必要幅と文字の上限を独立に保持する。
#[derive(Clone)]
pub(super) struct LiteralArgument {
    pub(super) index: usize,
    integer: Option<(i64, Span)>,
    pub(super) character: Option<i32>,
    pub(super) checks: Vec<Rc<LiteralCheck>>,
}

/// 字面の型が決まるまで保留した制約。総称関数の境界と、後続の
/// 呼び出しから受け取れる結果型を、各候補の具体型で再検査する。
pub(super) enum LiteralCheck {
    Bounds { declaration: Binding, explicit: Vec<TypeId>, known: Vec<(usize, TypeId)> },
    Results { span: Span, types: Vec<TypeId> },
}

impl LiteralArgument {
    pub(super) fn integer(index: usize, value: i64, span: Span) -> Self {
        Self { index, integer: Some((value, span)), character: None, checks: Vec::new() }
    }

    pub(super) fn character(index: usize, value: i32) -> Self {
        Self { index, integer: None, character: Some(value), checks: Vec::new() }
    }

    pub(super) fn results(span: Span, types: Vec<TypeId>) -> Self {
        let check = LiteralCheck::Results { span, types };
        Self { index: 0, integer: None, character: None, checks: vec![Rc::new(check)] }
    }

    pub(super) fn result_span(&self) -> Option<Span> {
        self.checks.iter().find_map(|check| match check.as_ref() {
            LiteralCheck::Results { span, .. } => Some(*span),
            LiteralCheck::Bounds { .. } => None,
        })
    }

    pub(super) fn combine(&mut self, other: &Self) {
        let width = |value: i64| (i32::try_from(value).is_err(), u8::try_from(value).is_err());
        if let Some((value, _)) = other.integer {
            if self.integer.is_none_or(|(old, _)| width(old) <= width(value)) {
                self.integer = other.integer;
            }
        }
        self.character = self.character.max(other.character);
        self.checks.extend(other.checks.iter().cloned());
    }
}

/// 仮引数を具体化した時点で、型が未確定の字面だけを既定型の選択に使う。
pub(super) fn integer_preference(
    ctx: &TypeCtx,
    args: &[StackEntry],
    params: &[TypeId],
) -> IntegerPreference {
    let mut found = false;
    let mut defaults = true;
    let mut builtin = true;
    for (arg, &param) in args.iter().zip(params) {
        if arg.integer_value().is_some() {
            found = true;
            defaults &= ctx.same_type(param, arg.ty);
            builtin &= IntegerRepr::of(ctx, param).is_some();
        }
    }
    if !found {
        return IntegerPreference::Other;
    }
    if defaults {
        IntegerPreference::Default
    } else if builtin {
        // 各リテラルの既定幅が異なる場合も、全てを表現できる整数の演算を優先する。
        IntegerPreference::Builtin
    } else {
        IntegerPreference::Other
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum IntegerRepr {
    I32,
    I64,
    U8,
}

impl IntegerRepr {
    pub(super) fn of(ctx: &TypeCtx, ty: TypeId) -> Option<Self> {
        match ctx.get_ref(ctx.resolve_id(ty)) {
            TypeKind::I32 => Some(Self::I32),
            TypeKind::U8 => Some(Self::U8),
            kind if BackendScalarType::from_type_kind(kind) == Some(BackendScalarType::I64) => {
                Some(Self::I64)
            }
            _ => None,
        }
    }

    fn bounds(self) -> (i64, i64) {
        match self {
            Self::I32 => (i32::MIN.into(), i32::MAX.into()),
            Self::I64 => (i64::MIN, i64::MAX),
            Self::U8 => (u8::MIN.into(), u8::MAX.into()),
        }
    }

    fn fits(self, value: i64) -> bool {
        let (min, max) = self.bounds();
        (min..=max).contains(&value)
    }

    fn constant(self, value: i64) -> HirExprKind {
        match self {
            Self::I64 => HirExprKind::LiteralI64(value),
            _ => HirExprKind::LiteralI32(value as i32),
        }
    }

    fn range_error(self, span: Span) -> Diagnostic {
        let (min, max) = self.bounds();
        let ty = match self {
            Self::U8 => "u8",
            Self::I32 => "i32",
            Self::I64 => "i64",
        };
        type_error(
            TypeDiagnosticCode::LiteralIntInvalid,
            alloc::format!("integer literal is outside the range of `{ty}`"),
            span,
        )
        .with_help(alloc::format!("use an integer from {min} through {max}"))
    }
}

impl StackEntry {
    pub(super) fn integer_value(&self) -> Option<i64> {
        if !matches!(self.origin, EntryOrigin::IntegerLiteral) {
            return None;
        }
        match self.expr.kind {
            HirExprKind::LiteralI32(n) => Some(i64::from(n)),
            HirExprKind::LiteralI64(n) => Some(n),
            _ => None,
        }
    }

    pub(super) fn is_contextual_literal(&self) -> bool {
        matches!(
            self.origin,
            EntryOrigin::CharLiteral | EntryOrigin::IntegerLiteral
        )
    }
}

/// 可視な純粋関数のうち、整数を一つ受け取って具体型を返す定義が対象となる。
/// 通常の型変換や戻り値が任意の型になる関数は暗黙に呼び出さない。
pub(super) fn constructor_signature(
    ctx: &TypeCtx,
    binding: &Binding,
) -> Option<(IntegerRepr, TypeId)> {
    if !matches!(
        &binding.kind,
        BindingKind::Func {
            effect: Effect::Pure,
            arity: 1,
            constructor: None,
            builtin: None,
            field_accessor: None,
            ..
        }
    ) {
        return None;
    }
    let TypeKind::Function {
        params,
        result,
        type_params,
        ..
    } = ctx.get_ref(ctx.resolve_id(binding.ty))
    else {
        return None;
    };
    if !type_params.is_empty() || params.len() != 1 {
        return None;
    }
    Some((IntegerRepr::of(ctx, params[0])?, *result))
}

impl BlockChecker<'_> {
    fn integer_constructors(&self, target: TypeId, span: Span) -> Vec<(&Binding, IntegerRepr)> {
        let kind = self.ctx.get_ref(self.ctx.resolve_id(target));
        if !matches!(
            kind,
            TypeKind::Struct { .. } | TypeKind::Enum { .. } | TypeKind::Apply { .. }
        ) {
            return Vec::new();
        }
        let id = Ident {
            name: CONSTRUCTOR.into(),
            span,
        };
        self.lookup_all_unqualified_callables(&id)
            .into_iter()
            .filter_map(|b| {
                let (repr, result) = constructor_signature(self.ctx, b)?;
                self.ctx.same_type(result, target).then_some((b, repr))
            })
            .collect()
    }

    pub(super) fn integer_atom(
        &mut self,
        text: &str,
        span: Span,
        expected: Option<TypeId>,
    ) -> (TypeId, HirExprKind) {
        let narrow =
            expected.is_some_and(|ty| IntegerRepr::of(self.ctx, ty) == Some(IntegerRepr::I32));
        let parsed = if narrow {
            checked_integer(text, span).map(i64::from)
        } else {
            checked_integer_i64(text, span)
        };
        let n = parsed.unwrap_or_else(|d| {
            self.diagnostics.push(d);
            0
        });
        if let Ok(v) = i32::try_from(n) {
            (self.ctx.i32(), HirExprKind::LiteralI32(v))
        } else {
            (
                BackendScalarType::I64.type_id(self.ctx),
                HirExprKind::LiteralI64(n),
            )
        }
    }

    /// 候補ごとに調べる。別の候補が値を保持できる間は範囲外の診断を保留する。
    pub(super) fn literal_context_type(
        &self,
        entry: &StackEntry,
        target: TypeId,
    ) -> Option<Result<TypeId, ()>> {
        let Some(n) = entry.integer_value() else {
            return self
                .char_literal_context_type(entry, target)
                .map(|r| r.map_err(|_| ()));
        };
        self.integer_context_type(n, entry.expr.span, target)
    }

    fn integer_context_type(
        &self,
        n: i64,
        span: Span,
        target: TypeId,
    ) -> Option<Result<TypeId, ()>> {
        let target = self.ctx.resolve_id(target);
        if let Some(repr) = IntegerRepr::of(self.ctx, target) {
            return Some(repr.fits(n).then_some(target).ok_or(()));
        }
        let sources = self.integer_constructors(target, span);
        (!sources.is_empty()).then(|| {
            sources
                .iter()
                .any(|(_, r)| r.fits(n))
                .then_some(target)
                .ok_or(())
        })
    }

    pub(super) fn literal_arguments_fit(
        &mut self,
        literals: &[LiteralArgument],
        params: &[TypeId],
    ) -> bool {
        literals.iter().all(|arg| {
            params.get(arg.index).is_some_and(|&target| {
                super::hir_finalize::type_contains_unbound_var_outside(self.ctx, target, &[])
                    || arg.integer.is_none_or(|(value, span)| {
                        matches!(self.integer_context_type(value, span, target), Some(Ok(_)))
                    })
                        && arg.character.is_none_or(|value| {
                            super::ascription::char_literal_limit(self.ctx, target)
                                .is_some_and(|limit| (0..=limit).contains(&value))
                        })
                        && arg.checks.iter().all(|check| match check.as_ref() {
                            LiteralCheck::Results { types, .. } => {
                                types.iter().any(|&ty| self.ctx.same_type(ty, target))
                            }
                            LiteralCheck::Bounds { declaration, explicit, known } => {
                                let mark = self.ctx.checkpoint();
                                let feasible = self.projected_signature(
                                    CallSignature::Declared(declaration, explicit),
                                    None, Some(target), known, None,
                                ).is_some();
                                self.ctx.rollback(mark);
                                feasible
                            }
                        })
            })
        })
    }

    fn integer_defaults(
        &mut self,
        integers: impl Iterator<Item = (usize, i64)>,
        params: &[TypeId],
    ) -> BTreeMap<TypeId, TypeId> {
        let mut defaults = BTreeMap::new();
        for (index, value) in integers {
            let var = self.ctx.resolve_id(params[index]);
            if !matches!(self.ctx.get_ref(var), TypeKind::Var(_)) || self.ctx.is_rigid_parameter(var) {
                continue;
            }
            if i32::try_from(value).is_ok() {
                defaults.entry(var).or_insert(self.ctx.i32());
            } else {
                defaults.insert(var, BackendScalarType::I64.type_id(self.ctx));
            }
        }
        defaults
    }

    /// 先頭の整数で型変数が決まる前に、他の実引数から決まる型と必要な幅を求める。
    /// 引数の評価順と診断順はそのまま保持し、既知の型が矛盾する場合の診断は
    /// 通常の引数検査に任せる。候補を棄却した場合は呼び出し側が具体化を破棄する。
    pub(super) fn constrain_literal_parameters(&mut self, args: &[StackEntry], params: &[TypeId]) {
        if args.len() < 2 || !args.iter().zip(params).any(|(arg, &param)| {
            arg.is_contextual_literal()
                && matches!(self.ctx.get_ref(self.ctx.resolve_id(param)), TypeKind::Var(_))
                && !self.ctx.is_rigid_parameter(self.ctx.resolve_id(param))
        }) {
            return;
        }
        let mark = self.ctx.checkpoint();
        for (arg, &param) in args.iter().zip(params) {
            if !arg.is_contextual_literal() && self.ctx.unify(param, arg.ty).is_err() {
                self.ctx.rollback(mark);
                return;
            }
        }
        let integers = args.iter().enumerate()
            .filter_map(|(index, arg)| Some((index, arg.integer_value()?)));
        for (var, ty) in self.integer_defaults(integers, params) {
            if self.ctx.unify(var, ty).is_err() {
                self.ctx.rollback(mark);
                return;
            }
        }
        self.ctx.commit(mark);
    }

    /// 期待型と型が確定した実引数を照合しても残る型変数だけに既定幅を与える。
    /// 同じ変数を共有する整数はすべて表現できる幅を使う。仮の束縛を他の候補や
    /// 呼び出し側の型変数へ伝えないように、射影する型だけを置換する。
    pub(super) fn projected_integer_type(
        &mut self,
        output: TypeId,
        literals: &[LiteralArgument],
        params: &[TypeId],
    ) -> TypeId {
        let defaults = self.integer_defaults(
            literals.iter().filter_map(|arg| Some((arg.index, arg.integer?.0))), params,
        );
        if defaults.is_empty() {
            output
        } else {
            self.ctx.substitute(output, &defaults)
        }
    }

    pub(super) fn apply_literal_context(&mut self, entry: &mut StackEntry, target: TypeId) -> bool {
        let Some(n) = entry.integer_value() else {
            return self.apply_char_literal_context(entry, target);
        };
        let target = self.ctx.resolve_id(target);
        let span = entry.expr.span;
        if let Some(repr) = IntegerRepr::of(self.ctx, target) {
            if !repr.fits(n) {
                self.diagnostics.push(repr.range_error(span));
            }
            entry.ty = target;
            entry.expr.ty = target;
            entry.expr.kind = repr.constant(n);
            entry.origin = EntryOrigin::Implicit;
            return true;
        }

        let constructors = self.integer_constructors(target, span);
        let candidates: Vec<_> = constructors
            .iter()
            .filter(|(_, repr)| repr.fits(n))
            .map(|&(binding, _)| binding.clone())
            .collect();
        if candidates.is_empty() {
            // u8、i32、i64 の表現範囲は包含関係にある。構築可能な範囲の
            // 全体を示すため、可視な入力型のうち最も広いものを用いる。
            let Some(&(_, widest)) = constructors.iter().max_by_key(|(_, repr)| {
                let (min, max) = repr.bounds();
                max.abs_diff(min)
            }) else {
                return false;
            };
            let target_name = self.ctx.type_to_string(target);
            self.diagnostics.push(widest.range_error(span).with_note(alloc::format!(
                "no visible `{CONSTRUCTOR}` for `{target_name}` accepts this value"
            )));
            entry.ty = target;
            entry.expr.ty = target;
            entry.origin = EntryOrigin::Implicit;
            return true;
        }

        // 入力は組み込みの整数に限る。登録関数を再帰的に適用しない。
        let expectation = TypeExpectation::outer_consumer_argument(target, 0);
        let selected = self.select_overload_candidate(
            CONSTRUCTOR,
            &candidates,
            core::slice::from_ref(entry),
            &[],
            Some(expectation),
            span,
        );
        let call = selected.ok().and_then(|(binding, result)| {
            self.apply_selected_callable_function(
                CONSTRUCTOR,
                binding,
                span,
                vec![entry.clone()],
                Vec::new(),
                result,
                target,
            )
        });
        *entry = call.unwrap_or_else(|| self.failed_call_result(span));
        true
    }
}
