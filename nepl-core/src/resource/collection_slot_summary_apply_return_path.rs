extern crate alloc;

use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::collection_slot_lifecycle::CollectionSlotState;
use super::collection_slot_state_merge::merge_collection_slot_states;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::collection_slot_summary_model::CollectionSlotLifecycleReturnPath;
use super::collection_slot_summary_projection::instantiate_summary_suffix_on_base;
use super::collection_slot_summary_return_model::CollectionSlotLifecycleReturnTransfer;
use super::collection_slot_summary_return_path_variant::return_path_matches_callsite_variants;
use super::collection_slot_summary_target::{
    instantiate_summary_target_with_aliases, summary_place_for_params_with_aliases_and_types,
};
use super::i32_scalar_return_facts::apply_i32_scalar_return_facts_on_path;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::model::{Place, PlaceProjection};
use super::place_utils::{place_suffix_after_prefix, push_unique_place};
use super::summary_projection::SummaryProjection;

pub(super) struct CollectionSlotReturnPathState {
    pub(super) path_index: usize,
    pub(super) cells: CellTable,
    pub(super) collection_slots: CollectionSlotStateTable,
    pub(super) raw_aliases: RawCellAddressAliases,
    pub(super) variant_initializations: PendingVariantRawCellInitializations,
}

impl ResourceCheckEngine<'_> {
    pub(super) fn apply_collection_slot_return_transfers(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &RawCellAddressAliases,
        args: &[Place],
        output: &Place,
        transfers: &[CollectionSlotLifecycleReturnTransfer],
        span: crate::span::Span,
    ) {
        for transfer in transfers {
            let Some(source) =
                instantiate_summary_target_with_aliases(self, args, raw_aliases, &transfer.source)
            else {
                continue;
            };
            let source = raw_aliases.canonicalize_owner_cell_address(&source);
            let Some(target) = instantiate_summary_suffix_on_base(
                self,
                args,
                output,
                &transfer.target_suffix,
                transfer.target_ty,
            ) else {
                continue;
            };
            let target = super::place_utils::projected_place_with_concrete_type(
                self.types,
                output,
                &target.projections[output.projections.len()..],
                target.ty,
            );
            if crate::resource_primitives::type_is_owner_token(self.types, source.ty)
                && crate::resource_primitives::type_is_owner_token(self.types, target.ty)
                && super::type_pattern::type_pattern_matches(self.types, target.ty, source.ty)
            {
                use super::compiler_memory_place::{
                    region_token_raw_field_place, region_token_size_field_for_raw_owner,
                };
                let source_raw =
                    region_token_raw_field_place(self.types, &source, self.types.i32());
                if super::collection_slot_owner_carrier::type_carries_collection_slot_owner(
                    self.types, source.ty,
                ) {
                    // 再確保後も要素の操作を元の引数に対応付ける。アドレスの同一性は仮定しない。
                    let input = self.raw_init_summaries.read_inputs(self.function).and_then(|inputs| {
                        summary_place_for_params_with_aliases_and_types(
                            &inputs.function().params, Some(self.types), raw_aliases, &source_raw,
                        )
                    });
                    if let Some(input) = input {
                        let origin = (source_raw, input);
                        if !collection_slots.storage_inputs.contains(&origin) {
                            collection_slots.storage_inputs.push(origin);
                        }
                    }
                } else {
                    let target_raw =
                        region_token_raw_field_place(self.types, &target, self.types.i32());
                    let from = region_token_size_field_for_raw_owner(&source_raw);
                    let to = region_token_size_field_for_raw_owner(&target_raw);
                    // 元の所有者が戻る場合はその範囲を維持する。領域が変わる場合は
                    // この返却経路の引数と戻り値の両方で保持できる長さを検査する。
                    let sizes = from.as_ref().zip(to.as_ref());
                    if !sizes.is_some_and(|(old, new)| {
                        raw_aliases.scalar_aliases_for_value(new).contains(old)
                    }) {
                        cells.limit_initialized_raw_prefix(
                            &source,
                            &source_raw,
                            sizes,
                            raw_aliases,
                            self.types,
                        );
                    }
                    cells.rekey_raw_cells(&source, &target);
                }
            }
            self.transfer_slot_state_with_aliases(
                collection_slots,
                &source,
                &target,
                raw_aliases,
                span,
            );
        }
    }

    pub(super) fn apply_collection_slot_return_paths(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &mut RawCellAddressAliases,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        args: &[Place],
        summary_type_params: &[crate::types::TypeId],
        type_args: &[crate::types::TypeId],
        paths: &[CollectionSlotLifecycleReturnPath],
        span: crate::span::Span,
    ) -> Vec<CollectionSlotReturnPathState> {
        let mut path_states = Vec::with_capacity(paths.len());
        for (path_index, path) in paths.iter().enumerate() {
            if !return_path_matches_callsite_variants(
                self,
                args,
                raw_aliases,
                variant_initializations,
                path,
            ) {
                continue;
            }
            // 呼び出し元の表は全経路の検査後に更新する。到達できる経路だけが作業用の表を持つ。
            let mut cells = cells.clone();
            let mut slots = collection_slots.clone();
            let mut aliases = raw_aliases.clone();
            let mut variants = variant_initializations.clone();
            // return path ごとの slot lifecycle は、callee 内では検証済みであっても、
            // caller の現在状態に対しては改めて前提条件を満たす必要がある。
            // ここで diagnostic を抑制すると、同じ storage を複数回 move out する
            // 呼び出し列のような call-site 固有の違反を見逃してしまう。
            self.apply_collection_slot_lifecycle_summary_ops(
                &mut cells, &mut slots, &aliases, args, &path.ops, span,
            );
            slots.clear_storage_prefix(output);
            apply_i32_scalar_return_facts_on_path(
                &mut aliases,
                output,
                args,
                &path.i32_scalar_facts,
                self.types,
                path.return_variant.as_deref(),
            );
            self.apply_collection_slot_return_transfers(
                &mut cells,
                &mut slots,
                &aliases,
                args,
                output,
                &path.return_transfers,
                span,
            );
            self.apply_collection_slot_return_slots(
                &mut slots,
                &aliases,
                args,
                output,
                &path.return_slots,
            );
            self.apply_collection_slot_return_ranges(
                &mut slots,
                &aliases,
                args,
                output,
                summary_type_params,
                type_args,
                &path.return_ranges,
            );
            self.clear_consumed_collection_slot_args(&mut slots, &aliases, args, output);
            if let Some(variant) = &path.return_variant {
                // top-level enum の return path は、後続の match が実際に到達可能な
                // variant だけを検査できるように concrete variant として保持する。
                // これを path-insensitive に merge すると Ok payload にだけある
                // scalar / slot 事実が Err path と合流して消えてしまう。
                variants.record_concrete_variant(output, variant);
            }
            path_states.push(CollectionSlotReturnPathState {
                path_index,
                cells,
                collection_slots: slots,
                raw_aliases: aliases,
                variant_initializations: variants,
            });
        }
        // concrete variant 条件に合う return path がない場合は、呼び出し側の
        // 現在 path では通常復帰しない。空集合をそのまま返し、caller 側の
        // path-sensitive replay でその feasible path を落とせるようにする。
        if path_states.is_empty() {
            return path_states;
        }
        let path_cells = path_states
            .iter()
            .map(|state| &state.cells)
            .collect::<Vec<_>>();
        let path_aliases = path_states
            .iter()
            .map(|state| &state.raw_aliases)
            .collect::<Vec<_>>();
        let path_variants = path_states
            .iter()
            .map(|state| &state.variant_initializations)
            .collect::<Vec<_>>();
        *cells = CellTable::merge_path_refs(&path_cells);
        *collection_slots =
            merge_collection_slot_return_path_table_refs(output, paths, &path_states);
        *raw_aliases = RawCellAddressAliases::merge_path_refs(&path_aliases);
        *variant_initializations =
            PendingVariantRawCellInitializations::merge_path_refs(&path_variants);
        path_states
    }
}

fn merge_collection_slot_return_path_table_refs(
    output: &Place,
    paths: &[CollectionSlotLifecycleReturnPath],
    states: &[CollectionSlotReturnPathState],
) -> CollectionSlotStateTable {
    let path_tables = states
        .iter()
        .map(|state| &state.collection_slots)
        .collect::<Vec<_>>();
    let mut merged = CollectionSlotStateTable::merge_path_refs(&path_tables);
    let mut slots = Vec::new();
    for table in &path_tables {
        for entry in table.entries() {
            push_unique_place(&mut slots, &entry.slot);
        }
    }

    for slot in slots {
        let Some(slot_suffix) = place_suffix_after_prefix(&slot, output) else {
            continue;
        };
        let mut merged_state = None;
        for checked in states {
            let path = &paths[checked.path_index];
            let state = checked.collection_slots.state(&slot);
            let path_does_not_return_slot = matches!(state, CollectionSlotState::Uninitialized)
                && !return_path_targets_slot(path, &slot_suffix);
            if path_does_not_return_slot {
                continue;
            }
            merged_state = Some(match merged_state {
                Some(existing) => merge_collection_slot_states(existing, state),
                None => state,
            });
        }
        if let Some(state) = merged_state {
            merged.set_slot_state(&slot, state);
        }
    }
    merged
}

fn return_path_targets_slot(
    path: &CollectionSlotLifecycleReturnPath,
    slot_suffix: &[PlaceProjection],
) -> bool {
    path.return_transfers
        .iter()
        .any(|transfer| summary_suffix_covers_place_suffix(&transfer.target_suffix, slot_suffix))
        || path
            .return_slots
            .iter()
            .any(|slot| summary_suffix_covers_place_suffix(&slot.suffix, slot_suffix))
        || path
            .return_ranges
            .iter()
            .any(|range| summary_suffix_covers_place_suffix(&range.storage_suffix, slot_suffix))
}

fn summary_suffix_covers_place_suffix(
    summary_suffix: &[SummaryProjection],
    slot_suffix: &[PlaceProjection],
) -> bool {
    summary_suffix.len() <= slot_suffix.len()
        && summary_prefix_matches_place_prefix(summary_suffix, &slot_suffix[..summary_suffix.len()])
}

fn summary_prefix_matches_place_prefix(
    summary: &[SummaryProjection],
    place: &[PlaceProjection],
) -> bool {
    summary.len() == place.len()
        && summary
            .iter()
            .zip(place)
            .all(|(summary, place)| summary_projection_matches_place_projection(summary, place))
}

fn summary_projection_matches_place_projection(
    summary: &SummaryProjection,
    place: &PlaceProjection,
) -> bool {
    match (summary, place) {
        (
            SummaryProjection::Field {
                index: summary_index,
                offset_bytes: summary_offset,
            },
            PlaceProjection::Field {
                index: place_index,
                offset_bytes: place_offset,
            },
        )
        | (
            SummaryProjection::TupleField {
                index: summary_index,
                offset_bytes: summary_offset,
            },
            PlaceProjection::TupleField {
                index: place_index,
                offset_bytes: place_offset,
            },
        ) => summary_index == place_index && summary_offset == place_offset,
        (
            SummaryProjection::EnumPayload {
                variant: summary_variant,
            },
            PlaceProjection::EnumPayload {
                variant: place_variant,
            },
        ) => summary_variant == place_variant,
        (SummaryProjection::Deref, PlaceProjection::Deref) => true,
        (SummaryProjection::StorageOffset(_), PlaceProjection::StorageOffset(_)) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::collection_slot_summary_return_model::CollectionSlotLifecycleReturnSlot;
    use crate::types::TypeId;
    use alloc::vec;

    #[test]
    fn filtered_return_paths_keep_slot_coverage_with_their_original_path() {
        let ty = TypeId(1);
        let result = Place::local("result".into(), TypeId(2));
        let slot = result.clone().with_projection(
            PlaceProjection::EnumPayload {
                variant: "Ok".into(),
            },
            ty,
        );
        let err = CollectionSlotLifecycleReturnPath {
            return_variant: Some("Err".into()),
            preconditions: vec![],
            ops: vec![],
            return_transfers: vec![],
            return_slots: vec![],
            return_ranges: vec![],
            i32_scalar_facts: Default::default(),
        };
        let ok = CollectionSlotLifecycleReturnPath {
            return_variant: Some("Ok".into()),
            return_slots: vec![CollectionSlotLifecycleReturnSlot {
                suffix: vec![SummaryProjection::EnumPayload {
                    variant: "Ok".into(),
                }],
                ty,
                state: CollectionSlotState::Initialized(ty),
            }],
            ..err.clone()
        };
        let state = |path_index| CollectionSlotReturnPathState {
            path_index,
            cells: CellTable::default(),
            collection_slots: CollectionSlotStateTable::new(),
            raw_aliases: RawCellAddressAliases::default(),
            variant_initializations: PendingVariantRawCellInitializations::default(),
        };
        // 最初の Ok 経路は呼び出し時の前提条件で除外済み。
        // Err に Ok のスロットを要求すると、最後の Ok が未初期化扱いになる。
        let mut initialized = state(2);
        initialized
            .collection_slots
            .set_return_slot_state(&slot, CollectionSlotState::Initialized(ty));
        let merged = merge_collection_slot_return_path_table_refs(
            &result,
            &[ok.clone(), err, ok],
            &[state(1), initialized],
        );
        assert_eq!(merged.state(&slot), CollectionSlotState::Initialized(ty));
    }
}
