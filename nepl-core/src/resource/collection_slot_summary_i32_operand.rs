use super::collection_slot_summary_model::CollectionSlotLifecycleSummaryI32Operand;
use super::collection_slot_summary_target::summary_place_for_params_with_aliases;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, ResourceLocal};

pub(super) fn summary_i32_operand_for_params_with_aliases(
    params: &[ResourceLocal],
    raw_aliases: &RawCellAddressAliases,
    place: &Place,
) -> Option<CollectionSlotLifecycleSummaryI32Operand> {
    if let Some(operand) = summary_i32_offset_operand_for_params(params, raw_aliases, place) {
        return Some(operand);
    }
    if let Some(summary) = summary_place_for_params_with_aliases(params, raw_aliases, place) {
        return Some(CollectionSlotLifecycleSummaryI32Operand::Place(summary));
    }
    if let Some(value) = raw_aliases.i32_value(place) {
        return Some(CollectionSlotLifecycleSummaryI32Operand::KnownI32 {
            value,
            ty: place.ty,
        });
    }
    // 呼び出しを複数経由すると末尾の削除と追加に伴う差分が別の
    // 一時値に記録される。直接の対応がないときだけ差分を合成する。
    let reachable = raw_aliases.i32_offset_reachable_from(place);
    for (source, difference) in &reachable {
        let Some(base) = summary_place_for_params_with_aliases(params, raw_aliases, source) else {
            continue;
        };
        if reachable.iter().any(|(other, delta)| other == source && delta != difference) {
            return None;
        }
        // 到達表は source - place を保持する。要約には逆方向の変位を用いる。
        let offset = difference.checked_neg()?;
        i32::try_from(offset).ok()?;
        return Some(if offset == 0 {
            CollectionSlotLifecycleSummaryI32Operand::Place(base)
        } else {
            CollectionSlotLifecycleSummaryI32Operand::Offset { base, offset, ty: place.ty }
        });
    }
    None
}

fn summary_i32_offset_operand_for_params(
    params: &[ResourceLocal],
    raw_aliases: &RawCellAddressAliases,
    place: &Place,
) -> Option<CollectionSlotLifecycleSummaryI32Operand> {
    for (source, offset) in raw_aliases.i32_offset_sources(place) {
        let Some(base) = summary_place_for_params_with_aliases(params, raw_aliases, &source) else {
            continue;
        };
        if offset == 0 {
            return Some(CollectionSlotLifecycleSummaryI32Operand::Place(base));
        }
        return Some(CollectionSlotLifecycleSummaryI32Operand::Offset {
            base,
            offset,
            ty: place.ty,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::summary_projection::SummaryPlace;
    use crate::types::TypeCtx;
    use alloc::string::String;

    #[test]
    fn traversal_count_composes_offsets_across_owner_updates() {
        let ty = TypeCtx::new().i32();
        let original = Place::local(String::from("original"), ty);
        let shorter = Place::local(String::from("shorter"), ty);
        let result = Place::local(String::from("result"), ty);
        let params = [ResourceLocal {
            name: String::from("original"),
            ty,
            mutable: false,
            place: original.clone(),
        }];
        let base = SummaryPlace { parameter_index: 0, suffix: Default::default(), ty };
        for (second, total) in [(1, 0), (-1, -2), (4, 3)] {
            let mut aliases = RawCellAddressAliases::default();
            aliases.add_i32_offset(&original, &shorter, -1);
            aliases.add_i32_offset(&shorter, &result, second);
            let expected = if total == 0 {
                CollectionSlotLifecycleSummaryI32Operand::Place(base.clone())
            } else {
                CollectionSlotLifecycleSummaryI32Operand::Offset {
                    base: base.clone(), offset: total, ty,
                }
            };
            assert_eq!(
                summary_i32_operand_for_params_with_aliases(&params, &aliases, &result),
                Some(expected),
            );
            assert_eq!(
                summary_i32_operand_for_params_with_aliases(&[], &aliases, &result),
                None,
            );
        }
    }
}
