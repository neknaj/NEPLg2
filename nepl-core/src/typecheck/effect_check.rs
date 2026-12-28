use alloc::format;

use crate::ast::{Block, Effect, Stmt};
use crate::diagnostic_codes::EffectDiagnosticCode;
use crate::effects::{
    raw_body_direct_callee_effects, raw_body_memory_operations, raw_memory_intrinsic_op_from_name,
    RawBodyDirectCallee, RawBodyMemoryOp, RawMemoryOp,
};
use crate::hir::HirBody;
use crate::resource_primitives::{CollectionSlotBorrowPrimitive, CollectionSlotLifecyclePrimitive};
use crate::span::Span;

use super::diagnostics::effect_error;
use super::env::BindingKind;
use super::syntax_helpers::gate_allows;
use super::BlockChecker;

impl<'a> BlockChecker<'a> {
    /// 通常の文脈では宣言された effect に従う。推論対象の無名関数では、
    /// 実際に選択した呼び出しや命令だけを本体の effect に反映する。
    pub(super) fn permits_impure(&mut self) -> bool {
        if let Some(effect) = &mut self.inferred_effect {
            *effect = Effect::Impure;
            true
        } else {
            self.current_effect == Effect::Impure
        }
    }

    fn require_impure_body(&mut self, span: Span, message: alloc::string::String) -> bool {
        if self.permits_impure() {
            return true;
        }
        self.diagnostics.push(effect_error(
            EffectDiagnosticCode::PureCallsImpure,
            message,
            span,
        ));
        false
    }

    pub(super) fn validate_raw_body_effect(&mut self, body: &HirBody, span: Span) -> bool {
        if matches!(self.current_effect, Effect::Pure) {
            let memory_ops = raw_body_memory_operations(body);
            if let Some(operation) = memory_ops
                .iter()
                .copied()
                .find(|operation| !self.raw_body_memory_operation_allowed(*operation, span))
            {
                return self.require_impure_body(
                    span,
                    format!(
                        "pure raw body cannot access raw memory instruction '{}'",
                        operation.as_str()
                    ),
                );
            }
            for callee in raw_body_direct_callee_effects(body) {
                match callee {
                    RawBodyDirectCallee::RawMemory { callee, operation } => {
                        if !self.raw_memory_operation_allowed(operation, span) {
                            return self.require_impure_body(
                                span,
                                format!("pure raw body cannot call raw memory helper '{}'", callee),
                            );
                        }
                    }
                    RawBodyDirectCallee::BackendIntrinsic { callee, intrinsic } => {
                        if let Some(operation) = intrinsic.memory_operation() {
                            if !self.raw_body_memory_operation_allowed(operation, span) {
                                return self.require_impure_body(
                                    span,
                                    format!(
                                        "pure raw body cannot access raw memory instruction '{}'",
                                        operation.as_str()
                                    ),
                                );
                            }
                        } else if matches!(intrinsic.surface_effect(), Effect::Impure) {
                            return self.require_impure_body(
                                span,
                                format!("pure raw body cannot call backend intrinsic '{}'", callee),
                            );
                        }
                    }
                    RawBodyDirectCallee::Other(callee) => {
                        if !self.raw_callee_is_proven_pure(&callee) {
                            return self.require_impure_body(
                                span,
                                format!(
                                    "pure raw body cannot call '{}' without a pure callee proof",
                                    callee
                                ),
                            );
                        }
                    }
                }
            }
        }
        true
    }

    pub(super) fn raw_memory_structural_boundary_allowed(&self, span: Span) -> bool {
        let Some(source_map) = self.source_map else {
            return false;
        };
        source_map.raw_memory_structural_boundary_allowed_at(span)
    }

    pub(super) fn raw_memory_operation_allowed(&self, operation: RawMemoryOp, span: Span) -> bool {
        let Some(source_map) = self.source_map else {
            return false;
        };
        source_map.raw_memory_operation_boundary_allowed_at(span, operation)
    }

    pub(super) fn raw_body_memory_operation_allowed(
        &self,
        operation: RawBodyMemoryOp,
        span: Span,
    ) -> bool {
        let Some(source_map) = self.source_map else {
            return false;
        };
        source_map.raw_body_memory_operation_boundary_allowed_at(span, operation)
    }

    pub(super) fn owner_aggregate_field_boundary_allowed(&self, span: Span) -> bool {
        let Some(source_map) = self.source_map else {
            return false;
        };
        source_map.owner_aggregate_field_boundary_allowed_at(span)
    }

    pub(super) fn raw_memory_intrinsic_allowed(&self, name: &str, span: Span) -> bool {
        raw_memory_intrinsic_op_from_name(name)
            .is_some_and(|operation| self.raw_memory_operation_allowed(operation, span))
    }

    pub(super) fn collection_slot_lifecycle_boundary_allowed(
        &self,
        primitive: CollectionSlotLifecyclePrimitive,
        span: Span,
    ) -> bool {
        let Some(source_map) = self.source_map else {
            return false;
        };
        source_map.collection_slot_lifecycle_boundary_allowed_at(span, primitive)
    }

    pub(super) fn collection_slot_borrow_boundary_allowed(
        &self,
        primitive: CollectionSlotBorrowPrimitive,
        span: Span,
    ) -> bool {
        let Some(source_map) = self.source_map else {
            return false;
        };
        source_map.collection_slot_borrow_boundary_allowed_at(span, primitive)
    }

    pub(super) fn raw_callee_is_proven_pure(&self, callee: &str) -> bool {
        self.raw_callee_declared_effect(callee)
            .is_some_and(|effect| matches!(effect, Effect::Pure))
    }

    pub(super) fn raw_callee_declared_effect(&self, callee: &str) -> Option<Effect> {
        let mut saw_pure = false;
        for binding in self
            .env
            .lookup_all_callables(callee)
            .into_iter()
            .chain(self.env.lookup_all_callables_by_symbol(callee).into_iter())
        {
            if let BindingKind::Func { effect, .. } = &binding.kind {
                if matches!(effect, Effect::Impure) {
                    return Some(Effect::Impure);
                }
                saw_pure = true;
            }
        }
        if saw_pure {
            Some(Effect::Pure)
        } else {
            None
        }
    }

    pub(super) fn select_target_raw_body(&mut self, block: &Block) -> Option<HirBody> {
        let mut pending_if: Option<bool> = None;
        let mut selected: Option<HirBody> = None;
        for stmt in &block.items {
            if let Stmt::Directive(d) = stmt {
                if let Some(allowed) = gate_allows(d, self.target, self.profile, self.test_mode) {
                    pending_if = Some(allowed);
                    continue;
                }
            }
            let allowed = pending_if.unwrap_or(true);
            pending_if = None;
            if !allowed {
                continue;
            }
            match stmt {
                Stmt::Wasm(w) => {
                    if selected.is_some() {
                        self.diagnostics.push(effect_error(
                            EffectDiagnosticCode::RawBodyMultipleActive,
                            "multiple active raw bodies in one function",
                            w.span,
                        ));
                        return selected;
                    }
                    selected = Some(HirBody::Wasm(w.clone()));
                }
                Stmt::LlvmIr(l) => {
                    if selected.is_some() {
                        self.diagnostics.push(effect_error(
                            EffectDiagnosticCode::RawBodyMultipleActive,
                            "multiple active raw bodies in one function",
                            l.span,
                        ));
                        return selected;
                    }
                    selected = Some(HirBody::LlvmIr(l.clone()));
                }
                Stmt::Directive(_) => {}
                _ => return None,
            }
        }
        selected
    }
}
