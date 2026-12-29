//! 所有する領域の読み出し条件を関数の入口と呼び出し側で共有する。
//! 関数の入口で利用するのは、条件に依存せず同じ不変引数から取り出せる
//! 所有領域と長さの組だけである。

use alloc::vec::Vec;
use crate::resource::cell_state_raw_range::{InitializedRawByteRange, InitializedRawRangeUnit};
use crate::resource::initialized_prefix_proof::owned_raw_field;
use crate::resource::initialized_variant::PendingVariantRawCellInitializations;
use crate::resource::model::{Place, PlaceProjection, ResourceFunction};
use crate::resource::place_utils::{place_with_suffix, projection_result_type};
use crate::resource::summary_projection::instantiate_summary_suffix_with_types;
use crate::resource::variant_name::variant_names_match;

use super::term::Selector;
use super::{
    CellTable, CountTerm, I32ValueCondition, Operand, RawCellAddressAliases,
    RawCellInitializationVariantParamRequirement, ReadByteCount, ReadGuard, ResourceCheckEngine,
    ResourceLocal, SummaryOffset, SummaryProjection, TypeCtx,
};

#[cfg(test)]
mod tests;

impl RawCellInitializationVariantParamRequirement {
    /// 実引数の列挙子が確定し、所有領域とその長さの両方が別の列挙子に
    /// 属するとき、この読み出しは発生しない。長さを外側に保持する型や
    /// 返却範囲の合流だけに用いる列挙子には適用しない。
    pub(in crate::resource) fn inactive_owned_prefix(
        &self,
        types: &TypeCtx,
        args: &[Place],
        variants: &PendingVariantRawCellInitializations,
    ) -> bool {
        let Some(ReadByteCount::OwnedPrefix(term @ CountTerm::Projected { parameter, .. })) =
            self.byte_count.as_ref()
        else {
            return false;
        };
        if *parameter != self.param_index || !term.selects_payload() {
            return false;
        }
        let Some(root) = args.get(*parameter) else { return false };
        let Some(count) = term.instantiate(types, None, args) else { return false };
        variants.concrete_results().any(|(known, value)| {
            let Some(path) = known.suffix_after(root) else { return false };
            let Some([PlaceProjection::EnumPayload { variant }, ..]) =
                count.suffix_after(known)
            else {
                return false;
            };
            matches!(self.suffix.get(path.len()),
                Some(SummaryProjection::EnumPayload { variant: address })
                    if variant_names_match(variant, address)
                        && !variant_names_match(value, variant)
            )
        })
    }

    /// 更新した所有値の長さを入力の式に戻せない場合、同じ型の所有値が
    /// 引数中に占める位置を照合し、更新前の長さを呼び出しの事前条件とする。
    /// 更新後の読み出しは関数本体で、その時点の長さに対して別途検査する。
    pub(in crate::resource) fn input_prefix_for_update(
        &self,
        types: &TypeCtx,
        args: &[Place],
        params: &[ResourceLocal],
        read: &Self,
        address_path: &[PlaceProjection],
    ) -> Option<ReadByteCount> {
        let ReadByteCount::OwnedPrefix(CountTerm::Projected { parameter, path }) =
            self.byte_count.as_ref()?
        else {
            return None;
        };
        if *parameter != self.param_index || !read.suffix.ends_with(&self.suffix) {
            return None;
        }
        let root = params.get(read.param_index)?;
        let mut ty = root.place.ty;
        let mut selectors = Vec::new();
        for step in address_path.get(..read.suffix.len() - self.suffix.len())? {
            selectors.push(match step {
                PlaceProjection::Field { index, .. } => Selector::Field(*index),
                PlaceProjection::TupleField { index, .. } => Selector::Tuple(*index),
                PlaceProjection::EnumPayload { variant } => Selector::Payload(variant.clone()),
                _ => return None,
            });
            ty = projection_result_type(types, ty, step)?;
        }
        if !types.same_type(ty, args.get(*parameter)?.ty) {
            return None;
        }
        selectors.extend_from_slice(path);
        Some(ReadByteCount::OwnedPrefix(CountTerm::Projected {
            parameter: read.param_index,
            path: selectors.into_boxed_slice(),
        }))
    }

    pub(in crate::resource) fn owned_prefix(
        &self,
        types: &TypeCtx,
        params: &[ResourceLocal],
    ) -> Option<InitializedRawByteRange> {
        let ReadByteCount::OwnedPrefix(term @ CountTerm::Projected { parameter, path }) =
            self.byte_count.as_ref()?
        else {
            return None;
        };
        let param = params.get(self.param_index)?;
        if *parameter != self.param_index
            || param.mutable
            || types.is_copy(param.place.ty)
            || self.ty != types.u8()
            || path.iter().any(|s| matches!(s, Selector::Shared))
            || self.variant.is_some()
            || self.guards.iter().any(|guard| {
                !matches!(guard, ReadGuard::Value(Operand::Literal(_), _)
                    | ReadGuard::Relation(Operand::Literal(_), _, Operand::Literal(_)))
                    || guard.excludes(None, &[])
            })
        {
            return None;
        }
        let path = match self.suffix.as_slice() {
            [path @ .., SummaryProjection::StorageOffset(SummaryOffset::Known(0)),
                SummaryProjection::Deref] => path,
            [path @ .., SummaryProjection::Deref] => path,
            _ => return None,
        };
        let args = params.iter().map(|p| p.place.clone()).collect::<Vec<_>>();
        let suffix = instantiate_summary_suffix_with_types(
            types, &args, None, param.place.ty, path, types.i32(),
        )?;
        let address = place_with_suffix(&param.place, &suffix, types.i32());
        if !owned_raw_field(types, &param.place, &address) {
            return None;
        }
        let count = term.instantiate(types, None, &args)?;
        let range = InitializedRawByteRange {
            address,
            count,
            unit: InitializedRawRangeUnit::Bytes,
            ty: self.ty,
        };
        if term.selects_payload() && !crate::resource::initialized_prefix_proof::range_is_in_output(
            types, &param.place, &range,
        ) {
            return None;
        }
        Some(range)
    }
}

/// 入口で仮定した範囲を越える読み出しも通常の検査の対象となる。
/// 対応する仮引数を未追跡の外部領域として同時に登録してはならない。
pub(in crate::resource) fn seed_owned_prefixes(
    engine: &ResourceCheckEngine<'_>,
    function: &ResourceFunction,
    index: usize,
    cells: &mut CellTable,
    aliases: &mut RawCellAddressAliases,
) -> bool {
    let Some(summary) = engine.raw_init_summaries.get(&function.name) else {
        return false;
    };
    let mut seeded = false;
    for read in &summary.variant_required_param_cells {
        if read.param_index != index {
            continue;
        }
        let Some(range) = read.owned_prefix(engine.types, &function.params) else {
            continue;
        };
        if !seeded {
            aliases.mark(&function.params[index].place);
        }
        aliases.add_i32_condition(&range.count, I32ValueCondition::NonNegative);
        cells.add_initialized_raw_byte_range(
            &range.address, &range.count, range.unit, range.ty,
        );
        seeded = true;
    }
    seeded
}
