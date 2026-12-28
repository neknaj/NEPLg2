use crate::types::{TypeCtx, TypeId};

use super::collection_slot_storage_carrier_walk::CarrierQuery;

pub(super) fn type_carries_collection_slot_owner(types: &TypeCtx, ty: TypeId) -> bool {
    CarrierQuery::OwnsSlots.contains(types, ty)
}
