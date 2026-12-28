extern crate alloc;

use alloc::{string::String, vec::Vec};

use crate::{ast::Effect, span::Span, types::TypeCtx};

use super::effect_checked_memptr::{record_pointer_origin, seed_checked_pointer_input};
use super::effect_counts::ResourceEffectCounts;
use super::effect_diagnostic::{ResourceEffectBoundaryDiagnostic, ResourceEffectCallKind};
use super::effect_identity::{
    construct_pointer_alias_fields, construct_raw_identity_fields, copy_pointer_alias,
    move_pointer_alias, raw_memory_op_produces_identity, RawIdentityOrigin, RawIdentityTable,
};
use super::effect_match::copy_match_payload_bind_identity;
use super::effect_pointer_alias::RawPointerAliasTable;
use super::effect_raw_memory_identity::RawMemoryIdentityTable;
use super::effect_region_input::RegionInputs;
use super::effect_summary::{RawIdentityReturnSummaryIndex, RawPointerReturnSummaryIndex};
use super::function_alias::{construct_function_alias_fields, FunctionAliasTable};
use super::model::{
    EffectOp, Place, PrivateCacheOp, PrivateEffectRegion, RawAddressAliasKind, RawAddressViewKind,
    RawMemoryOp, ResourceBlock, ResourceExprKind, ResourceFunction, ResourceOp, ResourceTerminator,
};
use super::place_utils::{raw_address_view_candidate_bases, reference_target_place};
use super::private_cache_mask::PrivateCacheMaskProofIndex;
use super::private_cache_taint::{
    construct_private_cache_taint_fields, PrivateCacheRegionTaintTable,
};

pub(super) struct ResourceEffectBoundaryEngine<'a> {
    pub(super) function: &'a str,
    pub(super) effect: Effect,
    pub(super) summaries: &'a RawIdentityReturnSummaryIndex<'a>,
    pub(super) pointer_summaries: &'a RawPointerReturnSummaryIndex<'a>,
    pub(super) types: Option<&'a TypeCtx>,
    pub(super) track_alloc_identities: bool,
    pub(super) propagate_return_provenance: bool,
    pub(super) region_inputs: Option<&'a mut RegionInputs>,
    pub(super) private_cache_mask_proofs: &'a PrivateCacheMaskProofIndex,
    pub(super) diagnostics: Vec<ResourceEffectBoundaryDiagnostic>,
    pub(super) counts: ResourceEffectCounts,
}

impl ResourceEffectBoundaryEngine<'_> {
    pub(super) fn check_function(&mut self, function: &ResourceFunction, proven_regions: &[usize]) {
        let mut identities = RawIdentityTable::default();
        if let Some(types) = self.types.filter(|_| self.propagate_return_provenance) {
            for (index, param) in function.params.iter().enumerate() {
                seed_checked_pointer_input(
                    types,
                    &mut identities,
                    &param.place,
                    index,
                    function.span,
                    proven_regions.contains(&index),
                );
            }
        }
        let mut pointer_aliases = RawPointerAliasTable::default();
        let mut function_aliases = FunctionAliasTable::default();
        let mut raw_memory_identities = RawMemoryIdentityTable::default();
        let mut private_cache_taints = PrivateCacheRegionTaintTable::default();
        for block in &function.blocks {
            self.check_block(
                &mut identities,
                &mut pointer_aliases,
                &mut function_aliases,
                &mut raw_memory_identities,
                &mut private_cache_taints,
                block,
            );
        }
    }

    fn check_block(
        &mut self,
        identities: &mut RawIdentityTable,
        pointer_aliases: &mut RawPointerAliasTable,
        function_aliases: &mut FunctionAliasTable,
        raw_memory_identities: &mut RawMemoryIdentityTable,
        private_cache_taints: &mut PrivateCacheRegionTaintTable,
        block: &ResourceBlock,
    ) {
        self.check_ops(
            identities,
            pointer_aliases,
            function_aliases,
            raw_memory_identities,
            private_cache_taints,
            &block.ops,
        );
        match &block.terminator {
            ResourceTerminator::Return { value, span } => {
                if let Some(value) = value {
                    self.report_private_cache_region_escape(private_cache_taints, value, *span);
                }
            }
            ResourceTerminator::Unreachable { .. } | ResourceTerminator::RawBody { .. } => {}
        }
    }

    pub(super) fn check_ops(
        &mut self,
        identities: &mut RawIdentityTable,
        pointer_aliases: &mut RawPointerAliasTable,
        function_aliases: &mut FunctionAliasTable,
        raw_memory_identities: &mut RawMemoryIdentityTable,
        private_cache_taints: &mut PrivateCacheRegionTaintTable,
        ops: &[ResourceOp],
    ) {
        for op in ops {
            self.check_op(
                identities,
                pointer_aliases,
                function_aliases,
                raw_memory_identities,
                private_cache_taints,
                op,
            );
        }
    }

    fn check_op(
        &mut self,
        identities: &mut RawIdentityTable,
        pointer_aliases: &mut RawPointerAliasTable,
        function_aliases: &mut FunctionAliasTable,
        raw_memory_identities: &mut RawMemoryIdentityTable,
        private_cache_taints: &mut PrivateCacheRegionTaintTable,
        op: &ResourceOp,
    ) {
        if !self.propagate_return_provenance {
            self.check_op_without_raw_provenance(op);
            return;
        }
        match op {
            ResourceOp::CallEffect { effect, span } => self.check_effect(effect, *span),
            ResourceOp::RawMemory {
                operation,
                output,
                args,
                span,
            } => {
                self.report_raw_memory_boundary_use(*operation, *span);
                if self.track_alloc_identities && raw_memory_op_produces_identity(operation) {
                    identities.mark(output, *operation, *span);
                }
                if raw_memory_op_produces_identity(operation) {
                    pointer_aliases.mark(output);
                }
                self.apply_raw_memory_identity_effect(
                    identities,
                    pointer_aliases,
                    raw_memory_identities,
                    operation,
                    *span,
                    output,
                    args,
                );
            }
            ResourceOp::DeclareLocal {
                place, initializer, ..
            } => {
                if let Some(initializer) = initializer {
                    identities.copy_identity(initializer, place);
                    copy_pointer_alias(pointer_aliases, raw_memory_identities, initializer, place);
                    function_aliases.copy_alias(initializer, place);
                    private_cache_taints.copy_taint(initializer, place);
                }
            }
            ResourceOp::Read { source, output, .. } => {
                identities.copy_identity(source, output);
                copy_pointer_alias(pointer_aliases, raw_memory_identities, source, output);
                function_aliases.copy_alias(source, output);
                private_cache_taints.copy_taint(source, output);
            }
            ResourceOp::Move { source, output, .. } => {
                if self.types.is_some_and(|types| types.is_copy(source.ty)) {
                    identities.copy_identity(source, output);
                    copy_pointer_alias(pointer_aliases, raw_memory_identities, source, output);
                    private_cache_taints.copy_taint(source, output);
                } else {
                    identities.move_identity(source, output);
                    move_pointer_alias(pointer_aliases, raw_memory_identities, source, output);
                    private_cache_taints.move_taint(source, output);
                }
                function_aliases.copy_alias(source, output);
            }
            ResourceOp::Borrow { source, output, .. } => {
                let target = reference_target_place(output, source.ty);
                identities.copy_identity(source, &target);
                copy_pointer_alias(pointer_aliases, raw_memory_identities, source, &target);
                function_aliases.copy_alias(source, &target);
                private_cache_taints.copy_taint(source, output);
                private_cache_taints.copy_taint(source, &target);
            }
            ResourceOp::RawAddressAlias {
                source,
                target,
                kind,
                span,
            } => {
                self.report_raw_address_alias_boundary_use(*kind, *span);
                identities.copy_identity(source, target);
                copy_pointer_alias(pointer_aliases, raw_memory_identities, source, target);
                if self.track_alloc_identities && *kind == RawAddressAliasKind::InternalHelper {
                    record_pointer_origin(identities, pointer_aliases, target);
                }
                private_cache_taints.copy_taint(source, target);
            }
            ResourceOp::RawAddressView {
                source,
                target,
                kind,
                span,
            } => {
                self.report_raw_address_view_boundary_use(*kind, *span);
                identities.clear(target);
                for candidate in raw_address_view_candidate_bases(source) {
                    identities.merge_identity(&candidate, target);
                    private_cache_taints.merge_taint(&candidate, target);
                }
                copy_pointer_alias(pointer_aliases, raw_memory_identities, source, target);
            }
            ResourceOp::StorageOrigin { .. } => {}
            ResourceOp::Assign { target, value, .. } => {
                identities.copy_identity(value, target);
                copy_pointer_alias(pointer_aliases, raw_memory_identities, value, target);
                function_aliases.copy_alias(value, target);
                private_cache_taints.copy_taint(value, target);
            }
            ResourceOp::Construct {
                output,
                kind,
                inputs,
                ..
            } => {
                identities.clear(output);
                construct_raw_identity_fields(identities, output, kind, inputs);
                construct_pointer_alias_fields(
                    pointer_aliases,
                    raw_memory_identities,
                    output,
                    kind,
                    inputs,
                );
                construct_function_alias_fields(function_aliases, output, kind, inputs);
                construct_private_cache_taint_fields(private_cache_taints, output, kind, inputs);
            }
            ResourceOp::Call {
                output,
                target,
                args,
                effect,
                span,
                ..
            } => {
                if let (Some(types), Some(inputs)) = (self.types, self.region_inputs.as_deref_mut()) {
                    inputs.record_call(types, self.function, target, args, identities);
                }
                self.mark_private_cache_call_output(private_cache_taints, output, effect);
                self.report_unproven_checked_mem_ptr_access(
                    identities,
                    pointer_aliases,
                    effect,
                    args,
                    *span,
                );
                self.copy_call_return_identity(identities, output, target, args);
                self.copy_call_return_pointer_alias(
                    pointer_aliases,
                    raw_memory_identities,
                    output,
                    target,
                    args,
                );
            }
            ResourceOp::IndirectCall {
                output,
                callee,
                args,
                ..
            } => {
                self.copy_indirect_call_return_identity(
                    identities,
                    function_aliases,
                    output,
                    callee,
                    args,
                );
                self.copy_indirect_call_return_pointer_alias(
                    pointer_aliases,
                    raw_memory_identities,
                    output,
                    callee,
                    args,
                    function_aliases,
                );
            }
            ResourceOp::Branch {
                output,
                then_ops,
                then_value,
                else_ops,
                else_value,
                ..
            } => {
                let mut then_identities = identities.clone();
                let mut else_identities = identities.clone();
                let mut then_pointer_aliases = pointer_aliases.clone();
                let mut else_pointer_aliases = pointer_aliases.clone();
                let mut then_function_aliases = function_aliases.clone();
                let mut else_function_aliases = function_aliases.clone();
                let mut then_raw_memory_identities = raw_memory_identities.clone();
                let mut else_raw_memory_identities = raw_memory_identities.clone();
                let mut then_private_cache_taints = private_cache_taints.clone();
                let mut else_private_cache_taints = private_cache_taints.clone();
                self.check_ops(
                    &mut then_identities,
                    &mut then_pointer_aliases,
                    &mut then_function_aliases,
                    &mut then_raw_memory_identities,
                    &mut then_private_cache_taints,
                    then_ops,
                );
                self.check_ops(
                    &mut else_identities,
                    &mut else_pointer_aliases,
                    &mut else_function_aliases,
                    &mut else_raw_memory_identities,
                    &mut else_private_cache_taints,
                    else_ops,
                );
                then_identities.copy_identity(then_value, output);
                else_identities.copy_identity(else_value, output);
                copy_pointer_alias(
                    &mut then_pointer_aliases,
                    &mut then_raw_memory_identities,
                    then_value,
                    output,
                );
                copy_pointer_alias(
                    &mut else_pointer_aliases,
                    &mut else_raw_memory_identities,
                    else_value,
                    output,
                );
                then_function_aliases.copy_alias(then_value, output);
                else_function_aliases.copy_alias(else_value, output);
                then_private_cache_taints.copy_taint(then_value, output);
                else_private_cache_taints.copy_taint(else_value, output);
                *identities = RawIdentityTable::merge_paths(&[then_identities, else_identities]);
                *pointer_aliases = RawPointerAliasTable::merge_paths(&[
                    then_pointer_aliases,
                    else_pointer_aliases,
                ]);
                *function_aliases = FunctionAliasTable::merge_paths(&[
                    then_function_aliases,
                    else_function_aliases,
                ]);
                *raw_memory_identities = RawMemoryIdentityTable::merge_paths(&[
                    then_raw_memory_identities,
                    else_raw_memory_identities,
                ]);
                *private_cache_taints = PrivateCacheRegionTaintTable::merge_paths(&[
                    then_private_cache_taints,
                    else_private_cache_taints,
                ]);
            }
            ResourceOp::Loop {
                condition_ops,
                body_ops,
                ..
            } => {
                let mut condition_identities = identities.clone();
                let mut condition_pointer_aliases = pointer_aliases.clone();
                let mut condition_function_aliases = function_aliases.clone();
                let mut condition_raw_memory_identities = raw_memory_identities.clone();
                let mut condition_private_cache_taints = private_cache_taints.clone();
                self.check_ops(
                    &mut condition_identities,
                    &mut condition_pointer_aliases,
                    &mut condition_function_aliases,
                    &mut condition_raw_memory_identities,
                    &mut condition_private_cache_taints,
                    condition_ops,
                );
                let mut body_identities = condition_identities.clone();
                let mut body_pointer_aliases = condition_pointer_aliases.clone();
                let mut body_function_aliases = condition_function_aliases.clone();
                let mut body_raw_memory_identities = condition_raw_memory_identities.clone();
                let mut body_private_cache_taints = condition_private_cache_taints.clone();
                self.check_ops(
                    &mut body_identities,
                    &mut body_pointer_aliases,
                    &mut body_function_aliases,
                    &mut body_raw_memory_identities,
                    &mut body_private_cache_taints,
                    body_ops,
                );
                *identities =
                    RawIdentityTable::merge_paths(&[condition_identities, body_identities]);
                *pointer_aliases = RawPointerAliasTable::merge_paths(&[
                    condition_pointer_aliases,
                    body_pointer_aliases,
                ]);
                *function_aliases = FunctionAliasTable::merge_paths(&[
                    condition_function_aliases,
                    body_function_aliases,
                ]);
                *raw_memory_identities = RawMemoryIdentityTable::merge_paths(&[
                    condition_raw_memory_identities,
                    body_raw_memory_identities,
                ]);
                *private_cache_taints = PrivateCacheRegionTaintTable::merge_paths(&[
                    condition_private_cache_taints,
                    body_private_cache_taints,
                ]);
            }
            ResourceOp::Match {
                output,
                scrutinee,
                arms,
                ..
            } => {
                let mut arm_paths = Vec::new();
                let mut pointer_alias_paths = Vec::new();
                let mut function_alias_paths = Vec::new();
                let mut raw_memory_identity_paths = Vec::new();
                let mut private_cache_taint_paths = Vec::new();
                for arm in arms {
                    let mut arm_identities = identities.clone();
                    let mut arm_pointer_aliases = pointer_aliases.clone();
                    let mut arm_function_aliases = function_aliases.clone();
                    let mut arm_raw_memory_identities = raw_memory_identities.clone();
                    let mut arm_private_cache_taints = private_cache_taints.clone();
                    copy_match_payload_bind_identity(
                        &mut arm_identities,
                        &mut arm_pointer_aliases,
                        &mut arm_function_aliases,
                        &mut arm_raw_memory_identities,
                        scrutinee,
                        arm,
                    );
                    self.check_ops(
                        &mut arm_identities,
                        &mut arm_pointer_aliases,
                        &mut arm_function_aliases,
                        &mut arm_raw_memory_identities,
                        &mut arm_private_cache_taints,
                        &arm.ops,
                    );
                    arm_identities.copy_identity(&arm.value, output);
                    copy_pointer_alias(
                        &mut arm_pointer_aliases,
                        &mut arm_raw_memory_identities,
                        &arm.value,
                        output,
                    );
                    arm_function_aliases.copy_alias(&arm.value, output);
                    arm_private_cache_taints.copy_taint(&arm.value, output);
                    arm_paths.push(arm_identities);
                    pointer_alias_paths.push(arm_pointer_aliases);
                    function_alias_paths.push(arm_function_aliases);
                    raw_memory_identity_paths.push(arm_raw_memory_identities);
                    private_cache_taint_paths.push(arm_private_cache_taints);
                }
                if !arm_paths.is_empty() {
                    *identities = RawIdentityTable::merge_paths(&arm_paths);
                    *pointer_aliases = RawPointerAliasTable::merge_paths(&pointer_alias_paths);
                    *function_aliases = FunctionAliasTable::merge_paths(&function_alias_paths);
                    *raw_memory_identities =
                        RawMemoryIdentityTable::merge_paths(&raw_memory_identity_paths);
                    *private_cache_taints =
                        PrivateCacheRegionTaintTable::merge_paths(&private_cache_taint_paths);
                }
            }
            ResourceOp::FunctionValue {
                output,
                identity,
                value_kind,
                effect,
                span,
                ..
            } => {
                if let Some(inputs) = self.region_inputs.as_deref_mut() {
                    inputs.record_function_value(identity.symbol());
                }
                self.check_function_value_boundary(effect, *span);
                function_aliases.set_alias(output, identity.clone(), *value_kind);
            }
            ResourceOp::Expr {
                kind: ResourceExprKind::LiteralI32(value),
                output,
                ty,
                ..
            } => {
                let literal = Place::i32_constant(*value, *ty);
                copy_pointer_alias(pointer_aliases, raw_memory_identities, &literal, output);
            }
            ResourceOp::Expr { .. }
            | ResourceOp::Drop { .. }
            | ResourceOp::EndScope { .. }
            | ResourceOp::CollectionSlotLifecycle { .. }
            | ResourceOp::CollectionStorageRelocate { .. }
            | ResourceOp::CollectionSlotDropTraversal { .. }
            | ResourceOp::CollectionSlotTransformRange { .. } => {}
        }
    }

    fn mark_private_cache_call_output(
        &self,
        private_cache_taints: &mut PrivateCacheRegionTaintTable,
        output: &Place,
        effect: &EffectOp,
    ) {
        if let EffectOp::PrivateCache {
            operation: PrivateCacheOp::Create,
            region,
        } = effect
        {
            private_cache_taints.mark(output, *region);
        }
    }

    fn check_op_without_raw_provenance(&mut self, op: &ResourceOp) {
        match op {
            ResourceOp::CallEffect { effect, span } => self.check_effect(effect, *span),
            ResourceOp::RawMemory {
                operation, span, ..
            } => {
                self.report_raw_memory_boundary_use(*operation, *span);
            }
            ResourceOp::RawAddressView { kind, span, .. } => {
                self.report_raw_address_view_boundary_use(*kind, *span);
            }
            ResourceOp::Branch {
                then_ops, else_ops, ..
            } => {
                for op in then_ops {
                    self.check_op_without_raw_provenance(op);
                }
                for op in else_ops {
                    self.check_op_without_raw_provenance(op);
                }
            }
            ResourceOp::Loop {
                condition_ops,
                body_ops,
                ..
            } => {
                for op in condition_ops {
                    self.check_op_without_raw_provenance(op);
                }
                for op in body_ops {
                    self.check_op_without_raw_provenance(op);
                }
            }
            ResourceOp::Match { arms, .. } => {
                for arm in arms {
                    for op in &arm.ops {
                        self.check_op_without_raw_provenance(op);
                    }
                }
            }
            ResourceOp::FunctionValue { effect, span, .. } => {
                self.check_function_value_boundary(effect, *span);
            }
            ResourceOp::Call { .. }
            | ResourceOp::IndirectCall { .. }
            | ResourceOp::Expr { .. }
            | ResourceOp::DeclareLocal { .. }
            | ResourceOp::Read { .. }
            | ResourceOp::Assign { .. }
            | ResourceOp::Borrow { .. }
            | ResourceOp::Move { .. }
            | ResourceOp::Drop { .. }
            | ResourceOp::EndScope { .. }
            | ResourceOp::StorageOrigin { .. }
            | ResourceOp::CollectionSlotLifecycle { .. }
            | ResourceOp::CollectionStorageRelocate { .. }
            | ResourceOp::CollectionSlotDropTraversal { .. }
            | ResourceOp::CollectionSlotTransformRange { .. }
            | ResourceOp::Construct { .. } => {}
            ResourceOp::RawAddressAlias { kind, span, .. } => {
                self.report_raw_address_alias_boundary_use(*kind, *span);
            }
        }
    }

    fn apply_raw_memory_identity_effect(
        &self,
        identities: &mut RawIdentityTable,
        pointer_aliases: &RawPointerAliasTable,
        raw_memory_identities: &mut RawMemoryIdentityTable,
        operation: &RawMemoryOp,
        span: crate::span::Span,
        output: &Place,
        args: &[Place],
    ) {
        match operation {
            RawMemoryOp::Load => {
                if let Some(ptr) = args.first() {
                    let origins = raw_memory_identities.origins(pointer_aliases, ptr);
                    identities.mark_many(output, &origins);
                }
            }
            RawMemoryOp::Store => {
                if let Some(ptr) = args.first() {
                    let origins = args
                        .get(1)
                        .map(|value| identities.origins(value))
                        .unwrap_or_default();
                    if !origins.is_empty() {
                        raw_memory_identities.mark_many(pointer_aliases, ptr, &origins);
                    } else {
                        raw_memory_identities.clear(pointer_aliases, ptr);
                    }
                }
            }
            RawMemoryOp::StoreU8 => {
                if let Some(ptr) = args.first() {
                    raw_memory_identities.clear(pointer_aliases, ptr);
                }
            }
            RawMemoryOp::Realloc => {
                let mut carried_origins = args
                    .first()
                    .map(|ptr| raw_memory_identities.origins(pointer_aliases, ptr))
                    .unwrap_or_default();
                carried_origins.push(RawIdentityOrigin::new(*operation, span));
                if let Some(ptr) = args.first() {
                    raw_memory_identities.clear(pointer_aliases, ptr);
                }
                raw_memory_identities.mark_many(pointer_aliases, output, &carried_origins);
            }
            RawMemoryOp::Dealloc => {
                if let Some(ptr) = args.first() {
                    raw_memory_identities.clear(pointer_aliases, ptr);
                }
            }
            RawMemoryOp::BulkCopy | RawMemoryOp::BulkMove => {
                if let (Some(dst), Some(src)) = (args.first(), args.get(1)) {
                    let origins = raw_memory_identities.origins(pointer_aliases, src);
                    if !origins.is_empty() {
                        raw_memory_identities.mark_many(pointer_aliases, dst, &origins);
                    } else {
                        raw_memory_identities.clear(pointer_aliases, dst);
                    }
                }
            }
            RawMemoryOp::FillBytes | RawMemoryOp::Fill => {
                if let Some(ptr) = args.first() {
                    raw_memory_identities.clear(pointer_aliases, ptr);
                }
            }
            RawMemoryOp::Alloc
            | RawMemoryOp::LoadU8
            | RawMemoryOp::MemorySize
            | RawMemoryOp::MemoryGrow => {}
        }
    }

    /// 関数値を取り出す箇所で操作の許可を検査する。
    /// 関数の型は個別のメモリ操作を表現しない。取得時には操作を実行しないため、
    /// 呼び出し回数とメモリの状態はここでは更新しない。
    fn check_function_value_boundary(&mut self, effect: &EffectOp, span: Span) {
        if let EffectOp::InternalAlloc { operation } | EffectOp::UnsafeMemory { operation } = effect {
            self.diagnostics.push(
                ResourceEffectBoundaryDiagnostic::RawMemoryFunctionValueOutsideBoundary {
                    operation: *operation,
                    span,
                },
            );
        }
    }

    fn check_effect(&mut self, effect: &EffectOp, span: Span) {
        match effect {
            EffectOp::InternalAlloc { operation } => {
                self.counts.internal_memory_ops.record(*operation);
                if matches!(self.effect, Effect::Pure)
                    && internal_alloc_operation_requires_pure_boundary_diagnostic(*operation)
                {
                    self.diagnostics.push(
                        ResourceEffectBoundaryDiagnostic::UnsafeMemoryInPureFunction {
                            function: String::from(self.function),
                            operation: *operation,
                            span,
                        },
                    );
                }
            }
            EffectOp::UnsafeMemory { operation } => {
                self.counts.unsafe_memory_ops.record(*operation);
                if matches!(self.effect, Effect::Pure) {
                    self.diagnostics.push(
                        ResourceEffectBoundaryDiagnostic::UnsafeMemoryInPureFunction {
                            function: String::from(self.function),
                            operation: *operation,
                            span,
                        },
                    );
                }
            }
            EffectOp::PrivateState { operation, region } => {
                self.counts.private_state_ops += 1;
                if matches!(self.effect, Effect::Pure) {
                    self.diagnostics.push(
                        ResourceEffectBoundaryDiagnostic::PrivateStateInPureFunction {
                            function: String::from(self.function),
                            operation: *operation,
                            region: *region,
                            span,
                        },
                    );
                }
            }
            EffectOp::PrivateCache { operation, region } => {
                self.counts.private_cache_ops += 1;
                self.report_private_cache_boundary_use(*operation, *region, span);
                if matches!(self.effect, Effect::Pure)
                    && !self
                        .private_cache_mask_proofs
                        .allows(self.function, *operation, *region)
                {
                    self.diagnostics.push(
                        ResourceEffectBoundaryDiagnostic::PrivateCacheInPureFunction {
                            function: String::from(self.function),
                            operation: *operation,
                            region: *region,
                            span,
                        },
                    );
                }
            }
            EffectOp::ExternalIo { operation } => {
                self.counts.external_io_ops.record(*operation);
                self.check_call_effect(
                    Effect::Impure,
                    ResourceEffectCallKind::ExternalIo {
                        operation: *operation,
                    },
                    span,
                );
            }
            EffectOp::Nondet { operation } => {
                self.counts.nondet_ops.record(*operation);
                self.check_call_effect(
                    Effect::Impure,
                    ResourceEffectCallKind::Nondet {
                        operation: *operation,
                    },
                    span,
                );
            }
            EffectOp::UserCall { name, effect } => {
                self.check_call_effect(
                    *effect,
                    ResourceEffectCallKind::Direct { name: name.clone() },
                    span,
                );
            }
            EffectOp::IndirectCall { effect } => {
                self.check_call_effect(*effect, ResourceEffectCallKind::Indirect, span);
            }
            EffectOp::Unknown { reason } => {
                self.counts.unknown_ops += 1;
                self.diagnostics
                    .push(ResourceEffectBoundaryDiagnostic::UnknownEffect {
                        function: String::from(self.function),
                        reason: *reason,
                        span,
                    });
            }
            EffectOp::Pure => {}
        }
    }

    fn report_raw_memory_boundary_use(&mut self, operation: RawMemoryOp, span: Span) {
        self.diagnostics
            .push(ResourceEffectBoundaryDiagnostic::RawMemoryOutsideBoundary {
                function: String::from(self.function),
                operation,
                span,
            });
    }

    fn report_private_cache_boundary_use(
        &mut self,
        operation: PrivateCacheOp,
        region: PrivateEffectRegion,
        span: Span,
    ) {
        self.diagnostics.push(
            ResourceEffectBoundaryDiagnostic::PrivateCacheOutsideBoundary {
                function: String::from(self.function),
                operation,
                region,
                span,
            },
        );
    }

    fn report_private_cache_region_escape(
        &mut self,
        private_cache_taints: &PrivateCacheRegionTaintTable,
        place: &Place,
        span: Span,
    ) {
        for region in private_cache_taints.regions(place) {
            self.diagnostics
                .push(ResourceEffectBoundaryDiagnostic::PrivateCacheRegionEscape {
                    function: String::from(self.function),
                    region,
                    place: place.clone(),
                    span,
                });
        }
    }

    fn report_raw_address_view_boundary_use(&mut self, kind: RawAddressViewKind, span: Span) {
        match kind {
            RawAddressViewKind::MemPtrOffset | RawAddressViewKind::InternalHelper => {
                self.diagnostics.push(
                    ResourceEffectBoundaryDiagnostic::RawAddressViewOutsideBoundary {
                        function: String::from(self.function),
                        kind,
                        span,
                    },
                );
            }
            RawAddressViewKind::Offset | RawAddressViewKind::NonOwningProjection => {}
        }
    }

    fn report_raw_address_alias_boundary_use(&mut self, kind: RawAddressAliasKind, span: Span) {
        match kind {
            RawAddressAliasKind::InternalHelper | RawAddressAliasKind::OwnerTokenConstruct => {
                self.diagnostics.push(
                    ResourceEffectBoundaryDiagnostic::RawAddressAliasOutsideBoundary {
                        function: String::from(self.function),
                        kind,
                        span,
                    },
                );
            }
            RawAddressAliasKind::Transparent => {}
        }
    }

    fn check_call_effect(&mut self, effect: Effect, call: ResourceEffectCallKind, span: Span) {
        if matches!(self.effect, Effect::Pure) && matches!(effect, Effect::Impure) {
            self.diagnostics
                .push(ResourceEffectBoundaryDiagnostic::ImpureCallInPureFunction {
                    function: String::from(self.function),
                    call,
                    span,
                });
        }
    }
}

fn internal_alloc_operation_requires_pure_boundary_diagnostic(operation: RawMemoryOp) -> bool {
    match operation {
        RawMemoryOp::Alloc => false,
        RawMemoryOp::Dealloc
        | RawMemoryOp::Realloc
        | RawMemoryOp::MemorySize
        | RawMemoryOp::MemoryGrow => true,
        RawMemoryOp::Load
        | RawMemoryOp::Store
        | RawMemoryOp::LoadU8
        | RawMemoryOp::StoreU8
        | RawMemoryOp::BulkCopy
        | RawMemoryOp::BulkMove
        | RawMemoryOp::FillBytes
        | RawMemoryOp::Fill => false,
    }
}
