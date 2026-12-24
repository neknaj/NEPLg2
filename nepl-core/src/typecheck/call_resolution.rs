use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use crate::ast::{
    Block, Effect, FnBody, FnDef, MatchPattern, PrefixExpr, PrefixItem, Stmt, Symbol,
};
use crate::hir::{HirExpr, HirExprKind};
use crate::types::{TypeId, TypeKind};

use super::env::BindingKind;
use super::traits::insert_substitution_mapping;
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, StackEntry};

impl<'a> BlockChecker<'a> {
    pub(super) fn user_visible_arity(&self, func_expr: &HirExpr, params: &[TypeId]) -> usize {
        let total_param_len = params.len();
        if let HirExprKind::Var(name) = &func_expr.kind {
            let bindings = self.env.lookup_all_callables(name);
            if !bindings.is_empty() {
                let mut arity: Option<usize> = None;
                for b in bindings {
                    if let BindingKind::Func { arity: current, .. } = &b.kind {
                        match arity {
                            Some(prev) if prev != *current => return total_param_len,
                            Some(_) => {}
                            None => arity = Some(*current),
                        }
                    }
                }
                if let Some(arity) = arity {
                    return arity;
                }
            }
        }
        total_param_len
    }

    pub(super) fn collect_bound_names_from_prefix(expr: &PrefixExpr, out: &mut BTreeSet<String>) {
        for item in &expr.items {
            match item {
                PrefixItem::Symbol(Symbol::Let { name, .. }) => {
                    out.insert(name.name.clone());
                }
                PrefixItem::Block(b, _) => {
                    Self::collect_bound_names_from_block(b, out);
                }
                PrefixItem::Match(m, _) => {
                    for arm in &m.arms {
                        if let MatchPattern::Variant { bind: Some(b), .. } = &arm.pattern {
                            out.insert(b.name.clone());
                        }
                        Self::collect_bound_names_from_block(&arm.body, out);
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn collect_bound_names_from_block(block: &Block, out: &mut BTreeSet<String>) {
        for stmt in &block.items {
            match stmt {
                Stmt::Expr(e) | Stmt::ExprSemi(e, _) => {
                    Self::collect_bound_names_from_prefix(e, out);
                }
                Stmt::FnDef(f) => {
                    out.insert(f.name.name.clone());
                }
                _ => {}
            }
        }
    }

    pub(super) fn collect_ref_names_from_prefix(expr: &PrefixExpr, out: &mut BTreeSet<String>) {
        for item in &expr.items {
            match item {
                PrefixItem::Symbol(Symbol::Ident(id, _, _)) => {
                    out.insert(id.name.clone());
                }
                PrefixItem::Block(b, _) => {
                    Self::collect_ref_names_from_block(b, out);
                }
                PrefixItem::Match(m, _) => {
                    Self::collect_ref_names_from_prefix(&m.scrutinee, out);
                    for arm in &m.arms {
                        Self::collect_ref_names_from_block(&arm.body, out);
                    }
                }
                PrefixItem::Tuple(items, _) => {
                    for it in items {
                        Self::collect_ref_names_from_prefix(it, out);
                    }
                }
                PrefixItem::Group(inner, _) => {
                    Self::collect_ref_names_from_prefix(inner, out);
                }
                _ => {}
            }
        }
    }

    pub(super) fn collect_ref_names_from_block(block: &Block, out: &mut BTreeSet<String>) {
        for stmt in &block.items {
            match stmt {
                Stmt::Expr(e) | Stmt::ExprSemi(e, _) => {
                    Self::collect_ref_names_from_prefix(e, out);
                }
                Stmt::FnDef(_) => {}
                _ => {}
            }
        }
    }

    pub(super) fn collect_nested_fn_captures(&self, f: &FnDef) -> Vec<(String, TypeId)> {
        let FnBody::Parsed(body) = &f.body else {
            return Vec::new();
        };
        let mut refs = BTreeSet::new();
        let mut bounds = BTreeSet::new();
        for p in &f.params {
            bounds.insert(p.name.clone());
        }
        Self::collect_bound_names_from_block(body, &mut bounds);
        Self::collect_ref_names_from_block(body, &mut refs);
        let mut captures = Vec::new();
        for name in refs {
            if bounds.contains(&name) || name == f.name.name {
                continue;
            }
            if let Some(b) = self.env.lookup_any(&name) {
                if matches!(b.kind, BindingKind::Var) {
                    captures.push((name, b.ty));
                }
            }
        }
        captures
    }

    pub(super) fn find_outer_function_consumer(
        &mut self,
        stack: &[StackEntry],
        inner_pos: usize,
        min_func_pos: usize,
    ) -> Option<usize> {
        for j in (min_func_pos..inner_pos).rev() {
            if self.is_unresolved_overloaded_callable_entry(&stack[j]) {
                if self.unresolved_overload_has_function_param_at(stack, j, inner_pos) {
                    return Some(j);
                }
                continue;
            }
            if !stack[j].auto_call {
                continue;
            }
            let Some((params, _result, _effect)) = self.function_signature_for_entry(&stack[j])
            else {
                continue;
            };
            let total_arity = params.len();
            let arity = self.user_visible_arity(&stack[j].expr, &params);
            if stack.len() < j + 1 + arity {
                continue;
            }
            if inner_pos < j + 1 {
                continue;
            }
            let user_arg_idx = inner_pos - (j + 1);
            if user_arg_idx >= arity {
                continue;
            }
            let capture_len = total_arity.saturating_sub(arity);
            let arg_idx = capture_len + user_arg_idx;
            if arg_idx >= total_arity {
                continue;
            }
            let pty = self.ctx.resolve_id(params[arg_idx]);
            if matches!(self.ctx.get(pty), TypeKind::Function { .. }) {
                return Some(j);
            }
        }
        None
    }

    fn unresolved_overload_has_function_param_at(
        &mut self,
        stack: &[StackEntry],
        outer_pos: usize,
        inner_pos: usize,
    ) -> bool {
        if outer_pos >= stack.len() || inner_pos <= outer_pos {
            return false;
        }
        let entry = &stack[outer_pos];
        if !entry.auto_call || !self.is_unresolved_overloaded_callable_entry(entry) {
            return false;
        }
        let HirExprKind::Var(name) = &entry.expr.kind else {
            return false;
        };
        let user_arg_idx = inner_pos - (outer_pos + 1);
        self.env.lookup_all_callables(name).iter().any(|binding| {
            let BindingKind::Func { arity, .. } = binding.kind else {
                return false;
            };
            if user_arg_idx >= arity || stack.len() < outer_pos + 1 + arity {
                return false;
            }
            let TypeKind::Function { params, .. } = self.ctx.get(binding.ty) else {
                return false;
            };
            let capture_len = params.len().saturating_sub(arity);
            let param_idx = capture_len + user_arg_idx;
            let Some(param_ty) = params.get(param_idx).copied() else {
                return false;
            };
            let resolved_param_ty = self.ctx.resolve_id(param_ty);
            matches!(self.ctx.get(resolved_param_ty), TypeKind::Function { .. })
        })
    }

    /// Only the argument shape shared by all viable consumers can constrain
    /// a nested call. Instantiate each signature separately so that a rejected
    /// result cannot bind variables in the next candidate or the caller.
    pub(super) fn overloaded_argument_expectation(
        &mut self,
        entry: &StackEntry,
        user_arg_idx: usize,
        expected_result: Option<TypeId>,
    ) -> Option<(TypeId, bool)> {
        let HirExprKind::Var(name) = &entry.expr.kind else {
            return None;
        };
        let signatures = self
            .env
            .lookup_all_callables(name)
            .into_iter()
            .filter_map(|binding| match binding.kind {
                BindingKind::Func { arity, .. } if user_arg_idx < arity => {
                    Some((binding.ty, arity))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let concrete_result = expected_result.filter(|ty| self.is_concrete_type(*ty));
        let mut expected = None;
        let mut refined = false;
        for (signature, arity) in signatures {
            let (ty, _, _) = self.ctx.instantiate(signature);
            let TypeKind::Function { params, result, .. } = self.ctx.get(ty) else {
                continue;
            };
            let param_idx = params.len().checked_sub(arity)? + user_arg_idx;
            let input = params[param_idx];
            if let Some(target) = concrete_result {
                let before = self.ctx.snapshot_type_var_bindings(input);
                let checkpoint = self.ctx.checkpoint();
                if self.ctx.unify(result, target).is_err() {
                    self.ctx.rollback(checkpoint);
                    continue;
                }
                self.ctx.commit(checkpoint);
                refined |= before != self.ctx.snapshot_type_var_bindings(input);
            }
            let input = self.ctx.resolve_id(input);
            expected = Some(match expected {
                Some(current) => self.merge_expected_argument_type(current, input)?,
                None => input,
            });
        }
        expected.map(|input| (input, refined))
    }

    pub(super) fn merge_expected_argument_type(
        &mut self,
        left: TypeId,
        right: TypeId,
    ) -> Option<TypeId> {
        // The merged type is a lower-information expectation: common structure
        // is preserved, while positions that differ between outer overloads are
        // replaced by fresh variables so the inner producer can still solve
        // the parts that are actually fixed by the consumer.
        let left = self.ctx.resolve_id(left);
        let right = self.ctx.resolve_id(right);
        if self.ctx.same_type(left, right) {
            return Some(left);
        }
        match (self.ctx.get(left), self.ctx.get(right)) {
            (
                TypeKind::Apply {
                    base: left_base,
                    args: left_args,
                },
                TypeKind::Apply {
                    base: right_base,
                    args: right_args,
                },
            ) if left_args.len() == right_args.len()
                && self.ctx.same_type(left_base, right_base) =>
            {
                let mut args = Vec::with_capacity(left_args.len());
                for (left_arg, right_arg) in left_args.into_iter().zip(right_args.into_iter()) {
                    args.push(
                        self.merge_expected_argument_type(left_arg, right_arg)
                            .unwrap_or_else(|| self.ctx.fresh_var(None)),
                    );
                }
                Some(self.ctx.apply(left_base, args))
            }
            (
                TypeKind::Reference(left_inner, left_mut),
                TypeKind::Reference(right_inner, right_mut),
            ) if left_mut == right_mut => self
                .merge_expected_argument_type(left_inner, right_inner)
                .map(|inner| self.ctx.reference(inner, left_mut)),
            (TypeKind::Box(left_inner), TypeKind::Box(right_inner)) => self
                .merge_expected_argument_type(left_inner, right_inner)
                .map(|inner| self.ctx.box_ty(inner)),
            (TypeKind::Tuple { items: left_items }, TypeKind::Tuple { items: right_items })
                if left_items.len() == right_items.len() =>
            {
                let mut items = Vec::with_capacity(left_items.len());
                for (left_item, right_item) in left_items.into_iter().zip(right_items.into_iter()) {
                    items.push(
                        self.merge_expected_argument_type(left_item, right_item)
                            .unwrap_or_else(|| self.ctx.fresh_var(None)),
                    );
                }
                Some(self.ctx.tuple(items))
            }
            (
                TypeKind::Function {
                    params: left_params,
                    result: left_result,
                    effect: left_effect,
                    ..
                },
                TypeKind::Function {
                    params: right_params,
                    result: right_result,
                    effect: right_effect,
                    ..
                },
            ) if left_params.len() == right_params.len() && left_effect == right_effect => {
                let mut params = Vec::with_capacity(left_params.len());
                for (left_param, right_param) in
                    left_params.into_iter().zip(right_params.into_iter())
                {
                    params.push(
                        self.merge_expected_argument_type(left_param, right_param)
                            .unwrap_or_else(|| self.ctx.fresh_var(None)),
                    );
                }
                let result = self
                    .merge_expected_argument_type(left_result, right_result)
                    .unwrap_or_else(|| self.ctx.fresh_var(None));
                Some(self.ctx.function(Vec::new(), params, result, left_effect))
            }
            _ => None,
        }
    }

    pub(super) fn infer_expected_from_outer_consumer(
        &mut self,
        stack: &[StackEntry],
        inner_pos: usize,
        min_func_pos: usize,
        inner_args_to_take: usize,
        expected: Option<TypeExpectation>,
    ) -> Option<TypeId> {
        for j in (min_func_pos..inner_pos).rev() {
            if self.is_unresolved_overloaded_callable_entry(&stack[j]) {
                if inner_pos < j + 1 {
                    continue;
                }
                let user_arg_idx = inner_pos - (j + 1);
                let expected_result = expected
                    .filter(|expectation| expectation.base_depth() == j)
                    .map(|expectation| expectation.target());
                return self
                    .overloaded_argument_expectation(&stack[j], user_arg_idx, expected_result)
                    .map(|(input, _)| input);
            }
            if !stack[j].auto_call {
                continue;
            }
            let Some((params, result, _effect)) = self.function_signature_for_entry(&stack[j])
            else {
                continue;
            };
            let total_arity = params.len();
            let arity = self.user_visible_arity(&stack[j].expr, &params);
            if stack.len() < j + 1 + arity {
                continue;
            }
            if inner_pos < j + 1 {
                continue;
            }
            let user_arg_idx = inner_pos - (j + 1);
            if user_arg_idx >= arity {
                continue;
            }
            if self.has_unresolved_callable_between(stack, j + 1, inner_pos) {
                continue;
            }
            let capture_len = total_arity.saturating_sub(arity);
            let arg_idx = capture_len + user_arg_idx;
            if arg_idx >= total_arity {
                continue;
            }
            let consume_unit_sugar = arity == 0
                && stack
                    .get(j + 1)
                    .map(|entry| matches!(entry.expr.kind, HirExprKind::Unit))
                    .unwrap_or(false);
            let args_to_take = arity + if consume_unit_sugar { 1 } else { 0 };
            // The expected type attached to the complete outer call can refine
            // generic return variables before we ask that same call for the
            // expected type of the inner argument currently being reduced. A
            // failed speculative unification must be rolled back so an
            // unrelated outer call cannot leave partial type bindings behind.
            if let Some(expectation) = expected.and_then(|expectation| {
                expectation.call_result_expectation_after_args(
                    stack.len().saturating_sub(inner_args_to_take),
                    args_to_take,
                )
            }) {
                let checkpoint = self.ctx.checkpoint();
                if self.ctx.unify(result, expectation.target()).is_ok() {
                    self.ctx.commit(checkpoint);
                } else {
                    self.ctx.rollback(checkpoint);
                }
            }
            // Slots after the current argument may still be arguments to the
            // nested callable being reduced, not siblings of the outer call.
            // Only earlier outer arguments are known to be complete here.
            for k in 0..user_arg_idx {
                let outer_arg_pos = j + 1 + k;
                if outer_arg_pos >= stack.len() {
                    continue;
                }
                let pidx = capture_len + k;
                if pidx >= total_arity {
                    continue;
                }
                let pty = params[pidx];
                let aty = stack[outer_arg_pos].ty;
                let _ = self.ctx.unify(aty, pty);
            }
            return Some(self.ctx.resolve_id(params[arg_idx]));
        }
        None
    }

    pub(super) fn infer_expected_from_outer_consumer_next_arg(
        &mut self,
        stack: &[StackEntry],
        inner_pos: usize,
        min_func_pos: usize,
    ) -> Option<TypeId> {
        for j in (min_func_pos..inner_pos).rev() {
            if self.is_unresolved_overloaded_callable_entry(&stack[j]) {
                if inner_pos < j + 1 {
                    continue;
                }
                let user_arg_idx = inner_pos - (j + 1);
                return self
                    .overloaded_argument_expectation(&stack[j], user_arg_idx, None)
                    .map(|(input, _)| input);
            }
            if !stack[j].auto_call {
                continue;
            }
            let Some((params, _result, _effect)) = self.function_signature_for_entry(&stack[j])
            else {
                continue;
            };
            let total_arity = params.len();
            let arity = self.user_visible_arity(&stack[j].expr, &params);
            if inner_pos < j + 1 {
                continue;
            }
            let provided_user_args = inner_pos - (j + 1);
            if provided_user_args >= arity {
                continue;
            }
            if self.has_unresolved_callable_between(stack, j + 1, inner_pos) {
                continue;
            }
            let user_arg_idx = provided_user_args;
            let capture_len = total_arity.saturating_sub(arity);
            let arg_idx = capture_len + user_arg_idx;
            if arg_idx >= total_arity {
                continue;
            }
            for k in 0..provided_user_args {
                let outer_arg_pos = j + 1 + k;
                if outer_arg_pos >= stack.len() {
                    continue;
                }
                let pidx = capture_len + k;
                if pidx >= total_arity {
                    continue;
                }
                let pty = params[pidx];
                let aty = stack[outer_arg_pos].ty;
                let _ = self.ctx.unify(aty, pty);
            }
            return Some(self.ctx.resolve_id(params[arg_idx]));
        }
        None
    }

    pub(super) fn is_unresolved_overloaded_callable_entry(&self, entry: &StackEntry) -> bool {
        let HirExprKind::Var(name) = &entry.expr.kind else {
            return false;
        };
        if !entry.type_args.is_empty() {
            return false;
        }
        self.env.lookup_all_callables(name).len() > 1
    }

    pub(super) fn function_signature_for_entry(
        &mut self,
        entry: &StackEntry,
    ) -> Option<(Vec<TypeId>, TypeId, Effect)> {
        let rty = self.ctx.resolve_id(entry.ty);
        let TypeKind::Function {
            type_params,
            params,
            result,
            effect,
        } = self.ctx.get(rty)
        else {
            return None;
        };
        if entry.type_args.is_empty() {
            if !type_params.is_empty() {
                let (inst_ty, _fresh_args, _mapping) = self.ctx.instantiate(rty);
                if let TypeKind::Function {
                    params,
                    result,
                    effect,
                    ..
                } = self.ctx.get(inst_ty)
                {
                    return Some((params, result, effect));
                }
                return None;
            }
            return Some((params, result, effect));
        }
        if type_params.len() != entry.type_args.len() {
            // The entry.ty is likely a fresh placeholder (0 type_params) created when
            // the callable was pushed with explicit type args. Look up the actual binding
            // type by name so we can apply the type args correctly.
            if let HirExprKind::Var(name) = &entry.expr.kind {
                let name = name.clone();
                let type_args = entry.type_args.clone();
                let binding_tys: Vec<TypeId> = self
                    .env
                    .lookup_all_callables(&name)
                    .into_iter()
                    .map(|b| b.ty)
                    .collect();
                for binding_ty in binding_tys {
                    let func_data = if let TypeKind::Function {
                        type_params: tps,
                        params: ps,
                        result: r,
                        effect: e,
                    } = self.ctx.get(binding_ty)
                    {
                        Some((tps, ps, r, e))
                    } else {
                        None
                    };
                    let Some((tps, ps, r, e)) = func_data else {
                        continue;
                    };
                    if tps.len() != type_args.len() {
                        continue;
                    }
                    let mut mapping = BTreeMap::new();
                    for (tp, ta) in tps.iter().zip(type_args.iter()) {
                        insert_substitution_mapping(self.ctx, &mut mapping, *tp, *ta);
                    }
                    let sub_params = ps
                        .iter()
                        .map(|p| self.ctx.substitute(*p, &mapping))
                        .collect::<Vec<_>>();
                    let sub_result = self.ctx.substitute(r, &mapping);
                    return Some((sub_params, sub_result, e));
                }
            }
            return None;
        }
        let mut mapping = BTreeMap::new();
        for (p, a) in type_params.iter().zip(entry.type_args.iter()) {
            insert_substitution_mapping(self.ctx, &mut mapping, *p, *a);
        }
        let substituted_params = params
            .iter()
            .map(|p| self.ctx.substitute(*p, &mapping))
            .collect::<Vec<_>>();
        let substituted_result = self.ctx.substitute(result, &mapping);
        Some((substituted_params, substituted_result, effect))
    }

    pub(super) fn has_unresolved_callable_between(
        &self,
        stack: &[StackEntry],
        start: usize,
        end_exclusive: usize,
    ) -> bool {
        if start >= end_exclusive || start >= stack.len() {
            return false;
        }
        let end = end_exclusive.min(stack.len());
        for i in start..end {
            if self.is_unresolved_overloaded_callable_entry(&stack[i]) {
                return true;
            }
        }
        false
    }

    pub(super) fn unresolved_overloaded_entry_has_larger_arity(
        &mut self,
        stack: &[StackEntry],
        pos: usize,
    ) -> bool {
        if pos >= stack.len() {
            return false;
        }
        let entry = &stack[pos];
        if !self.is_unresolved_overloaded_callable_entry(entry) {
            return false;
        }
        let available_args = stack.len().saturating_sub(pos + 1);
        match &entry.expr.kind {
            HirExprKind::Var(name) => self.env.lookup_all_callables(name).iter().any(|b| match &b
                .kind
            {
                BindingKind::Func {
                    arity, captures, ..
                } => arity.saturating_sub(captures.len()) > available_args,
                _ => false,
            }),
            _ => false,
        }
    }

    pub(super) fn should_defer_overloaded_nullary_entry(
        &mut self,
        stack: &[StackEntry],
        pos: usize,
    ) -> bool {
        if pos >= stack.len() {
            return false;
        }
        let entry = &stack[pos];
        if !self.is_unresolved_overloaded_callable_entry(entry) {
            return false;
        }
        let has_nullary_overload = match &entry.expr.kind {
            HirExprKind::Var(name) => self.env.lookup_all_callables(name).iter().any(|b| match &b
                .kind
            {
                BindingKind::Func {
                    arity, captures, ..
                } => arity.saturating_sub(captures.len()) == 0,
                _ => false,
            }),
            _ => false,
        };
        if !has_nullary_overload {
            return false;
        }
        stack.iter().skip(pos + 1).any(|entry| {
            let rty = self.ctx.resolve_id(entry.ty);
            entry.auto_call && matches!(self.ctx.get(rty), TypeKind::Function { .. })
        })
    }

    pub(super) fn choose_callable_type_by_available_arity(
        &mut self,
        name: &str,
        available_args: usize,
    ) -> Option<(usize, TypeId)> {
        let callables = self.env.lookup_all_callables(name);
        if callables.len() <= 1 {
            return None;
        }
        let mut has_mixed_arity = false;
        let mut first_arity: Option<usize> = None;
        for b in &callables {
            if let BindingKind::Func { arity, .. } = b.kind {
                if first_arity.is_none() {
                    first_arity = Some(arity);
                } else if first_arity != Some(arity) {
                    has_mixed_arity = true;
                }
            }
        }
        // In a pure context, prefer pure overloads over impure ones.
        // When selecting by arity, a pure lower-arity overload beats an impure
        // higher-arity one to prevent false pure-call diagnostics from name collisions
        // across modules (e.g. math::add vs fenwick::add in a pure fold).
        let in_pure_context = matches!(self.current_effect, Effect::Pure);

        // Also proceed when arities are uniform but purity is mixed — e.g.
        // vec::with_capacity (pure) vs ringbuffer::with_capacity (impure) both
        // have arity 1.  In a pure context we must pick the pure variant to
        // avoid a spurious pure-call diagnostic before full overload resolution runs.
        let has_mixed_purity_among_applicable = in_pure_context && {
            let mut has_pure = false;
            let mut has_impure = false;
            for b in &callables {
                if let BindingKind::Func { arity, .. } = b.kind {
                    if arity <= available_args {
                        if matches!(
                            self.ctx.get(self.ctx.resolve_id(b.ty)),
                            TypeKind::Function {
                                effect: Effect::Pure,
                                ..
                            }
                        ) {
                            has_pure = true;
                        } else {
                            has_impure = true;
                        }
                    }
                }
            }
            has_pure && has_impure
        };
        if !has_mixed_arity && !has_mixed_purity_among_applicable {
            return None;
        }

        let mut best: Option<(usize, TypeId, bool)> = None; // (arity, ty, is_pure)
        for b in callables {
            if let BindingKind::Func { arity, .. } = b.kind {
                if arity > available_args {
                    continue;
                }
                let is_pure = matches!(
                    self.ctx.get(self.ctx.resolve_id(b.ty)),
                    TypeKind::Function {
                        effect: Effect::Pure,
                        ..
                    }
                );
                let should_replace = match &best {
                    None => true,
                    Some((_best_arity, _, best_is_pure)) if in_pure_context => {
                        // Pure candidate always beats impure; among same purity prefer higher arity
                        (is_pure && !best_is_pure)
                            || (is_pure == *best_is_pure && arity > *_best_arity)
                    }
                    Some((best_arity, _, _)) => arity > *best_arity,
                };
                if should_replace {
                    best = Some((arity, b.ty, is_pure));
                }
            }
        }
        best.map(|(arity, ty, _)| (arity, ty))
    }
}
