//! 再確保で保持する接頭部と、直後に埋める末尾の結合。
//! 反復ごとに容量が変化する場合、初回の複製バイト数を次の反復に引き継がない。

use crate::resource::cell_state::CellTable;
use crate::resource::cell_state_raw_access::{address_is_identifiable, exact_address_suffix};
use crate::resource::cell_state_raw_range::InitializedRawRangeUnit;
use crate::resource::i32_extent_proof::scalar_place_covers_count;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::model::{
    EffectOp, I32ValueCondition, Place, PlaceProjection, PlaceRoot, RawMemoryOp, ResourceOffset,
    ResourceOp,
};
use crate::types::TypeCtx;

use super::{Box, PendingRawRealloc, PendingRawReallocs};

/// 成功が確定するまでは呼び出し結果、確定後は成功した分岐での別名を保持する。
/// 長さには再評価され得る変数の代わりに、呼び出しに渡した値の一時変数を記録する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct InitializedPrefix {
    result: Place,
    old: Place,
    new: Place,
    confirmed: bool,
}

impl PendingRawReallocs {
    pub(in crate::resource) fn record_initialized_prefix(
        &mut self,
        types: &TypeCtx,
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        source: &Place,
        result: &Place,
        args: &[Place],
    ) {
        let [_, old, new] = args else { return };
        let stable = |place: &Place| {
            place.projections.is_empty() && matches!(place.root, PlaceRoot::Temporary(_))
        };
        if !stable(old) || !stable(new) || !address_is_identifiable(source) {
            return;
        }
        let old_count = aliases.canonicalize_scalar(old);
        let full = cells.initialized_raw_byte_ranges().iter().any(|range| {
            range.unit() == InitializedRawRangeUnit::Bytes
                && range.ty() == types.u8()
                && aliases.canonicalize(range.address()) == *source
                && aliases.canonicalize_scalar(range.count()) == old_count
        });
        if full
            && aliases.i32_condition_is_known_true(old, I32ValueCondition::NonNegative)
            && scalar_place_covers_count(aliases, new, old)
        {
            self.initialized_prefix = Some(Box::new(InitializedPrefix {
                result: result.clone(),
                old: old.clone(),
                new: new.clone(),
                confirmed: false,
            }));
        }
    }

    pub(in crate::resource) fn resolve_initialized_prefix(
        &mut self,
        pending: &PendingRawRealloc,
        success: bool,
    ) {
        let Some(prefix) = self.initialized_prefix.as_mut() else {
            return;
        };
        if success && prefix.result == pending.origin {
            prefix.result = pending.result.clone();
            prefix.confirmed = true;
        } else {
            self.initialized_prefix = None;
        }
    }

    /// 再確保から末尾の書き込みまでの間に、元の値や領域を変更し得る操作を認めない。
    pub(in crate::resource) fn retain_initialized_prefix(
        &mut self,
        aliases: &RawCellAddressAliases,
        op: &ResourceOp,
    ) {
        let Some(prefix) = &self.initialized_prefix else {
            return;
        };
        let retain = match op {
            ResourceOp::Expr { .. }
            | ResourceOp::Read { .. }
            | ResourceOp::CallEffect { .. }
            | ResourceOp::RawAddressView { .. }
            | ResourceOp::Branch { .. } => true,
            ResourceOp::DeclareLocal { place, .. } | ResourceOp::Assign { target: place, .. } => {
                let value = aliases.canonicalize_scalar(place);
                *place != prefix.result
                    && value != aliases.canonicalize_scalar(&prefix.old)
                    && value != aliases.canonicalize_scalar(&prefix.new)
            }
            ResourceOp::Call { target, effect, .. } => {
                target.scalar().is_some()
                    || matches!(
                        effect,
                        EffectOp::UnsafeMemory {
                            operation: RawMemoryOp::FillBytes
                        }
                    )
            }
            ResourceOp::RawMemory {
                operation: RawMemoryOp::FillBytes,
                ..
            } => true,
            _ => false,
        };
        if !retain {
            self.initialized_prefix = None;
        }
    }

    /// 再確保で複製するバイト数は、新旧の容量の小さい方である。
    /// 0 ≤ 旧容量 ≤ 新容量 で、変位が旧容量、長さが新旧容量の差なら、
    /// 減算は i32 に収まり、両範囲を合わせた終点は新容量に一致する。
    pub(in crate::resource) fn finish_initialized_prefix(
        &mut self,
        types: &TypeCtx,
        cells: &mut CellTable,
        aliases: &RawCellAddressAliases,
        address: &Place,
        count: &Place,
    ) {
        let Some(prefix) = self.initialized_prefix.take() else {
            return;
        };
        if !prefix.confirmed || !address_is_identifiable(address) {
            return;
        }
        let base = aliases.canonicalize(&prefix.result);
        let Some([PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place })]) =
            exact_address_suffix(address, &base)
        else {
            return;
        };
        let old = aliases.canonicalize_scalar(&prefix.old);
        let new = aliases.canonicalize_scalar(&prefix.new);
        if aliases.canonicalize_scalar(place) != old
            || !aliases.i32_condition_is_known_true(&old, I32ValueCondition::NonNegative)
            || !scalar_place_covers_count(aliases, &new, &old)
            || !aliases
                .i32_difference_sources(count)
                .iter()
                .any(|(end, start)| *end == new && *start == old)
        {
            return;
        }
        cells.add_initialized_raw_byte_range(
            &base,
            &new,
            InitializedRawRangeUnit::Bytes,
            types.u8(),
        );
    }
}
