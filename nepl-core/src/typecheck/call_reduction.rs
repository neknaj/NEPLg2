use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::ast::{Ident, MatchPattern, PrefixItem};
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExpr, HirExprKind};
use crate::span::Span;
use crate::types::{TypeId, TypeKind};

use super::call_expectations::ParameterAlternative;
use super::diagnostics::type_error;
use super::env::BindingKind;
use super::model::EntryOrigin;
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, FieldAccessorKind, StackEntry};

fn call_reduction_dump_enabled() -> bool {
    #[cfg(target_os = "none")]
    {
        false
    }
    #[cfg(not(target_os = "none"))]
    {
        std::env::var("NEPL_DUMP_HIR").is_ok()
    }
}

macro_rules! call_reduction_log {
    ($($arg:tt)*) => {{
        #[cfg(target_os = "none")]
        {
            let _ = core::format_args!($($arg)*);
        }
        #[cfg(not(target_os = "none"))]
        {
            std::eprintln!($($arg)*);
        }
    }};
}

macro_rules! call_reduction_dump {
    ($($arg:tt)*) => {
        if call_reduction_dump_enabled() {
            call_reduction_log!($($arg)*);
        }
    };
}

impl StackEntry {
    pub(super) fn has_declared_arity(&self, supplied: usize) -> bool {
        self.call_candidates().iter().any(|binding| {
            matches!(binding.kind, BindingKind::Func { arity, .. } if arity == supplied)
        })
    }
}

impl<'a> BlockChecker<'a> {
    pub(super) fn stack_entry_is_open_call(&mut self, entry: &StackEntry) -> bool {
        let rty = self.ctx.resolve(entry.ty);
        entry.auto_call && matches!(self.ctx.get(rty), TypeKind::Function { .. })
    }

    /// 式の終端で、外側の引数を計算するための呼び出しに不足があれば、その位置を示す。
    /// 関数そのものを渡せる引数と、独立した余分な値はこの診断の対象外である。
    pub(super) fn diagnose_incomplete_argument_call(
        &mut self,
        stack: &[StackEntry],
        first: usize,
    ) -> Option<StackEntry> {
        let inner = (first + 1..stack.len())
            .rev()
            .find(|&pos| self.stack_entry_is_open_call(&stack[pos]))?;
        let entry = &stack[inner];
        if self.is_unresolved_overloaded_callable_entry(entry) {
            return None;
        }
        let outer = self.pending_consumer(stack, inner, first)?;
        let consumer = &stack[outer];
        if self.is_unresolved_overloaded_callable_entry(consumer) {
            return None;
        }
        let TypeKind::Function { params, .. } = self.ctx.get_ref(self.ctx.resolve_id(consumer.ty))
        else {
            return None;
        };
        let parameter = *params.get(inner - outer - 1)?;
        if matches!(self.ctx.get_ref(self.ctx.resolve_id(parameter)), TypeKind::Function { .. }) {
            return None;
        }
        let TypeKind::Function { params, .. } = self.ctx.get_ref(self.ctx.resolve_id(entry.ty))
        else {
            return None;
        };
        let expected = params.len();
        let supplied = stack.len() - inner - 1;
        if supplied >= expected {
            return None;
        }
        let span = entry.expr.span;
        let noun = if expected == 1 { "argument" } else { "arguments" };
        self.diagnostics.push(
            type_error(
                TypeDiagnosticCode::ArgumentArityMismatch,
                format!("this function needs {expected} {noun}, but received {supplied}"),
                span,
            )
            .with_secondary_label(
                consumer.expr.span,
                Some(format!("argument {} requires the result of this call", inner - outer)),
            )
            .with_help("supply the missing arguments after the function name"),
        );
        Some(self.failed_call_result(span))
    }

    pub(super) fn rebuild_open_calls(
        &mut self,
        stack: &[StackEntry],
        open_calls: &mut Vec<usize>,
        min_func_pos: usize,
    ) {
        open_calls.clear();
        for i in min_func_pos..stack.len() {
            if self.stack_entry_is_open_call(&stack[i]) {
                open_calls.push(i);
            }
        }
    }

    pub(super) fn next_reducible_call_pos(
        &mut self,
        stack: &[StackEntry],
        open_calls: &mut Vec<usize>,
        min_func_pos: usize,
    ) -> Option<usize> {
        if open_calls.is_empty() {
            self.rebuild_open_calls(stack, open_calls, min_func_pos);
        }
        let mut cursor = open_calls.len();
        while cursor > 0 {
            cursor -= 1;
            let i = open_calls[cursor];
            // 型注釈の内側だけを簡約する間も、外側の呼び出しは引数を待っている。
            // 位置は昇順なので、境界より外側の記録を保持して探索を終える。
            if i < min_func_pos {
                break;
            }
            if i >= stack.len() || !self.stack_entry_is_open_call(&stack[i]) {
                open_calls.remove(cursor);
                continue;
            }
            if self.should_defer_overloaded_nullary_entry(stack, i) {
                continue;
            }
            return Some(i);
        }
        None
    }

    pub(super) fn update_open_calls_after_reduction(
        &mut self,
        stack: &[StackEntry],
        open_calls: &mut Vec<usize>,
        func_pos: usize,
        args_to_take: usize,
    ) {
        let removed_end = func_pos + 1 + args_to_take;
        let first_removed = open_calls.partition_point(|&i| i < func_pos);
        let first_after_removed = open_calls.partition_point(|&i| i < removed_end);
        open_calls.drain(first_removed..first_after_removed);
        for i in &mut open_calls[first_removed..] {
            *i = i.saturating_sub(args_to_take);
        }
        if func_pos < stack.len() && self.stack_entry_is_open_call(&stack[func_pos]) {
            open_calls.insert(first_removed, func_pos);
        }
        open_calls.dedup();
    }

    pub(super) fn call_reduction_state_key(&self, stack: &[StackEntry]) -> String {
        let mut out = String::new();
        for entry in stack {
            out.push_str(&self.ctx.type_to_string(entry.ty));
            out.push(':');
            match &entry.expr.kind {
                HirExprKind::Var(name) => {
                    out.push_str("var:");
                    out.push_str(name);
                }
                HirExprKind::FnValue(identity) | HirExprKind::MemoizedFunctionValue(identity) => {
                    out.push_str("fn:");
                    out.push_str(identity.symbol());
                }
                HirExprKind::Call { callee, args } => {
                    out.push_str("call:");
                    out.push_str(&format!("{:?}/{}", callee, args.len()));
                }
                HirExprKind::CallIndirect { args, .. } => {
                    out.push_str("call_indirect:");
                    out.push_str(&args.len().to_string());
                }
                _ => out.push_str("expr"),
            }
            out.push('|');
        }
        out
    }

    pub(super) fn reduce_calls_from(
        &mut self,
        stack: &mut Vec<StackEntry>,
        open_calls: &mut Vec<usize>,
        min_func_pos: usize,
        expected: Option<TypeExpectation>,
        following: &[PrefixItem],
        pipe_alternatives: &[ParameterAlternative],
    ) {
        let label = if min_func_pos == 0 {
            "reduce_calls"
        } else {
            "reduce_calls_guarded"
        };
        let mut no_progress_states = BTreeSet::new();
        loop {
            call_reduction_dump!(
                "{}: stack=[{}]",
                label,
                stack
                    .iter()
                    .map(|e| match &e.expr.kind {
                        HirExprKind::Var(n) => n.clone(),
                        _ => "<expr>".to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            );

            let Some(mut func_pos) = self.next_reducible_call_pos(stack, open_calls, min_func_pos)
            else {
                break;
            };
            if let Some(outer) = self.find_outer_function_consumer(stack, func_pos, min_func_pos) {
                func_pos = outer;
            }

            // 内側の呼び出しを一つの値に簡約するたびに、外側の引数の個数を数え直す。
            if !following.is_empty()
                && self.unresolved_overloaded_entry_has_larger_arity(stack, func_pos)
            {
                break;
            }
            let callee = &stack[func_pos];
            let supplied = &stack[func_pos + 1..];
            let candidates = callee.call_candidates();
            // 絞り込み後に一つだけ残れば、宣言から引数型、結果型、effect をまとめて取得する。
            // 複数の候補が残る場合も、式の終端で宣言と実引数の個数が一致すれば、
            // 仮型の推定に使ったトークン数にかかわらず通常の候補選択に渡す。
            let (ty_for_infer, arity) = if let [only] = candidates {
                (only.ty, None)
            } else if let Some((arity, ty)) =
                self.choose_callable_type_by_available_arity(candidates, supplied)
            {
                (ty, Some(arity))
            } else {
                let complete = following.is_empty() && callee.has_declared_arity(supplied.len());
                (callee.ty, complete.then_some(supplied.len()))
            };
            let (inst_ty, _fresh_args) = if !callee.type_args.is_empty() {
                (ty_for_infer, callee.type_args.clone())
            } else {
                let (inst_ty, fresh_args, _mapping) = self.ctx.instantiate(ty_for_infer);
                (inst_ty, fresh_args)
            };
            let func_ty = self.ctx.get(inst_ty);
            let (params, result, effect) = match func_ty {
                TypeKind::Function {
                    params,
                    result,
                    effect,
                    ..
                } => (params, result, effect),
                _ => {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::CallReductionLimitExceeded,
                        "call reduction found non-function after instantiation",
                        stack[func_pos].expr.span,
                    ));
                    break;
                }
            };
            let needed_args = arity.unwrap_or(params.len());
            let consume_unit_sugar = needed_args == 0
                && stack
                    .get(func_pos + 1)
                    .map(|e| matches!(e.expr.kind, HirExprKind::Unit))
                    .unwrap_or(false);
            let args_to_take = needed_args + if consume_unit_sugar { 1 } else { 0 };
            if stack.len() < func_pos + 1 + args_to_take {
                break;
            }
            let expected_ret = expected.and_then(|expectation| {
                expectation.call_result_expectation_after_args(stack.len(), args_to_take)
            });
            // 注釈の時点で関数値と呼び出しを区別できなかった場合も、
            // ここでは引数式の終端が確定し、後続引数の制約を利用できる。
            let partial = expected_ret.filter(|e| {
                e.ends_before_pipe()
                    && super::hir_finalize::type_contains_unbound_var_outside(
                        self.ctx, e.target(), &[],
                    )
            });
            // 未確定の型注釈は簡約の境界を定める。注釈の型変数は、その式を
            // 受け取る外側の呼び出しの実引数と仮引数にも従う。
            // 外側の引数全体に付く %. も、内側の候補を決める制約を遮らない。
            // 簡約の範囲には引き続き元の注釈の深さを使う。
            let anonymous_operand = expected.is_some_and(|e| {
                e.ends_before_pipe() && e.is_anonymous_ascription() && e.base_depth() < func_pos
                    && super::hir_finalize::type_contains_unbound_var_outside(
                        self.ctx, e.target(), &[],
                    )
            });
            let (consumer_base, consumer_result) = if partial.is_some() || anonymous_operand {
                (0, None)
            } else {
                (min_func_pos, expected)
            };
            let (from_following, mut context) = if (expected_ret.is_none() || partial.is_some())
                && func_pos > 0
                && stack.len() == func_pos + 1 + args_to_take
                && (self.is_unresolved_overloaded_callable_entry(&stack[func_pos])
                    || super::hir_finalize::type_contains_unbound_var_outside(
                        self.ctx, result, &[],
                    ))
            {
                self.following_argument_constraints(
                    stack, func_pos, consumer_base, consumer_result, following,
                )
            } else {
                (None, None)
            };
            if let (Some(annotation), Some(ty)) = (partial, from_following) {
                self.constrain_from_known_argument(annotation.target(), ty);
            }
            let outer_expected = from_following
                .or_else(|| {
                    self.infer_expected_from_outer_consumer(stack, func_pos, min_func_pos, expected)
                })
                .map(|target| TypeExpectation::outer_consumer_argument(target, 0));
            // 返却した関数に後続の引数を適用するとき、式の期待型は最後の呼び出しに属する。
            // 関数型を要求する外側の引数は、返却した関数をそのまま受け取る。
            let direct_result = expected_ret.is_some() && partial.is_none();
            let expected_ret = expected_ret.or(outer_expected);
            let apply_result = !following.is_empty()
                && self.produces_function(
                    &stack[func_pos],
                    result,
                    &stack[func_pos + 1..func_pos + 1 + needed_args],
                )
                && expected_ret.is_none_or(|expectation| {
                    !matches!(
                        self.ctx.get_ref(self.ctx.resolve_id(expectation.target())),
                        TypeKind::Function { .. } | TypeKind::Var(_)
                    )
                });
            let expected_ret = expected_ret.filter(|_| !apply_result);

            let before_len = stack.len();
            let drained = stack
                .drain(func_pos..func_pos + 1 + args_to_take)
                .collect::<Vec<_>>();
            let mut drained = drained.into_iter();
            let Some(mut func_entry) = drained.next() else {
                break;
            };
            let args = drained.collect::<Vec<_>>();
            let expected_ret = if !direct_result
                && !apply_result
                && func_pos > consumer_base
                && self.is_unresolved_overloaded_callable_entry(&func_entry)
                && expected_ret.is_none_or(|e| {
                    super::hir_finalize::type_contains_unbound_var_outside(self.ctx, e.target(), &[])
                })
            {
                let projection = self.nested_result_expectation(
                    &stack[..func_pos],
                    consumer_base,
                    consumer_result,
                    &mut func_entry,
                    &args[..needed_args],
                    expected_ret.map(|e| e.target()),
                    context.take(),
                    pipe_alternatives.is_empty(),
                );
                if let (Some(annotation), Some(target)) = (partial, projection) {
                    self.constrain_from_known_argument(annotation.target(), target);
                    expected_ret
                } else {
                    projection
                        .map(|target| TypeExpectation::outer_consumer_argument(target, 0))
                        .or(expected_ret)
                }
            } else {
                expected_ret
            };
            // 一つの総称宣言でも、戻り値と同じ型変数を持つ文字の型は
            // 外側の各候補と照合できる。明示的な型注釈を持つ値は対象から外す。
            let overloaded = self.is_unresolved_overloaded_callable_entry(&func_entry);
            let character = if !overloaded && !apply_result && !direct_result
                && matches!(self.ctx.get_ref(self.ctx.resolve_id(result)), TypeKind::Var(_))
                && !self.ctx.is_rigid_parameter(self.ctx.resolve_id(result))
            {
                args.iter().zip(&params).find_map(|(arg, &parameter)| {
                    (matches!(arg.origin, EntryOrigin::CharLiteral)
                        && self.ctx.resolve_id(parameter) == self.ctx.resolve_id(result))
                        .then_some(arg.expr.span)
                })
            } else {
                None
            };
            let mut conflict = None;
            let expected_ret = if !apply_result
                && (overloaded || character.is_some())
                && expected_ret.is_none_or(|e| {
                    super::hir_finalize::type_contains_unbound_var_outside(self.ctx, e.target(), &[])
                })
            {
                let projection = self.constrain_by_alternatives(
                    &stack[..func_pos],
                    consumer_base,
                    consumer_result,
                    pipe_alternatives,
                    expected_ret.map(|e| e.target()),
                    &mut func_entry,
                    &args[..needed_args],
                    character,
                    context.as_ref().filter(|_| character.is_some()),
                );
                let projection = match projection.transpose() {
                    Ok(ty) => ty,
                    Err(ambiguity) => {
                        conflict = Some(ambiguity);
                        None
                    }
                };
                if let (Some(annotation), Some(target)) = (expected_ret, projection) {
                    self.constrain_from_known_argument(annotation.target(), target);
                    expected_ret
                } else {
                    projection
                        .map(|target| TypeExpectation::outer_consumer_argument(target, 0))
                        .or(expected_ret)
                }
            } else {
                expected_ret
            };
            func_entry.ty = inst_ty;
            func_entry.expr.ty = inst_ty;
            let explicit_type_args = func_entry.type_args.clone();
            if crate::log::is_verbose() {
                call_reduction_log!(
                    "    Reducing {}: {} at pos {} with {} args, assign={:?}",
                    label,
                    self.ctx.type_to_string(inst_ty),
                    func_pos,
                    needed_args,
                    func_entry.assign
                );
                if label == "reduce_calls_guarded" {
                    let before = stack
                        .iter()
                        .map(|e| self.ctx.type_to_string(e.ty))
                        .collect::<Vec<_>>()
                        .join(", ");
                    call_reduction_log!("      stack before guarded apply [{}]", before);
                }
            }
            let applied = if let Some((diagnostic, origin)) = conflict {
                let mut failed = self.failed_call_result(diagnostic.primary.span);
                failed.origin = origin;
                self.diagnostics.push(diagnostic);
                Some(failed)
            } else {
                self.apply_function(
                    func_entry,
                    params,
                    result,
                    effect,
                    args,
                    explicit_type_args,
                    expected_ret,
                )
            };

            if let Some(mut val) = applied {
                // memo_call は専用の記憶領域を持つ関数値であり、直後の実引数を受理しない。
                if apply_result && matches!(val.expr.kind, HirExprKind::MemoizedFunctionValue(_)) {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MemoCallBoundaryRestricted,
                        "bind the result of `memo_call` to a function value before calling it",
                        val.expr.span,
                    ));
                    break;
                }
                if crate::log::is_verbose() && label == "reduce_calls_guarded" {
                    call_reduction_log!("      guarded result {}", self.ctx.type_to_string(val.ty));
                }
                // 関数型の引数や注釈を満たした時点で、一つの値が完成する。
                // 以後の引数は外側の呼び出しに属する。
                if expected_ret.is_some_and(|e| matches!(
                    self.ctx.get_ref(self.ctx.resolve_id(e.target())), TypeKind::Function { .. }
                )) {
                    val.auto_call = false;
                }
                stack.insert(func_pos, val);
                self.update_open_calls_after_reduction(stack, open_calls, func_pos, args_to_take);
                if stack.len() >= before_len {
                    let state_key = self.call_reduction_state_key(stack);
                    if !no_progress_states.insert(state_key) {
                        let span = stack
                            .get(func_pos)
                            .map(|entry| entry.expr.span)
                            .unwrap_or_else(Span::dummy);
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::CallReductionLimitExceeded,
                            "call reduction made no progress",
                            span,
                        ));
                        break;
                    }
                } else {
                    no_progress_states.clear();
                }
            } else {
                break;
            }
        }
    }

    pub(super) fn reduce_calls(
        &mut self,
        stack: &mut Vec<StackEntry>,
        open_calls: &mut Vec<usize>,
        expected: Option<TypeExpectation>,
    ) {
        self.reduce_calls_from(stack, open_calls, 0, expected, &[], &[]);
    }

    pub(super) fn resolve_dotted_field_symbol(
        &mut self,
        id: &Ident,
        forced_value: bool,
    ) -> Option<StackEntry> {
        if !id.name.contains('.') || id.name.contains("::") {
            return None;
        }

        let mut parts = id.name.split('.');
        let base_name = parts.next()?;
        let base = Ident { name: base_name.into(), span: id.span };
        let base_binding = self.lookup_unqualified_value_for_read(&base, true)?;
        if !base_binding.kind.is_var() {
            return None;
        }

        let mut current = HirExpr {
            ty: base_binding.ty,
            kind: HirExprKind::Var(base_binding.hir_name().to_string()),
            span: id.span,
        };
        if !base_binding.defined {
            let declaration = base_binding.span;
            self.generated_functions.record_forward_read(declaration, id.span, current.ty);
        }

        // 型引数によって先行フィールドのサイズが変わる。単相化まで
        // フィールド名を保持し、field::get と同じ射影を生成する。
        for field_name in parts {
            let selector = HirExpr {
                ty: self.ctx.str(),
                kind: HirExprKind::LiteralStr(self.string_table.intern(field_name.to_string())),
                span: id.span,
            };
            let Some(field) = self.field_access_expr(
                FieldAccessorKind::Get,
                &current,
                &selector,
                None,
                id.span,
            ) else {
                return Some(self.failed_call_result(id.span));
            };
            current = field;
        }

        Some(StackEntry {
            ty: current.ty,
            expr: current,
            type_args: Vec::new(),
            assign: None,
            origin: Default::default(),
            auto_call: !forced_value,
        })
    }

    pub(super) fn reduce_calls_guarded(
        &mut self,
        stack: &mut Vec<StackEntry>,
        open_calls: &mut Vec<usize>,
        min_func_pos: usize,
        expected: Option<TypeExpectation>,
    ) {
        self.reduce_calls_from(
            stack,
            open_calls,
            min_func_pos,
            expected,
            &[],
            &[],
        );
    }

    /// マッチアームのバリアント名からスクルーティニーの期待型を推論する。
    /// 例: `Result::Ok`, `Result::Err` → `Result<fresh_A, fresh_B>` を返す。
    /// これにより `match with_capacity<.T> n:` のような式でオーバーロードが
    /// 解決できるようになる（スクルーティニーに期待型が伝播される）。
    pub(super) fn infer_expected_type_from_match_arms(
        &mut self,
        arms: &[crate::ast::MatchArm],
    ) -> Option<TypeId> {
        for arm in arms {
            let MatchPattern::Variant { name, .. } = &arm.pattern else {
                continue;
            };
            let Ok(Some(enum_name)) = self.match_variant_owner(name, None) else {
                continue;
            };
            let enum_info = self.enums.get(enum_name)?;
            let enum_ty = enum_info.ty;
            let type_params = enum_info.type_params.clone();
            return if type_params.is_empty() {
                Some(enum_ty)
            } else {
                let fresh_vars: Vec<TypeId> = type_params
                    .iter()
                    .map(|_| self.ctx.fresh_var(None))
                    .collect();
                Some(self.ctx.apply(enum_ty, fresh_vars))
            };
        }
        None
    }
}
