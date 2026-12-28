extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::collection_slot_payload_tracking::{
    collection_slot_lifecycle_event_needs_tracking, collection_slot_payload_type_needs_tracking,
};
use super::collection_slot_storage_carrier::type_can_carry_collection_slot_storage;
use super::model::{ResourceCallTarget, ResourceModule, ResourceOp};
use super::summary_dependency::ResourceSummaryDependencyGraph;

/// 通常の呼び出しと関数値の参照には、初期化と所有権の検査で構築した同じ依存辺を使う。
/// 呼び出し元には常に伝播し、呼び出し先には領域の移送が可能な場合に限り伝播する。
/// 関連する関数を一度だけ処理するため、相互再帰があっても各辺の走査は各方向で高々一回である。
pub(super) fn collection_slot_summary_relevant_functions(
    module: &ResourceModule,
    types: &TypeCtx,
    graph: &ResourceSummaryDependencyGraph,
) -> Vec<bool> {
    let mut relevant = module.functions.iter().map(|function| {
        function.blocks.iter().any(|block| {
            block.ops.iter().any(|op| op_directly_affects_collection_slots(types, op))
        })
    }).collect::<Vec<_>>();
    let mut pending = relevant.iter().enumerate()
        .filter_map(|(index, &needed)| needed.then_some(index))
        .collect::<Vec<_>>();
    let mut signatures = vec![None; module.functions.len()];
    let mut storage = StorageQueries { types, results: BTreeMap::new(), queries: 0, calls: 0 };
    let mut edges = 0usize;
    while let Some(index) = pending.pop() {
        let callers = &graph.dependents()[index];
        let callees = &graph.dependencies()[index];
        edges += callers.len() + callees.len();
        for &caller in callers {
            if !relevant[caller] {
                relevant[caller] = true;
                pending.push(caller);
            }
        }
        let mut unresolved = BTreeMap::new();
        for &callee in callees {
            if relevant[callee] {
                continue;
            }
            let function = &module.functions[callee];
            let carries = *signatures[callee].get_or_insert_with(|| {
                function.params.iter().any(|param| storage.carries(param.place.ty))
                    || storage.carries(function.result)
            });
            if carries {
                relevant[callee] = true;
                pending.push(callee);
            } else {
                unresolved.insert(function.name.as_str(), callee);
            }
        }
        if !unresolved.is_empty() {
            for block in &module.functions[index].blocks {
                storage.follow_calls(&block.ops, &mut unresolved, &mut relevant, &mut pending);
            }
        }
    }
    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    if super::timing::compile_stage_timing_enabled() {
        std::eprintln!(
            "[compile-stage] resource_collection_slot_relevant_functions={} edges_visited={} argument_lists={} storage_queries={} storage_walks={}",
            relevant.iter().filter(|&&flag| flag).count(), edges, storage.calls, storage.queries, storage.results.len(),
        );
    }
    #[cfg(any(target_os = "none", target_arch = "wasm32"))]
    let _ = edges;
    relevant
}

/// 再帰中の型は型引数の対応表に依存する。空の対応表から開始した同一 TypeCtx の結果だけを共有する。
struct StorageQueries<'a> {
    types: &'a TypeCtx,
    results: BTreeMap<TypeId, bool>,
    queries: usize,
    calls: usize,
}

impl StorageQueries<'_> {
    fn carries(&mut self, ty: TypeId) -> bool {
        self.queries += 1;
        *self.results.entry(ty)
            .or_insert_with(|| type_can_carry_collection_slot_storage(self.types, ty))
    }

    /// 呼び出し先の署名だけで決まらない場合には、各呼び出しの引数と結果を調べる。
    /// 同じ相手を複数回呼ぶ場合も、領域を運ぶ例が見つかるまでは次の呼び出しを調べる。
    fn follow_calls(
        &mut self,
        ops: &[ResourceOp],
        unresolved: &mut BTreeMap<&str, usize>,
        relevant: &mut [bool],
        pending: &mut Vec<usize>,
    ) {
        for op in ops {
            if unresolved.is_empty() {
                return;
            }
            match op {
                ResourceOp::Call {
                    target: ResourceCallTarget::User { name, .. }, output, args, ..
                } => {
                    let Some(&callee) = unresolved.get(name.as_str()) else { continue };
                    self.calls += 1;
                    if self.carries(output.ty) || args.iter().any(|arg| self.carries(arg.ty)) {
                        unresolved.remove(name.as_str());
                        relevant[callee] = true;
                        pending.push(callee);
                    }
                }
                ResourceOp::Branch { then_ops, else_ops, .. } => {
                    self.follow_calls(then_ops, unresolved, relevant, pending);
                    self.follow_calls(else_ops, unresolved, relevant, pending);
                }
                ResourceOp::Loop { condition_ops, body_ops, .. } => {
                    self.follow_calls(condition_ops, unresolved, relevant, pending);
                    self.follow_calls(body_ops, unresolved, relevant, pending);
                }
                ResourceOp::Match { arms, .. } => {
                    for arm in arms {
                        self.follow_calls(&arm.ops, unresolved, relevant, pending);
                    }
                }
                _ => {}
            }
        }
    }
}

fn op_directly_affects_collection_slots(types: &TypeCtx, op: &ResourceOp) -> bool {
    match op {
        ResourceOp::CollectionSlotLifecycle { event, .. } => {
            collection_slot_lifecycle_event_needs_tracking(types, *event)
        }
        ResourceOp::CollectionSlotDropTraversal { expected_ty, .. }
        | ResourceOp::CollectionSlotTransformRange { expected_ty, .. } => {
            collection_slot_payload_type_needs_tracking(types, *expected_ty)
        }
        ResourceOp::IndirectCall { .. } => true,
        // Copy 要素の領域でも、初期化した位置を新しい所有者へ移す必要がある。
        ResourceOp::CollectionStorageRelocate { .. } => true,
        ResourceOp::Branch {
            then_ops, else_ops, ..
        } => {
            then_ops
                .iter()
                .any(|op| op_directly_affects_collection_slots(types, op))
                || else_ops
                    .iter()
                    .any(|op| op_directly_affects_collection_slots(types, op))
        }
        ResourceOp::Loop {
            condition_ops,
            body_ops,
            ..
        } => {
            condition_ops
                .iter()
                .any(|op| op_directly_affects_collection_slots(types, op))
                || body_ops
                    .iter()
                    .any(|op| op_directly_affects_collection_slots(types, op))
        }
        ResourceOp::Match { arms, .. } => arms.iter().any(|arm| {
            arm.ops
                .iter()
                .any(|op| op_directly_affects_collection_slots(types, op))
        }),
        ResourceOp::Expr { .. }
        | ResourceOp::DeclareLocal { .. }
        | ResourceOp::Read { .. }
        | ResourceOp::Assign { .. }
        | ResourceOp::Borrow { .. }
        | ResourceOp::Move { .. }
        | ResourceOp::Drop { .. }
        | ResourceOp::EndScope { .. }
        | ResourceOp::CallEffect { .. }
        | ResourceOp::FunctionValue { .. }
        | ResourceOp::Call { .. }
        | ResourceOp::RawMemory { .. }
        | ResourceOp::RawAddressAlias { .. }
        | ResourceOp::RawAddressView { .. }
        | ResourceOp::StorageOrigin { .. }
        | ResourceOp::Construct { .. } => false,
    }
}

#[cfg(test)]
#[path = "collection_slot_summary_relevance_tests.rs"]
mod tests;
