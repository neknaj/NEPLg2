extern crate alloc;

use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_i32_condition_context::I32ConditionQueryContext;
use super::initialized_alias_i32_offset::{place_has_raw_address_projection, scalar_alias_rank};
use super::model::Place;

impl RawCellAddressAliases {
    pub(super) fn scalar_aliases_for_value(&self, place: &Place) -> Vec<Place> {
        self.scalar_aliases_for(place)
    }

    pub(super) fn scalar_aliases_for_value_with_context(
        &self,
        place: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> Vec<Place> {
        context.with_scalar_aliases(self, place, |entry| entry.aliases.clone())
    }

    pub(super) fn canonicalize_scalar_with_context(
        &self,
        place: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> Place {
        context.with_scalar_aliases(self, place, |entry| {
            Self::canonical_scalar_index(&entry.aliases)
                .map(|index| &entry.aliases[index])
                .unwrap_or(place)
                .clone()
        })
    }

    pub(super) fn canonical_scalar_index(aliases: &[Place]) -> Option<usize> {
        aliases
            .iter()
            .enumerate()
            .filter(|(_, alias)| !place_has_raw_address_projection(alias))
            .min_by_key(|(_, alias)| scalar_alias_rank(alias))
            .map(|(index, _)| index)
    }

    pub(super) fn scalar_fact_recording_sources(&self, place: &Place) -> Vec<Place> {
        Self::scalar_sources_in_recording_order(place, self.scalar_aliases_for(place))
    }

    /// 代表を先頭に置き、他の候補の相対順序を維持する。
    pub(super) fn scalar_sources_in_recording_order(
        place: &Place,
        mut aliases: Vec<Place>,
    ) -> Vec<Place> {
        let canonical = Self::canonical_scalar_index(&aliases)
            .or_else(|| aliases.iter().position(|alias| alias == place));
        if let Some(index) = canonical {
            aliases[..=index].rotate_right(1);
        } else {
            aliases.insert(0, place.clone());
        }
        aliases
    }
}
