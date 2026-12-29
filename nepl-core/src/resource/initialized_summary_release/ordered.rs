use crate::span::Span;

use super::super::cell_state::CellTable;
use super::super::cell_state_raw_access::address_is_identifiable;
use super::super::collection_slot_lifecycle::{CollectionSlotLifecycleEvent, CollectionSlotState};
use super::super::collection_slot_state_table::CollectionSlotStateTable;
use super::super::collection_slot_summary_model::{
    CollectionSlotLifecycleFunctionSummary, CollectionSlotLifecycleSummaryOp as SlotOp,
    CollectionSlotLifecycleSummaryStorageReleaseProof,
};
use super::super::collection_slot_summary_target::instantiate_summary_target_with_aliases;
use super::super::initialized::ResourceCheckEngine;
use super::super::initialized_alias::RawCellAddressAliases;
use super::super::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellReleaseRequirementKind,
};
use super::super::initialized_summary_engine::summary_check_engine;
use super::super::model::{
    EffectOp, Place, PlaceProjection, RawMemoryOp, ResourceCallTarget, ResourceOffset, ResourceOp,
};
use super::super::raw_cell_value_flow_alias::raw_cell_places_equivalent;

/// 事前条件の集合には実行順序がない。領域を解放する呼び出しより前に
/// 全経路で実行する破棄だけを、呼び出し時点の状態の複製に適用する。
/// 実際の状態は後続の通常の検査で一度だけ更新する。
pub(super) fn cells_before_release(
    engine: &ResourceCheckEngine<'_>,
    cells: &CellTable,
    slots: &CollectionSlotStateTable,
    aliases: &RawCellAddressAliases,
    args: &[Place],
    summary: &RawCellInitializationFunctionSummary,
    address: &Place,
    span: Span,
) -> Option<CellTable> {
    let lifecycle = engine.collection_slot_summaries.get(&summary.function)?;
    let (release, drops) = ordered_ops(lifecycle)?.split_last()?;
    let SlotOp::Event {
        event: CollectionSlotLifecycleEvent::StorageDealloc { value_ty },
        target,
        proof,
    } = release else {
        return None;
    };
    if proof.storage_release != CollectionSlotLifecycleSummaryStorageReleaseProof::RawStorageRelease
        || drops.is_empty()
        || !drops.iter().all(|op| matches!(op, SlotOp::DropTraversal { .. }))
        || !address_is_identifiable(address)
        || !aliases.conditional_aliases_for(address).is_empty()
    {
        return None;
    }
    let released = instantiate_summary_target_with_aliases(engine, args, aliases, target)?;
    if !raw_cell_places_equivalent(
        &aliases.canonicalize_owner_cell_address(&released),
        &aliases.canonicalize_owner_cell_address(address),
    ) {
        return None;
    }
    let conflicts = cells.live_non_copy_raw_cells_at(address, None, engine.types);
    if conflicts.is_empty() || !single_release_call(engine, &summary.function) {
        return None;
    }
    // 生存中の raw 値が実際に同じ型の要素として登録されたことを確認する。
    // 隣接する値や、位置が未確定の書き込みを破棄済みと推定しない。
    for entry in conflicts {
        if entry.place.projections.iter().any(|step| {
            matches!(step, PlaceProjection::StorageOffset(offset)
                if !matches!(offset, ResourceOffset::Known(_)))
        }) || !engine.types.same_type(entry.place.ty, *value_ty)
            || !matches!(slots.state_with_aliases(&entry.place, aliases),
                CollectionSlotState::Initialized(ty) if engine.types.same_type(ty, entry.place.ty))
        {
            return None;
        }
    }
    let mut checker = summary_check_engine(engine);
    let mut projected = cells.clone();
    let mut projected_slots = slots.clone();
    checker.apply_collection_slot_lifecycle_summary_ops(
        &mut projected, &mut projected_slots, aliases, args, drops, span,
    );
    checker.diagnostics.is_empty().then_some(projected)
}

fn ordered_ops(summary: &CollectionSlotLifecycleFunctionSummary) -> Option<&[SlotOp]> {
    let ops = summary.return_paths.first().map_or(&summary.ops, |path| &path.ops);
    summary.return_paths.iter().all(|path| path.ops == *ops).then_some(ops)
}

/// 要約では同じ要件が一つにまとまる。実際の命令列で解放の機会を数え、
/// 破棄と解放を別々の直接呼び出しで行う直線経路に限定する。
fn single_release_call(engine: &ResourceCheckEngine<'_>, function: &str) -> bool {
    let Some(Release::Call(name)) = release_site(engine, function) else {
        return false;
    };
    let ops = engine.collection_slot_summaries.get(name).and_then(ordered_ops);
    matches!(ops, Some([SlotOp::Event {
        event: CollectionSlotLifecycleEvent::StorageDealloc { .. }, ..
    }])) && matches!(release_site(engine, name), Some(Release::Raw))
}

enum Release<'a> {
    Call(&'a str),
    Raw,
}

fn release_site<'a>(engine: &ResourceCheckEngine<'a>, function: &str) -> Option<Release<'a>> {
    let inputs = engine.raw_init_summaries.read_inputs(function)?;
    let [block] = inputs.function().blocks.as_slice() else { return None };
    let mut release = None;
    for (index, op) in block.ops.iter().enumerate() {
        let site = match op {
            ResourceOp::Branch { .. }
            | ResourceOp::Loop { .. }
            | ResourceOp::Match { .. }
            | ResourceOp::IndirectCall { .. } => return None,
            ResourceOp::RawMemory { operation: RawMemoryOp::Dealloc, .. } => Release::Raw,
            // 一つの解放を表す Call と RawMemory は引数、出力、位置で対応付ける。
            ResourceOp::Call {
                effect: EffectOp::InternalAlloc { operation: RawMemoryOp::Dealloc },
                args, output, span, ..
            } => {
                if !matches!(block.ops.get(index + 1), Some(ResourceOp::RawMemory {
                    operation: RawMemoryOp::Dealloc, args: inputs, output: result, span: at,
                }) if inputs == args && result == output && at == span) {
                    return None;
                }
                continue;
            }
            ResourceOp::Call { target: ResourceCallTarget::User { name, .. }, .. } => {
                let deallocates = engine.raw_init_summaries.get(name).is_some_and(|callee| {
                    callee.param_release_requirements.iter()
                        .any(|r| r.kind == RawCellReleaseRequirementKind::Dealloc)
                });
                if !deallocates {
                    if release.is_some() && engine.collection_slot_summaries.get(name)
                        .is_some_and(|callee| !callee.ops.is_empty() || !callee.return_paths.is_empty())
                    {
                        return None;
                    }
                    continue;
                }
                Release::Call(name)
            }
            ResourceOp::CollectionSlotDropTraversal { .. } if release.is_some() => return None,
            _ => continue,
        };
        if release.replace(site).is_some() {
            return None;
        }
    }
    release
}
