//! 二つの記号変位を伴う 1 バイトの読み出しを、同一の初期化済み領域と照合する。
//! 反復中の添字には初回の定数を使わず、各反復に共通する厳密な上限を使う。

use alloc::vec::Vec;

use super::ReadInputs;
use crate::resource::cell_state::CellTable;
use crate::resource::cell_state_raw_access::exact_address_suffix;
use crate::resource::cell_state_raw_range_model::InitializedRawRangeUnit;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::model::{
    BorrowKind, I32ValueCondition, Place, PlaceProjection, ResourceI32RelationOp, ResourceOffset,
    ResourceOp, ResourceScalar,
};
use crate::resource::scalar_primitive::{BooleanPrimitive, I32ComparisonPrimitive};
use crate::types::TypeId;

pub(super) struct LoopWindow {
    pub(super) limit: Place,
    pub(super) comparisons: Vec<(Place, Place)>,
}

impl ReadInputs<'_> {
    pub(in crate::resource) fn loop_byte_is_initialized(
        &self,
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        address: &Place,
        ty: TypeId,
    ) -> bool {
        use PlaceProjection::StorageOffset;
        use ResourceOffset::Symbolic;

        if aliases.i32_differences.facts.is_empty() || cells.initialized_raw_byte_ranges().is_empty() {
            return false;
        }
        for alias in aliases.aliases_for(address) {
            let [.., StorageOffset(Symbolic { place: start }), StorageOffset(Symbolic { place: index })]
                = alias.projections.as_slice() else { continue };
            let Some(window) = self.loop_read(index).and_then(|(_, window)| window) else {
                continue;
            };
            if self.repeated(start) {
                continue;
            }
            for range in cells.initialized_raw_byte_ranges() {
                if range.ty() == ty && range.unit() == InitializedRawRangeUnit::Bytes
                    && exact_address_suffix(&alias, range.address()).is_some_and(|tail| tail.len() == 2)
                    && window.fits(aliases, range.count(), start)
                {
                    return true;
                }
            }
        }
        false
    }
}

impl LoopWindow {
    /// 非負の i32 同士の差には桁あふれがない。0 ≤ i < limit と
    /// limit ≤ count − start から 0 ≤ start + i < count が従う。
    fn fits(&self, aliases: &RawCellAddressAliases, count: &Place, start: &Place) -> bool {
        let mut context = Default::default();
        if ![count, start].into_iter().all(|value| {
            aliases.i32_condition_is_known_true_with_context(
                value, I32ValueCondition::NonNegative, &mut context,
            )
        }) {
            return false;
        }
        let counts = aliases.scalar_aliases_for_value_with_context(count, &mut context);
        let starts = aliases.scalar_aliases_for_value_with_context(start, &mut context);
        let mut checked = alloc::collections::BTreeSet::new();
        for difference in aliases.i32_differences.results_for(&counts, &starts) {
            if !checked.insert(difference) {
                continue;
            }
            if aliases.i32_relation_truth(&self.limit, ResourceI32RelationOp::Le, difference)
                == Some(true) || self.entry_implies_limit(aliases, difference)
            {
                return true;
            }
        }
        false
    }

    fn entry_implies_limit(&self, aliases: &RawCellAddressAliases, remaining: &Place) -> bool {
        if self.comparisons.is_empty() {
            return false;
        }
        let limits = aliases.scalar_aliases_for_value(&self.limit);
        let bounds = aliases.scalar_aliases_for_value(remaining);
        self.comparisons.iter().any(|(left, right)| {
            limits.contains(left) && bounds.contains(right)
        })
    }

    /// 本体を一度でも実行した経路では最初の条件が真であった。
    /// 後続の反復でフラグが更新されても、初期値を計算した二つの値の関係は残る。
    /// 論理積の必須項だけをたどり、反復途中のフラグの値には適用しない。
    pub(super) fn entry_comparisons<'a>(
        prefix: &[ResourceOp],
        condition_ops: &'a [ResourceOp],
        condition: &'a Place,
    ) -> Vec<(Place, Place)> {
        let mut comparisons = Vec::new();
        if condition_ops.iter().any(interferes) {
            return comparisons;
        }
        let mut required = alloc::vec![condition];
        for op in condition_ops.iter().rev() {
            match op {
                ResourceOp::Call { target, args, output, .. }
                    if required.contains(&output)
                        && target.scalar() == Some(ResourceScalar::Boolean(BooleanPrimitive::And)) =>
                {
                    required.extend(args);
                }
                ResourceOp::Read { source, output, .. } if required.contains(&output) => {
                    if let Some(pair) = initial_comparison(prefix, source) {
                        comparisons.push(pair);
                    }
                }
                _ => {}
            }
        }
        comparisons
    }
}

fn interferes(op: &ResourceOp) -> bool {
    matches!(op, ResourceOp::Assign { .. } | ResourceOp::Borrow { kind: BorrowKind::Unique, .. }
        | ResourceOp::Branch { .. } | ResourceOp::Loop { .. } | ResourceOp::Match { .. })
}

fn initial_comparison(prefix: &[ResourceOp], flag: &Place) -> Option<(Place, Place)> {
    use I32ComparisonPrimitive::{Ge, Gt, Le, Lt};

    let mut initializer = None;
    for op in prefix.iter().rev() {
        if interferes(op) {
            return None;
        }
        match op {
            ResourceOp::DeclareLocal { place, initializer: value, .. } if place == flag => {
                initializer = value.as_ref();
            }
            ResourceOp::Call { target, args, output, .. } if initializer == Some(output) => {
                let [left, right] = args.as_slice() else { return None };
                return match target.scalar()? {
                    ResourceScalar::Comparison(Le | Lt) => Some((left.clone(), right.clone())),
                    ResourceScalar::Comparison(Ge | Gt) => Some((right.clone(), left.clone())),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    None
}
