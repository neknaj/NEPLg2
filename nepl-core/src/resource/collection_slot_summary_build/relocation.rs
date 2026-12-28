//! 初期化要約を生成する前に、他の初期化要約に依存しない領域の移送を求める。
//! 通常の要素検査と同じ経路別の移送、型および容量の照合を使う。
use super::*;
use crate::resource::initialized_summary::ReturnFlowFacts;
use crate::resource::model::{visit_ops_with_prefix, EffectOp, RawMemoryOp};
use crate::resource::summary_index::SummaryIndex;
use crate::resource_primitives::type_is_owner_token;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dependency {
    Pending,
    Independent,
    Relocation,
}

pub(in crate::resource) fn initial_relocations(
    module: &ResourceModule,
    types: &TypeCtx,
    aliases: &RawCellAddressReturnSummaryIndex<'_>,
    scalars: &I32ScalarReturnSummaryIndex<'_>,
    returns: &ReturnFlowFacts<'_>,
    graph: &ResourceSummaryDependencyGraph,
    active: &[bool],
) -> Vec<CollectionSlotLifecycleFunctionSummary> {
    let order = graph.raw_init_initial_order();
    let edges = graph.raw_init_dependencies();
    let mut needed = vec![false; module.functions.len()];
    // 既存の初期化要約の依存辺のみを用いる。再計算する関数から到達できる
    // 所有者の引き渡しと、その依存先だけが先行計算の対象となる。
    for &caller in order.iter().rev() {
        for &callee in &edges[caller] {
            if !needed[callee] && (needed[caller]
                || active[caller] && takes_region(types, &module.functions[callee]))
            {
                needed[callee] = true;
            }
        }
    }
    if !needed.iter().any(|needed| *needed) {
        return Vec::new();
    }

    let empty = RawCellInitializationFunctionSummaryIndex::with_flow_facts(
        SummaryIndex::new(&[]), returns,
    );
    let mut status = vec![Dependency::Pending; module.functions.len()];
    let mut index = SummaryNameIndex::new();
    let mut summaries = Vec::new();
    for &i in order {
        if !needed[i] || edges[i].iter().any(|&j| status[j] == Dependency::Pending) {
            // 再帰などにより依存先を確定できない経路からは保証を得ない。
            continue;
        }
        let function = &module.functions[i];
        let mut relocates = edges[i].iter().any(|&j| status[j] == Dependency::Relocation);
        if graph.has_direct_raw_initialization_summary_op(i) || graph.has_direct_owner_summary_op(i) {
            let Some(direct) = direct_relocation(function) else {
                continue;
            };
            relocates |= direct;
        }
        if !relocates {
            status[i] = Dependency::Independent;
            continue;
        }
        if !takes_region(types, function) {
            continue;
        }
        let summary = function_collection_slot_lifecycle_summary(
            function,
            types,
            aliases,
            scalars,
            &empty,
            &index.as_summary_index(&summaries),
            &mut SlotInputs::default(),
        );
        if summary.return_paths.is_empty()
            || !summary.return_transfers.iter().any(|transfer| {
                type_is_owner_token(types, transfer.source.ty)
                    && !type_carries_collection_slot_owner(types, transfer.source.ty)
            })
            || summary.return_transfers.iter().any(|transfer| {
                type_carries_collection_slot_owner(types, transfer.source.ty)
            })
        {
            continue;
        }
        index.insert_at_end(&function.name, summaries.len());
        summaries.push(summary);
        status[i] = Dependency::Relocation;
    }
    summaries
}

fn takes_region(types: &TypeCtx, function: &ResourceFunction) -> bool {
    function.params.iter().any(|param| {
        type_is_owner_token(types, param.place.ty)
            && !type_carries_collection_slot_owner(types, param.place.ty)
    })
}

/// 再確保と移送を同じ関数で確認する。対応する所有者と復帰経路の照合は
/// 共通の要約生成器で行う。別のメモリ操作や間接呼び出しは通常の検査に委ねる。
pub(super) fn direct_relocation(function: &ResourceFunction) -> Option<bool> {
    let mut realloc = false;
    let mut transfer = false;
    let mut supported = true;
    let mut calls = 0usize;
    let mut paired = 0usize;
    for block in &function.blocks {
        visit_ops_with_prefix(&block.ops, &mut |before, op| match op {
            ResourceOp::Call {
                effect: EffectOp::InternalAlloc { operation: RawMemoryOp::Realloc }, ..
            } => calls += 1,
            ResourceOp::RawMemory { operation: RawMemoryOp::Realloc, output, args, .. } => {
                realloc = true;
                // 呼び出しとそのメモリ操作は、同じ基本ブロック内で引数と結果が一致する。
                if let Some(ResourceOp::Call {
                    effect: EffectOp::InternalAlloc { operation: RawMemoryOp::Realloc },
                    output: value, args: inputs, ..
                }) = before.last() {
                    supported &= value == output && inputs == args;
                    paired += 1;
                }
            }
            ResourceOp::CollectionStorageRelocate { .. } => transfer = true,
            ResourceOp::Call { effect, .. } => supported &= effect.is_proof_pure(),
            ResourceOp::RawMemory { .. } | ResourceOp::IndirectCall { .. }
            | ResourceOp::CollectionSlotLifecycle { .. }
            | ResourceOp::CollectionSlotDropTraversal { .. }
            | ResourceOp::CollectionSlotTransformRange { .. } => supported = false,
            _ => {}
        });
    }
    (supported && calls == paired && realloc == transfer).then_some(transfer)
}
