extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use crate::span::Span;
use crate::types::TypeCtx;

use super::borrow_call::{
    propagate_call_return_token, propagate_indirect_call_return_token,
    release_call_temporary_argument_tokens,
};
use super::borrow_scope::check_end_scope;
use super::borrow_state::BorrowTable;
use super::borrow_usage::{
    propagate_construct_borrow_tokens, propagate_match_bind_borrow_token,
    scan_borrow_binding_future, terminator_uses_place, BorrowBindingFuture,
};
use super::function_alias::{construct_function_alias_fields, FunctionAliasTable};
use super::model::{
    BorrowKind, BorrowState, BorrowStateEntry, Place, PlaceProjection, PlaceRoot, ResourceBlock,
    ResourceFunction, ResourceModule, ResourceOp, ResourceTerminator,
};
use super::report::{
    ResourceBorrowCheckDeferred, ResourceBorrowCheckReport, ResourceBorrowDiagnostic,
    ResourceBorrowFunctionCheck, ResourceBorrowOperation,
};
use super::summary::{compute_borrow_token_return_summaries, BorrowTokenReturnSummaryIndex};

pub fn check_resource_borrow_lifetimes(
    module: &ResourceModule,
    types: &TypeCtx,
) -> ResourceBorrowCheckReport {
    let mut functions = Vec::new();
    let mut diagnostics = Vec::new();
    let mut deferred = ResourceBorrowCheckDeferred::default();
    let summaries = compute_borrow_token_return_summaries(module, types);
    let summary_index = BorrowTokenReturnSummaryIndex::new(&summaries);

    for function in &module.functions {
        let mut engine = ResourceBorrowCheckEngine {
            function: function.name.as_str(),
            types,
            effect: function.effect,
            summaries: &summary_index,
            slot_writes: None,
            parameter_names: Vec::new(),
            diagnostics: Vec::new(),
            deferred: ResourceBorrowCheckDeferred::default(),
        };
        let final_borrows = engine.check_function(function);
        merge_borrow_deferred(&mut deferred, engine.deferred);
        diagnostics.extend(engine.diagnostics);
        functions.push(ResourceBorrowFunctionCheck {
            name: function.name.clone(),
            final_borrows,
            deferred: engine.deferred,
        });
    }

    ResourceBorrowCheckReport {
        functions,
        diagnostics,
        deferred,
    }
}

pub(super) struct ResourceBorrowCheckEngine<'a> {
    pub(super) function: &'a str,
    pub(super) types: &'a TypeCtx,
    pub(super) effect: crate::ast::Effect,
    pub(super) summaries: &'a BorrowTokenReturnSummaryIndex<'a>,
    pub(super) slot_writes: Option<Vec<super::borrow_slot::SlotWrite>>,
    pub(super) parameter_names: Vec<String>,
    pub(super) diagnostics: Vec<ResourceBorrowDiagnostic>,
    pub(super) deferred: ResourceBorrowCheckDeferred,
}

/// 分岐の末尾では、後続の文より先に分岐結果を読み出す。
/// 外側の継続への参照を保持し、命令ごとのリストの複製を避ける。
enum BorrowContinuation<'a> {
    End(Option<&'a ResourceTerminator>),
    Ops(&'a [ResourceOp], &'a BorrowContinuation<'a>),
    Value(&'a Place, &'a BorrowContinuation<'a>),
    Loop(
        &'a [ResourceOp],
        &'a [ResourceOp],
        &'a BorrowContinuation<'a>,
    ),
}

impl BorrowContinuation<'_> {
    fn keeps_borrow_binding(&self, binding: &super::borrow_state::BorrowBinding) -> bool {
        let mut current = self;
        loop {
            current = match current {
                Self::End(terminator) => {
                    return terminator.is_some_and(|t| terminator_uses_place(t, &binding.token));
                }
                Self::Loop(condition, body, parent) => {
                    if matches!(binding.token.root, PlaceRoot::Local(_)) {
                        for ops in [condition, body] {
                            match scan_borrow_binding_future(ops, binding) {
                                BorrowBindingFuture::Keep => return true,
                                BorrowBindingFuture::Ended => break,
                                BorrowBindingFuture::Unused => {}
                            }
                        }
                    }
                    parent
                }
                Self::Value(value, parent) => {
                    if super::place_utils::places_overlap(value, &binding.token) {
                        return true;
                    }
                    parent
                }
                Self::Ops(ops, parent) => match scan_borrow_binding_future(ops, binding) {
                    BorrowBindingFuture::Keep => return true,
                    BorrowBindingFuture::Ended => return false,
                    BorrowBindingFuture::Unused => parent,
                },
            };
        }
    }
}

impl ResourceBorrowCheckEngine<'_> {
    fn check_function(&mut self, function: &ResourceFunction) -> Vec<BorrowStateEntry> {
        self.parameter_names = function
            .params
            .iter()
            .map(|param| param.name.clone())
            .collect();
        let mut borrows = BorrowTable::for_parameters(function);
        let mut function_aliases = FunctionAliasTable::default();
        for block in &function.blocks {
            self.check_block(&mut borrows, &mut function_aliases, block);
        }
        borrows.into_entries()
    }

    fn check_block(
        &mut self,
        borrows: &mut BorrowTable,
        function_aliases: &mut FunctionAliasTable,
        block: &ResourceBlock,
    ) {
        self.check_ops_with_terminator(
            borrows,
            function_aliases,
            &block.ops,
            Some(&block.terminator),
        );
        match &block.terminator {
            ResourceTerminator::Return { value, span } => {
                let continuation = BorrowContinuation::End(Some(&block.terminator));
                self.release_dead_borrow_tokens(borrows, &[], &continuation);
                if let Some(value) = value {
                    self.check_return_escape(borrows, value, *span);
                }
            }
            ResourceTerminator::Unreachable { .. } | ResourceTerminator::RawBody { .. } => {}
        }
    }

    pub(super) fn check_ops_with_terminator(
        &mut self,
        borrows: &mut BorrowTable,
        function_aliases: &mut FunctionAliasTable,
        ops: &[ResourceOp],
        terminator: Option<&ResourceTerminator>,
    ) {
        let continuation = BorrowContinuation::End(terminator);
        self.check_ops_with_continuation(borrows, function_aliases, ops, &continuation);
    }

    fn check_ops_with_continuation<'op>(
        &mut self,
        borrows: &mut BorrowTable,
        function_aliases: &mut FunctionAliasTable,
        ops: &'op [ResourceOp],
        continuation: &BorrowContinuation<'op>,
    ) {
        for (index, op) in ops.iter().enumerate() {
            if !matches!(op, ResourceOp::EndScope { .. }) {
                self.release_dead_borrow_tokens(borrows, &ops[index..], continuation);
            }
            let nested_continuation = BorrowContinuation::Ops(&ops[index + 1..], continuation);
            self.check_op(borrows, function_aliases, op, &nested_continuation);
        }
    }

    fn release_dead_borrow_tokens(
        &self,
        borrows: &mut BorrowTable,
        future_ops: &[ResourceOp],
        continuation: &BorrowContinuation<'_>,
    ) {
        borrows.release_tokens_not_used_by(|binding| {
            match scan_borrow_binding_future(future_ops, binding) {
                BorrowBindingFuture::Keep => true,
                BorrowBindingFuture::Ended => false,
                BorrowBindingFuture::Unused => continuation.keeps_borrow_binding(binding),
            }
        });
    }

    fn check_value_path(
        &mut self,
        borrows: &mut BorrowTable,
        aliases: &mut FunctionAliasTable,
        ops: &[ResourceOp],
        value: &Place,
        output: &Place,
        continuation: &BorrowContinuation<'_>,
    ) {
        self.check_ops_with_continuation(
            borrows,
            aliases,
            ops,
            &BorrowContinuation::Value(value, continuation),
        );
        borrows.copy_or_move_token_tree(value, output, self.types.is_copy(value.ty));
        aliases.copy_alias(value, output);
    }

    fn check_op(
        &mut self,
        borrows: &mut BorrowTable,
        function_aliases: &mut FunctionAliasTable,
        op: &ResourceOp,
        continuation: &BorrowContinuation<'_>,
    ) {
        match op {
            ResourceOp::DeclareLocal {
                place, initializer, ..
            } => {
                if let Some(initializer) = initializer {
                    borrows.copy_or_move_token_tree(initializer, place, false);
                    function_aliases.copy_alias(initializer, place);
                }
            }
            ResourceOp::Read {
                source,
                output,
                span,
            } => {
                let is_copy = self.types.is_copy(source.ty);
                borrows.read(source, output, is_copy);
                if is_copy {
                    self.check_source_read(borrows, source, *span);
                } else {
                    self.check_source_exclusive(
                        borrows,
                        source,
                        ResourceBorrowOperation::Move,
                        *span,
                    );
                }
                function_aliases.copy_alias(source, output);
            }
            ResourceOp::Assign {
                target,
                value,
                span,
            } => {
                self.check_source_exclusive(
                    borrows,
                    target,
                    ResourceBorrowOperation::Assign,
                    *span,
                );
                if self.effect == crate::ast::Effect::Pure {
                    if let Some(index) = borrows.deref_parameter(target) {
                        self.diagnostics
                            .push(ResourceBorrowDiagnostic::MutatesInput {
                                function: self.function.into(),
                                parameter: self.parameter_names[index].clone(),
                                span: *span,
                            });
                    }
                }
                let assign =
                    |borrows: &mut BorrowTable, aliases: &mut FunctionAliasTable, place: &Place| {
                        borrows.overwrite(place);
                        borrows.copy_or_move_token_tree(value, place, false);
                        aliases.copy_alias(value, place);
                    };
                let targets = borrows.deref_targets(target);
                if targets.len() <= 1 {
                    assign(borrows, function_aliases, targets.first().unwrap_or(target));
                } else {
                    // 一度の代入で更新する参照先は一つだけである。他の候補の借用は維持する。
                    let mut paths = Vec::new();
                    let mut aliases = Vec::new();
                    for target in targets {
                        let mut path = borrows.clone();
                        let mut path_aliases = function_aliases.clone();
                        assign(&mut path, &mut path_aliases, &target);
                        paths.push(path);
                        aliases.push(path_aliases);
                    }
                    *borrows = BorrowTable::merge_paths(&paths);
                    *function_aliases = FunctionAliasTable::merge_paths(&aliases);
                }
            }
            ResourceOp::Borrow {
                source,
                output,
                kind,
                span,
                ..
            } => {
                if super::borrow_slot::is_slot(source) {
                    let targets = borrows.deref_targets(source);
                    if !targets.is_empty() {
                        for target in targets {
                            self.start_borrow(borrows, &target, output, *kind, *span);
                        }
                        return;
                    }
                }
                self.start_borrow(borrows, source, output, *kind, *span);
            }
            ResourceOp::Move {
                source,
                output,
                span,
            } => {
                borrows.copy_or_move_token_tree(source, output, false);
                self.check_source_exclusive(borrows, source, ResourceBorrowOperation::Move, *span);
                function_aliases.copy_alias(source, output);
            }
            ResourceOp::Drop { place, span } => {
                borrows.release_token_tree(place);
                self.check_source_exclusive(borrows, place, ResourceBorrowOperation::Drop, *span);
            }
            ResourceOp::EndScope {
                locals,
                result,
                span,
            } => self.end_scope(borrows, locals, result.as_ref(), *span),
            ResourceOp::Branch {
                output,
                then_ops,
                then_value,
                else_ops,
                else_value,
                ..
            } => {
                let mut then_borrows = borrows.clone();
                let mut else_borrows = borrows.clone();
                let mut then_function_aliases = function_aliases.clone();
                let mut else_function_aliases = function_aliases.clone();
                self.check_value_path(
                    &mut then_borrows,
                    &mut then_function_aliases,
                    then_ops,
                    then_value,
                    output,
                    continuation,
                );
                self.check_value_path(
                    &mut else_borrows,
                    &mut else_function_aliases,
                    else_ops,
                    else_value,
                    output,
                    continuation,
                );
                *borrows = BorrowTable::merge_paths(&[then_borrows, else_borrows]);
                *function_aliases = FunctionAliasTable::merge_paths(&[
                    then_function_aliases,
                    else_function_aliases,
                ]);
            }
            ResourceOp::Loop {
                condition_ops,
                body_ops,
                ..
            } => {
                self.check_loop(
                    borrows,
                    function_aliases,
                    condition_ops,
                    body_ops,
                    continuation,
                );
            }
            ResourceOp::Match { arms, output, .. } => {
                let mut arm_paths = Vec::new();
                let mut function_alias_paths = Vec::new();
                for arm in arms {
                    let mut arm_borrows = borrows.clone();
                    let mut arm_function_aliases = function_aliases.clone();
                    propagate_match_bind_borrow_token(&mut arm_borrows, op, arm);
                    self.check_value_path(
                        &mut arm_borrows,
                        &mut arm_function_aliases,
                        &arm.ops,
                        &arm.value,
                        output,
                        continuation,
                    );
                    arm_paths.push(arm_borrows);
                    function_alias_paths.push(arm_function_aliases);
                }
                if !arm_paths.is_empty() {
                    *borrows = BorrowTable::merge_paths(&arm_paths);
                    *function_aliases = FunctionAliasTable::merge_paths(&function_alias_paths);
                }
            }
            ResourceOp::FunctionValue {
                output,
                identity,
                value_kind,
                ..
            } => {
                function_aliases.set_alias(output, identity.clone(), *value_kind);
            }
            ResourceOp::Call {
                output,
                target,
                args,
                span,
                ..
            } => {
                propagate_call_return_token(borrows, self, *span, output, target, args);
                release_call_temporary_argument_tokens(borrows, output, args);
            }
            ResourceOp::IndirectCall {
                output,
                callee,
                args,
                span,
                ..
            } => {
                propagate_indirect_call_return_token(
                    borrows,
                    function_aliases,
                    self,
                    *span,
                    output,
                    callee,
                    args,
                );
                release_call_temporary_argument_tokens(borrows, output, args);
            }
            ResourceOp::Expr { .. }
            | ResourceOp::CallEffect { .. }
            | ResourceOp::RawMemory { .. }
            | ResourceOp::RawAddressAlias { .. }
            | ResourceOp::RawAddressView { .. }
            | ResourceOp::StorageOrigin { .. } => {}
            ResourceOp::CollectionSlotLifecycle { target, event, span } => {
                self.check_slot_event(borrows, target, *event, *span);
            }
            ResourceOp::CollectionStorageRelocate { old_storage, new_storage, span } => {
                self.check_slot_write(borrows, old_storage, ResourceBorrowOperation::Move, *span);
                self.check_slot_write(borrows, new_storage, ResourceBorrowOperation::Assign, *span);
            }
            ResourceOp::CollectionSlotDropTraversal { storage, span, .. } => {
                self.check_slot_write(borrows, storage, ResourceBorrowOperation::Drop, *span);
            }
            ResourceOp::CollectionSlotTransformRange { source_storage, output_storage, span, .. } => {
                self.check_slot_write(borrows, source_storage, ResourceBorrowOperation::Move, *span);
                self.check_slot_write(borrows, output_storage, ResourceBorrowOperation::Assign, *span);
            }
            ResourceOp::Construct {
                output,
                kind,
                inputs,
                ..
            } => {
                propagate_construct_borrow_tokens(borrows, output, kind, inputs);
                construct_function_alias_fields(function_aliases, output, kind, inputs);
            }
        }
    }

    /// 条件の評価後には、ループを脱出する経路と本体を実行する経路がある。
    /// 本体末尾の局所変数を先頭へ戻し、参照の起点と呼び出し先が確定するまで合流する。
    fn check_loop(
        &mut self,
        borrows: &mut BorrowTable,
        aliases: &mut FunctionAliasTable,
        condition: &[ResourceOp],
        body: &[ResourceOp],
        continuation: &BorrowContinuation<'_>,
    ) {
        let repeat = BorrowContinuation::Loop(condition, body, continuation);
        let first_diagnostic = self.diagnostics.len();
        let deferred = self.deferred;
        loop {
            let mut exit = borrows.clone();
            let mut exit_aliases = aliases.clone();
            self.check_ops_with_continuation(&mut exit, &mut exit_aliases, condition, &repeat);
            let mut next = exit.clone();
            let mut next_aliases = exit_aliases.clone();
            self.check_ops_with_continuation(&mut next, &mut next_aliases, body, &repeat);
            next.release_tokens_not_used_by(|binding| {
                matches!(binding.token.root, PlaceRoot::Local(_))
                    && repeat.keeps_borrow_binding(binding)
            });
            next_aliases.retain_locals();
            let merged_aliases = FunctionAliasTable::merge_path_refs(&[aliases, &next_aliases]);
            if !next.has_new_bindings(borrows) && *aliases == merged_aliases {
                *borrows = exit;
                *aliases = exit_aliases;
                break;
            }
            *borrows = BorrowTable::merge_paths(&[core::mem::take(borrows), next]);
            *aliases = merged_aliases;
            self.diagnostics.truncate(first_diagnostic);
            self.deferred = deferred;
        }
    }

    fn start_borrow(
        &mut self,
        borrows: &mut BorrowTable,
        source: &Place,
        output: &Place,
        kind: BorrowKind,
        span: Span,
    ) {
        let active = borrows
            .unique_state_overlapping(source)
            .or_else(|| borrows.active_reborrow(source))
            .or_else(|| borrows.active_state_overlapping(source));
        match (kind, active) {
            (BorrowKind::Shared, Some(active @ BorrowState::Unique { .. })) => {
                let borrowed_at = borrows.conflicting_origins(source, &active);
                self.push_conflict(
                    ResourceBorrowOperation::SharedBorrow,
                    source,
                    active,
                    span,
                    borrowed_at,
                );
            }
            (
                BorrowKind::Unique,
                Some(active @ (BorrowState::Shared { .. } | BorrowState::Unique { .. })),
            ) => {
                let borrowed_at = borrows.conflicting_origins(source, &active);
                self.push_conflict(
                    ResourceBorrowOperation::UniqueBorrow,
                    source,
                    active,
                    span,
                    borrowed_at,
                );
            }
            _ => {
                if !borrows.reborrow(source, output, kind) {
                    borrows.borrow(source, output, kind, span);
                }
            }
        }
    }

    fn check_source_read(&mut self, borrows: &BorrowTable, place: &Place, span: Span) {
        if let Some(active @ BorrowState::Unique { .. }) = borrows
            .unique_state_overlapping(place)
            .or_else(|| borrows.active_reborrow(place))
        {
            let borrowed_at = borrows.conflicting_origins(place, &active);
            self.push_conflict(ResourceBorrowOperation::Read, place, active, span, borrowed_at);
        }
    }

    fn check_return_escape(&mut self, borrows: &BorrowTable, place: &Place, span: Span) {
        for binding in borrows.bindings_overlapping_token(place) {
            if binding.parameter.is_some() || self.borrow_source_can_escape_return(&binding.source)
            {
                continue;
            }
            let active = borrows.state(&binding.source);
            if matches!(
                active,
                BorrowState::Shared { .. } | BorrowState::Unique { .. }
            ) {
                self.push_conflict(
                    ResourceBorrowOperation::ReturnValue,
                    &binding.token,
                    active,
                    span,
                    binding.origin.into_iter().collect(),
                );
            }
        }
    }

    fn borrow_source_can_escape_return(&self, source: &Place) -> bool {
        let PlaceRoot::Local(name) = &source.root else {
            return false;
        };
        if source
            .projections
            .iter()
            .any(|projection| matches!(projection, PlaceProjection::StorageOffset(_)))
        {
            return false;
        }
        self.parameter_names.iter().any(|param| param == name)
            && source
                .projections
                .first()
                .is_some_and(|projection| matches!(projection, PlaceProjection::Deref))
    }

    fn check_source_exclusive(
        &mut self,
        borrows: &BorrowTable,
        place: &Place,
        operation: ResourceBorrowOperation,
        span: Span,
    ) {
        // 可変参照を経由した代入は、その参照に与えられた書き込み権限を使う。
        // 参照の再代入では、参照先の借用と参照変数の借用を区別する。
        let active = if operation == ResourceBorrowOperation::Assign {
            borrows.active_state_overlapping(place).or_else(|| {
                if place.projections.contains(&PlaceProjection::Deref) {
                    borrows.active_reborrow(place)
                } else {
                    None
                }
            })
        } else {
            borrows
                .active_state_for_deref_access(place)
                .or_else(|| borrows.active_state_overlapping(place))
                .or_else(|| borrows.active_reborrow(place))
        };
        match active {
            Some(active @ (BorrowState::Shared { .. } | BorrowState::Unique { .. })) => {
                let borrowed_at = borrows.conflicting_origins(place, &active);
                self.push_conflict(operation, place, active, span, borrowed_at);
            }
            Some(BorrowState::Unborrowed | BorrowState::Released) | None => {}
        }
    }

    pub(super) fn push_conflict(
        &mut self,
        operation: ResourceBorrowOperation,
        place: &Place,
        active: BorrowState,
        span: Span,
        borrowed_at: Vec<Span>,
    ) {
        self.diagnostics
            .push(ResourceBorrowDiagnostic::BorrowConflict {
                function: String::from(self.function),
                operation,
                place: place.clone(),
                active,
                borrowed_at,
                span,
            });
    }

    fn end_scope(
        &mut self,
        borrows: &mut BorrowTable,
        locals: &[Place],
        result: Option<&Place>,
        span: Span,
    ) {
        check_end_scope(
            self.function,
            &mut self.diagnostics,
            borrows,
            locals,
            result,
            span,
        );
    }
}

fn merge_borrow_deferred(
    target: &mut ResourceBorrowCheckDeferred,
    source: ResourceBorrowCheckDeferred,
) {
    target.branch_merges += source.branch_merges;
    target.loop_merges += source.loop_merges;
    target.match_merges += source.match_merges;
}
