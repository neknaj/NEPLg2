//! 反復で変化する添字の初回の値を読み出し位置として固定しない。
//! 1 バイトの読み出しに対して 0 ≦ i < n が成立するとき、必要な範囲は
//! 基底から高々 n バイトである。幅や倍率が異なる場合はこの等式を使わない。
use alloc::borrow::Cow;
use crate::layout::storage_size_bytes;
use crate::types::TypeCtx;

use super::cell_state::CellTable;
use super::cell_state_raw_range_cover::raw_byte_range_address_covers;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary_read_guard::{LoopOffset, Operand, ReadGuard, ReadInputs};
use super::initialized_summary_variant_model::RawCellInitializationVariantParamRequirement;
use super::model::{
    CellState, I32ValueCondition, Place, PlaceProjection, ResourceI32RelationOp, ResourceLocal,
    ResourceOffset,
};
use super::place_utils::{raw_memory_cell_place, raw_memory_unknown_offset_cell_place};
use super::summary_projection::{SummaryOffset, SummaryProjection};

mod bound;
pub(super) use bound::payload_limit;
mod constructed;
mod prefix;
pub(super) use prefix::seed_owned_prefixes;
mod term;
use term::CountTerm;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(super) enum ReadByteCount {
    Value(CountTerm),
    Difference(CountTerm, CountTerm),
    Unknown,
    /// 所有する領域の先頭から、非負の長さまでの初期化を呼び出し側に要求する。
    OwnedPrefix(CountTerm),
}

impl ReadByteCount {
    /// 条件を満たす添字の上限を 1 バイトの読み出しだけに適用する。
    pub(super) fn from_loop_offset(
        types: &TypeCtx,
        params: &[ResourceLocal],
        offset: LoopOffset,
        ty: crate::types::TypeId,
    ) -> Self {
        match offset {
            LoopOffset::Below(n) if n.valid(types, params) && storage_size_bytes(types, ty) == 1 => {
                Self::Value(CountTerm::Direct(n))
            }
            _ => Self::Unknown,
        }
    }

    pub(super) fn valid(&self, types: &TypeCtx, params: &[ResourceLocal]) -> bool {
        match self {
            Self::OwnedPrefix(value) => value.valid(types, params),
            Self::Value(value) => !value.selects_payload() && value.valid(types, params),
            Self::Difference(end, start) => !end.selects_payload() && !start.selects_payload()
                && end.valid(types, params) && start.valid(types, params),
            Self::Unknown => true,
        }
    }

    /// 差の展開は一段に限る。再帰呼び出しで射影や演算が増加する場合は、
    /// 必要な長さを復元できない条件として保持する。
    pub(super) fn substitute(
        &self,
        engine: &ResourceCheckEngine<'_>,
        params: &[ResourceLocal],
        inputs: Option<&ReadInputs<'_>>,
        aliases: &RawCellAddressAliases,
        args: &[Place],
        recursive: bool,
    ) -> Self {
        let types = engine.types;
        let map = |term: &CountTerm| term.substitute(types, params, inputs, aliases, args, recursive);
        let mapped = match self {
            Self::Value(value) => {
                if let Some(value) = map(value) {
                    return Self::Value(value);
                }
                if let (false, Some(inputs), CountTerm::Direct(Operand::Parameter(i))) =
                    (recursive, inputs, value)
                {
                    if let Some(arg) = args.get(*i).filter(|arg| !inputs.repeated(arg)) {
                        let capture = |p: &Place| CountTerm::capture(types, params, inputs, aliases, p);
                        for (end, start) in aliases.i32_difference_sources(arg) {
                            if let (Some(end), Some(start)) = (capture(&end), capture(&start)) {
                                return Self::Difference(end, start);
                            }
                        }
                        if let Some(limit) = bound::read_limit(types, inputs, engine.raw_init_summaries, arg) {
                            return Self::Value(CountTerm::Direct(limit));
                        }
                    }
                }
                Self::Unknown
            }
            Self::Difference(end, start) => map(end)
                .zip(map(start))
                .map_or(Self::Unknown, |(end, start)| Self::Difference(end, start)),
            Self::OwnedPrefix(term) => map(term).map_or(Self::Unknown, Self::OwnedPrefix),
            Self::Unknown => Self::Unknown,
        };
        if !recursive && mapped == Self::Unknown {
            if let Some(term) = constructed::input_count(engine, inputs, aliases, args, self) {
                return Self::OwnedPrefix(term);
            }
        }
        mapped
    }

    fn instantiate(
        &self,
        types: &TypeCtx,
        aliases: &RawCellAddressAliases,
        inputs: Option<&ReadInputs<'_>>,
        args: &[Place],
    ) -> Option<Place> {
        match self {
            Self::Value(value) | Self::OwnedPrefix(value) => value.instantiate(types, inputs, args),
            Self::Difference(end, start) => {
                let end = end.instantiate(types, inputs, args)?;
                let start = start.instantiate(types, inputs, args)?;
                let scalar = |p: &Place| match inputs.and_then(|f| f.operand(p)) {
                    Some(Operand::Literal(n)) => Some(n),
                    _ => aliases.i32_value(p),
                };
                let start = scalar(&start)?;
                if start == 0 {
                    return Some(end);
                }
                let len = scalar(&end)?.checked_sub(start)?;
                Some(Place::i32_constant(len, types.i32()))
            }
            Self::Unknown => None,
        }
    }

    /// 先頭だけが初期化されている場合を除外する。部分範囲では先頭と末尾を
    /// 同一の連続した証明と照合し、個別の書き込みは各セルを調べる。
    pub(super) fn covered(
        &self,
        types: &TypeCtx,
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        inputs: Option<&ReadInputs<'_>>,
        args: &[Place],
        address: &Place,
        ty: crate::types::TypeId,
    ) -> bool {
        if storage_size_bytes(types, ty) != 1 {
            return false;
        }
        let Some(count) = self.instantiate(types, aliases, inputs, args) else {
            // 反復ごとに置き換わる所有値は、現在の格納先と長さに対する
            // 初期化の証明を要求する。以前の反復の定数値からは推定しない。
            if let Self::OwnedPrefix(term) = self {
                let Some(count) = term.instantiate(types, None, args) else {
                    return false;
                };
                return aliases.i32_condition_is_known_true(&count, I32ValueCondition::NonNegative)
                    && cells.initialized_raw_byte_ranges().iter().any(|range| {
                        range.count == count && range.ty == ty
                            && super::cell_state_raw_access::exact_address_suffix(
                                &aliases.canonicalize(address), &aliases.canonicalize(&range.address),
                            ).is_some_and(|suffix| suffix.is_empty())
                    });
            }
            let Self::Value(CountTerm::Direct(Operand::Parameter(index))) = self else {
                return false;
            };
            return inputs.zip(args.get(*index)).is_some_and(|(inputs, count)| {
                inputs.loop_interval_is_initialized(cells, aliases, address, count, ty)
            });
        };
        if matches!(self, Self::OwnedPrefix(_))
            && !aliases.i32_condition_is_known_true(&count, I32ValueCondition::NonNegative)
        {
            return false;
        }
        if cells.raw_range_initialized_for_count(address, &count, ty, aliases) {
            return true;
        }
        let Some(n) = aliases.i32_value(&count) else {
            return false;
        };
        if n <= 0 {
            return true;
        }
        let n = n as usize;
        let at = |i| {
            if i == 0 {
                address.clone()
            } else {
                address.clone().with_projection(
                    PlaceProjection::StorageOffset(ResourceOffset::Known(i)), address.ty,
                )
            }
        };
        let last = at(n - 1);
        if cells.initialized_raw_byte_ranges().iter().any(|range| {
            range.ty == ty
                && raw_byte_range_address_covers(range, address, aliases, 1)
                && raw_byte_range_address_covers(range, &last, aliases, 1)
        }) {
            return true;
        }
        // 入力の数値だけに比例する全走査を防ぐ。個別に書き込まれた n 個の
        // 相異なるセルの初期化を示すには、少なくとも n 個の記録が必要である。
        n <= cells.entries().len() && (0..n).all(|i| {
            let cell = raw_memory_cell_place(&at(i), ty);
            matches!(
                cells.availability_state_with_aliases(types, &cell, Some(aliases)),
                CellState::Initialized(_)
            )
        })
    }
}

impl RawCellInitializationVariantParamRequirement {
    /// 引数の番号を保持できる場合は、呼び出し側の正確な添字で検査する。
    /// 記号変位を初回の値に置き換える前に、変化し得る位置を範囲に変換する。
    pub(super) fn dynamic_read(
        &self,
        types: &TypeCtx,
        inputs: Option<&ReadInputs<'_>>,
        args: &[Place],
        summarizing: bool,
    ) -> Option<Self> {
        use ReadGuard::{Relation, Value};
        use ResourceI32RelationOp::{Gt, Lt};
        use SummaryProjection::{Deref, StorageOffset};

        if self.byte_count.is_some() {
            return None;
        }
        let [address @ .., Deref] = self.suffix.as_slice() else { return None };
        // 加算の結合順により、添字は定数変位の前に現れる場合も、
        // 加算済みの数値として現れる場合もある。反復中に変化する添字を
        // 初回の値で固定せず、範囲を導けない読み取りは未知のまま伝える。
        for (at, projection) in address.iter().enumerate().rev() {
            let StorageOffset(offset) = projection else { break };
            let place = match offset {
                SummaryOffset::Known(_) | SummaryOffset::Unknown => continue,
                SummaryOffset::Symbolic { place } | SummaryOffset::Offset { place, .. }
                | SummaryOffset::ScaledSymbolic { place, .. }
                | SummaryOffset::ScaledOffset { place, .. } => place,
            };
            if !place.suffix.is_empty() || types.resolve_id(place.ty) != types.i32() {
                continue;
            }
            let arg = args.get(place.parameter_index)?;
            let Some(inputs) = inputs.filter(|f| f.repeated(arg) && f.operand(arg).is_none()) else {
                continue;
            };
            if self.guards.is_empty() && storage_size_bytes(types, self.ty) == 1 {
                if let Some(read) = inputs.literal_index_limit(arg)
                    .and_then(|limit| self.index_range(address, at, offset, limit))
                {
                    return Some(read);
                }
            }
            if at + 1 != address.len() || !matches!(offset, SummaryOffset::Symbolic { .. }) {
                return Some(self.range_read(at, ReadByteCount::Unknown));
            }
        }
        let [base @ .., StorageOffset(SummaryOffset::Symbolic { place })] = address else {
            return None;
        };
        if !place.suffix.is_empty() || types.resolve_id(place.ty) != types.i32() {
            return None;
        }
        let arg = args.get(place.parameter_index)?;
        if inputs.is_some_and(|f| f.operand(arg).is_some()) {
            return None;
        }
        let repeated = inputs.is_some_and(|f| f.repeated(arg));
        if !summarizing && !repeated {
            return None;
        }
        let index = Operand::Parameter(place.parameter_index);
        let nonnegative = self.guards.iter().any(|guard| {
            matches!(guard, Value(i, I32ValueCondition::NonNegative | I32ValueCondition::Positive)
                if *i == index)
        });
        let bound = self.guards.iter().find_map(|guard| match *guard {
            Relation(i, Lt, n) | Relation(n, Gt, i) if i == index => Some(n),
            _ => None,
        });
        // 通常の呼び出しでは既存の定数変位・係数付きの記号変位も利用できる。
        // ループ中の変化し得る引数には、証明が不足しても初回位置を使わない。
        if !repeated && (!nonnegative || bound.is_none()) {
            return None;
        }
        let byte_count = match bound {
            Some(n) if nonnegative && storage_size_bytes(types, self.ty) == 1 => {
                ReadByteCount::Value(CountTerm::Direct(n))
            }
            _ => ReadByteCount::Unknown,
        };
        Some(self.range_read(base.len(), byte_count))
    }

    /// 0 ≤ i < limit から、倍率を掛ける前の変位と前後の定数変位を含めた
    /// 最初と最後の位置を求める。間隔が 1 を超える場合も全区間の初期化を要求する。
    fn index_range(
        &self,
        address: &[SummaryProjection],
        at: usize,
        offset: &SummaryOffset,
        limit: i32,
    ) -> Option<Self> {
        use SummaryOffset::{Known, Offset, ScaledOffset, ScaledSymbolic, Symbolic};
        use SummaryProjection::StorageOffset;
        let (shift, scale) = match offset {
            Symbolic { .. } => (0, 1),
            Offset { offset, .. } => (*offset, 1),
            ScaledSymbolic { scale, .. } => (0, *scale),
            ScaledOffset { offset, scale, .. } => (*offset, *scale),
            _ => return None,
        };
        let position = |index| {
            let ResourceOffset::Known(n) = super::summary_projection::resource_offset_from_shifted_scaled_i32(
                index, shift, scale,
            )? else { return None };
            Some(n)
        };
        let mut start = position(0)?;
        let width = position(limit.checked_sub(1)?)?.checked_sub(start)?.checked_add(1)?;
        let mut base = address.len();
        for (i, step) in address.iter().enumerate().rev() {
            let StorageOffset(part) = step else { break };
            base = i;
            if i != at {
                let Known(bytes) = part else { return None };
                start = start.checked_add(*bytes)?;
            }
        }
        i32::try_from(start.checked_add(width - 1)?).ok()?;
        let count = CountTerm::Direct(Operand::Literal(i32::try_from(width).ok()?));
        let mut read = self.range_read(base, ReadByteCount::Value(count));
        if start != 0 {
            read.suffix.insert(base, StorageOffset(Known(start)));
        }
        Some(read)
    }

    fn range_read(&self, base_len: usize, byte_count: ReadByteCount) -> Self {
        let mut widened = self.clone();
        widened.suffix.truncate(base_len);
        widened.suffix.push(SummaryProjection::Deref);
        widened.byte_count = Some(byte_count);
        widened
    }

    /// 範囲を証明できなかったときは、先頭 1 セルの初期化で代用しない。
    pub(super) fn unchecked_read<'a>(&self, cell: &'a Place) -> Cow<'a, Place> {
        if self.byte_count.is_some() {
            if let Some((address, _)) = RawCellAddressAliases::cell_address_and_suffix(cell) {
                return Cow::Owned(raw_memory_unknown_offset_cell_place(&address, cell.ty));
            }
        }
        Cow::Borrowed(cell)
    }
}
