use crate::types::{TypeCtx, TypeId};

use super::collection_slot_storage_carrier_walk::CarrierQuery;

pub(super) fn type_can_carry_collection_slot_storage(types: &TypeCtx, ty: TypeId) -> bool {
    CarrierQuery::MayCarryStorage.contains(types, ty)
}

#[cfg(test)]
#[path = "collection_slot_storage_carrier_tests.rs"]
mod tests;
