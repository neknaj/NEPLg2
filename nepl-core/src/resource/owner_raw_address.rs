use crate::resource_primitives::MemoryHelperPrimitive;

pub(super) fn returns_non_owning_address_view(memory: Option<MemoryHelperPrimitive>) -> bool {
    memory.is_some_and(MemoryHelperPrimitive::returns_non_owning_address_view)
}
