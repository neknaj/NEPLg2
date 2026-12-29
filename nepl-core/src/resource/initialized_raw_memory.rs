use crate::span::Span;

use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::i32_extent_proof::scalar_place_covers_count;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary_read_guard::ReadInputs;
use super::model::{OwnerStorageExtent, Place, PlaceRoot, RawMemoryOp};
use super::raw_cell_lifecycle::RawCellLifecycleEvent;
use super::raw_realloc::PendingRawReallocs;
use super::report::ResourceCheckOperation;

/// 再確保が複製するのは旧サイズと新サイズの最小値である。成功を判定する前に
/// 変数が更新されても転送量が変わらないよう、呼び出し時点の値だけを保存する。
fn realloc_copy_count(
    args: &[Place],
    aliases: &RawCellAddressAliases,
    inputs: Option<&ReadInputs<'_>>,
) -> Option<Place> {
    let snapshot = |arg: &Place| {
        if inputs.is_some_and(|f| f.repeated(arg) && f.operand(arg).is_none()) {
            return None;
        }
        if let Some(bytes) = aliases.i32_value(arg) {
            return Some(Place::i32_constant(bytes, arg.ty));
        }
        if (arg.projections.is_empty() && matches!(arg.root, PlaceRoot::Temporary(_)))
            || inputs.is_some_and(|f| f.operand(arg).is_some())
        {
            return Some(arg.clone());
        }
        None
    };
    let old = snapshot(args.get(1)?)?;
    let new = snapshot(args.get(2)?)?;
    if scalar_place_covers_count(aliases, &old, &new) {
        Some(new)
    } else if scalar_place_covers_count(aliases, &new, &old) {
        Some(old)
    } else {
        None
    }
}

impl ResourceCheckEngine<'_> {
    pub(super) fn check_raw_memory(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &mut RawCellAddressAliases,
        pending_reallocs: &mut PendingRawReallocs,
        operation: &RawMemoryOp,
        output: &Place,
        args: &[Place],
        span: Span,
    ) {
        match operation {
            RawMemoryOp::Alloc => {
                pending_reallocs.clear_result(output);
                let args_available =
                    self.ensure_args(cells, args, ResourceCheckOperation::RawMemoryArgument, span);
                if args_available {
                    cells.mark_initialized(output);
                    cells.mark_owned_raw_storage_root(output);
                    raw_aliases.mark(output);
                }
            }
            RawMemoryOp::Load | RawMemoryOp::LoadU8 => {
                pending_reallocs.clear_result(output);
                let cell_ty = match operation {
                    RawMemoryOp::Load => output.ty,
                    RawMemoryOp::LoadU8 => self.types.u8(),
                    _ => unreachable!("load branch contains only raw load operations"),
                };
                self.check_raw_memory_load(cells, raw_aliases, output, args, cell_ty, span);
            }
            RawMemoryOp::Store | RawMemoryOp::StoreU8 => {
                pending_reallocs.clear_result(output);
                let cell_ty = match operation {
                    RawMemoryOp::Store => args.get(1).map(|value| value.ty),
                    RawMemoryOp::StoreU8 => Some(self.types.u8()),
                    _ => unreachable!("store branch contains only raw store operations"),
                };
                self.check_raw_memory_store(cells, raw_aliases, output, args, cell_ty, span);
            }
            RawMemoryOp::Dealloc => {
                pending_reallocs.clear_result(output);
                let Some(address) = args.first() else {
                    cells.mark_initialized(output);
                    raw_aliases.clear(output);
                    return;
                };
                let address = raw_aliases.canonicalize(address);
                let address_available = self.ensure_available(
                    cells,
                    &address,
                    ResourceCheckOperation::RawMemoryDeallocAddress,
                    span,
                );
                let cells_released = self.ensure_no_live_non_copy_raw_cells(
                    cells,
                    raw_aliases,
                    &address,
                    ResourceCheckOperation::RawMemoryDeallocCell,
                    span,
                );
                let collection_slots_released = self.release_collection_slots_for_raw_dealloc(
                    collection_slots,
                    raw_aliases,
                    &address,
                    span,
                );
                if address_available && cells_released && collection_slots_released {
                    let owner_address = raw_aliases.canonicalize_owner_cell_address(&address);
                    cells.apply_raw_cell_lifecycle_event(
                        RawCellLifecycleEvent::ReleaseStorage { address: &address },
                        raw_aliases,
                        self.types,
                    );
                    pending_reallocs.certify_release(&address);
                    pending_reallocs.certify_release(&owner_address);
                    cells.mark_initialized(output);
                    raw_aliases.clear(output);
                }
            }
            RawMemoryOp::Realloc => {
                pending_reallocs.clear_result(output);
                let Some(address) = args.first() else {
                    cells.mark_initialized(output);
                    raw_aliases.clear(output);
                    return;
                };
                let address = raw_aliases.canonicalize(address);
                let address_available = self.ensure_available(
                    cells,
                    &address,
                    ResourceCheckOperation::RawMemoryReallocAddress,
                    span,
                );
                let collection_managed_non_copy_cells = self
                    .certified_collection_managed_non_copy_raw_cells_for_realloc(
                        cells,
                        collection_slots,
                        &address,
                        span,
                    );
                if address_available && collection_managed_non_copy_cells.is_some() {
                    cells.mark_initialized(output);
                    raw_aliases.mark(output);
                    let storage_source = raw_aliases.canonicalize_owner_cell_address(&address);
                    let inputs = self.raw_init_summaries.read_inputs(self.function);
                    let copied = realloc_copy_count(args, raw_aliases, inputs);
                    let variable = copied.is_none()
                        && inputs.is_some_and(|f| args.iter().skip(1).any(|arg| f.repeated(arg)));
                    pending_reallocs.mark_transfer(
                        &address,
                        &storage_source,
                        output,
                        args.get(2)
                            .map(OwnerStorageExtent::payload_bytes)
                            .unwrap_or(OwnerStorageExtent::Unknown),
                        copied,
                        collection_managed_non_copy_cells.unwrap_or_default(),
                    );
                    if variable {
                        pending_reallocs.record_initialized_prefix(
                            self.types, cells, raw_aliases, &address, output, args,
                        );
                    }
                }
            }
            RawMemoryOp::FillBytes => {
                self.check_raw_memory_fill_bytes(
                    cells,
                    raw_aliases,
                    pending_reallocs,
                    output,
                    args,
                    span,
                );
            }
            RawMemoryOp::Fill => {
                self.check_raw_memory_fill_words(
                    cells,
                    raw_aliases,
                    pending_reallocs,
                    output,
                    args,
                    span,
                );
            }
            RawMemoryOp::BulkCopy | RawMemoryOp::BulkMove => {
                self.check_raw_memory_bulk_copy_or_move(
                    cells,
                    raw_aliases,
                    pending_reallocs,
                    output,
                    args,
                    span,
                );
            }
            _ => {
                pending_reallocs.clear_result(output);
                let args_available =
                    self.ensure_args(cells, args, ResourceCheckOperation::RawMemoryArgument, span);
                if args_available {
                    cells.mark_initialized(output);
                    raw_aliases.clear(output);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TypeCtx;
    use alloc::string::String;

    #[test]
    fn realloc_copy_length_is_fixed_before_the_success_check() {
        let ty = TypeCtx::new().i32();
        let mut aliases = RawCellAddressAliases::default();
        let size = Place::local(String::from("size"), ty);
        let args = [Place::local(String::from("src"), ty), Place::i32_constant(4, ty), size.clone()];
        assert_eq!(realloc_copy_count(&args, &aliases, None), None);
        for (bytes, expected) in [(8, 4), (2, 2)] {
            aliases.set_i32_value(&size, bytes);
            let copied = realloc_copy_count(&args, &aliases, None);
            aliases.set_i32_value(&size, 32);
            assert_eq!(copied, Some(Place::i32_constant(expected, ty)));
        }
    }
}
