use super::collection_slot_state_table::CollectionSlotStateTable;
use super::collection_slot_summary_return_model::CollectionSlotLifecycleReturnSlot;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::model::Place;
use super::summary_projection::instantiate_summary_suffix_on_base_with_types;

impl ResourceCheckEngine<'_> {
    pub(super) fn apply_collection_slot_return_slots(
        &mut self,
        collection_slots: &mut CollectionSlotStateTable,
        aliases: &RawCellAddressAliases,
        args: &[Place],
        output: &Place,
        slots: &[CollectionSlotLifecycleReturnSlot],
    ) {
        for slot in slots {
            let Some(target) = instantiate_summary_suffix_on_base_with_types(
                self.types,
                args,
                Some(aliases),
                output,
                &slot.suffix,
                slot.ty,
            ) else {
                continue;
            };
            collection_slots.set_return_slot_state(&target, slot.state);
        }
    }
}
