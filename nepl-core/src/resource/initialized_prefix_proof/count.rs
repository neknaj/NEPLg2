//! 初期化済みの範囲と、その長さが非負であることは別々に検査する。
//! 長さの証明には、この呼び出しで成立した仮引数の条件だけを使う。

use super::arguments::projected_type;
use super::join::{absent, range_is_in_output};
use super::{I32ValueCondition, Place, RawCellAddressAliases, RawCellInitializationReturnByteRange};
use super::{ResourceCheckState, Vec};
use crate::resource::model::{CellState, PlaceProjection};
use crate::resource::place_utils::place_with_suffix;
use crate::types::TypeCtx;

/// 再帰や予算超過では範囲と長さの保証をまとめて破棄する。
#[derive(Clone, Default)]
pub(in crate::resource) struct ProvenRanges {
    pub(in crate::resource) ranges: Vec<RawCellInitializationReturnByteRange>,
    counts: Vec<Vec<PlaceProjection>>,
}

impl ProvenRanges {
    pub(super) fn from_return(
        ranges: Vec<RawCellInitializationReturnByteRange>,
        types: &TypeCtx,
        state: &ResourceCheckState,
        output: &Place,
    ) -> Self {
        if ranges.is_empty() {
            return Self::default();
        }
        let mut counts = Vec::new();
        for range in state.cells.initialized_raw_byte_ranges() {
            if !range_is_in_output(types, output, range)
                || absent(state, output, &range.count)
                || !nonnegative(types, state, &range.count)
            {
                continue;
            }
            // 固定フィールドと列挙子だけの射影に限定し、局所変数を含む
            // 変位や呼び出し先の一時番号を持ち出さない。
            if let Some(path) = range.count.suffix_after(output) {
                if !counts.iter().any(|p: &Vec<_>| p.as_slice() == path) {
                    counts.push(path.to_vec());
                }
            }
        }
        Self { ranges, counts }
    }

    pub(in crate::resource) fn apply_counts(
        &self,
        types: &TypeCtx,
        aliases: &mut RawCellAddressAliases,
        output: &Place,
    ) {
        for path in &self.counts {
            if projected_type(types, output.ty, path) != Some(types.i32()) {
                continue;
            }
            let count = place_with_suffix(output, path, types.i32());
            apply_bound(aliases, output, &count);
        }
    }
}

pub(super) fn apply_bound(aliases: &mut RawCellAddressAliases, output: &Place, count: &Place) {
    let Some(path) = count.suffix_after(output) else { return };
    if path.iter().any(|p| matches!(p, PlaceProjection::EnumPayload { .. }))
        && !isolated(aliases, count)
    {
        return;
    }
    aliases.i32_facts.add_condition(count, I32ValueCondition::NonNegative);
}

/// 所有領域のない列挙子にも長さが存在することがある。長さ自身の
/// 射影が存在する全経路で符号を確認し、合流後も同じ射影に条件を残す。
pub(super) fn preserve(
    types: &TypeCtx,
    paths: &mut [ResourceCheckState],
    output: &Place,
    count: &Place,
) {
    let mut present = false;
    for state in paths.iter() {
        if absent(state, output, count) {
            // 前の合流で同じ射影に記録した条件は、そのまま再利用できる。
            // 他の変数との関係だけから導いた条件には適用しない。
            let recorded = state.raw_aliases.i32_facts.known_conditions(
                core::slice::from_ref(count),
            ).truth(I32ValueCondition::NonNegative) == Some(true);
            if !matches!(state.cells.availability_state_with_types(types, output), CellState::Initialized(_))
                || (!recorded && !isolated(&state.raw_aliases, count))
            {
                return;
            }
        } else if nonnegative(types, state, count) {
            present = true;
        } else {
            return;
        }
    }
    if present {
        for state in paths {
            state.raw_aliases.i32_facts.add_condition(count, I32ValueCondition::NonNegative);
        }
    }
}

fn nonnegative(types: &TypeCtx, state: &ResourceCheckState, count: &Place) -> bool {
    matches!(state.cells.availability_state_with_types(types, count), CellState::Initialized(_))
        && state.raw_aliases.i32_condition_is_known_true(count, I32ValueCondition::NonNegative)
}

/// タグを選択する前の条件を実引数や兄弟フィールドに伝播させない。
fn isolated(aliases: &RawCellAddressAliases, count: &Place) -> bool {
    aliases.scalar_aliases_for(count).iter().all(|p| p == count)
        && !aliases.can_prove_i32_value_condition_for_value_with_context(
            count, &mut Default::default(),
        )
        && !aliases.i32_differences.facts.iter().any(|fact| {
            fact.operands.iter().any(|values| values.contains(count))
        })
}
