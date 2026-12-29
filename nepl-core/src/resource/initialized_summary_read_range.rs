//! 反復で変化する添字の初回の値を読み出し位置として固定しない。
//! 0 ≦ i < n が成立し、変位が i と格納幅の積なら、基底から n 要素分の
//! 初期化を要求する。実際の読み出し幅と変位の倍率が違う場合は適用しない。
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
mod slice;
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
    /// 0 ≦ start ≦ end ≦ limit が成立する区間。呼び出し元で実際の
    /// 区間を直接証明できる場合は、先頭から limit までの初期化を要求しない。
    BoundedSlice { end: Operand, start: Operand, limit: CountTerm },
    /// 読み出しを行う経路上で等しい二つの長さ。どちらの長さからも
    /// 同じ区間を証明できるため、呼び出し元で両方の候補を照合する。
    Equal(CountTerm, CountTerm),
    /// 要素数をバイト数と区別し、呼び出し元でも読み出し型と倍率を照合する。
    Elements { count: CountTerm, stride: usize },
}

impl ReadByteCount {
    fn indexed(types: &TypeCtx, ty: crate::types::TypeId, upper: Operand, stride: usize) -> Self {
        if stride == 0 || storage_size_bytes(types, ty) != stride {
            return Self::Unknown;
        }
        let count = CountTerm::Direct(upper);
        if stride == 1 { Self::Value(count) } else { Self::Elements { count, stride } }
    }

    /// 上限の出所が不変の仮引数か定数であるときに限り、繰り返し範囲を転送する。
    pub(super) fn from_loop_offset(
        types: &TypeCtx,
        params: &[ResourceLocal],
        offset: LoopOffset,
        ty: crate::types::TypeId,
        stride: usize,
    ) -> Self {
        match offset {
            LoopOffset::Below(n) if n.valid(types, params) => Self::indexed(types, ty, n, stride),
            _ => Self::Unknown,
        }
    }

    pub(super) fn valid(
        &self, types: &TypeCtx, params: &[ResourceLocal], ty: crate::types::TypeId,
    ) -> bool {
        match self {
            Self::Elements { count, stride } => *stride > 1
                && storage_size_bytes(types, ty) == *stride
                && !count.selects_payload() && count.valid(types, params),
            Self::OwnedPrefix(value) => value.valid(types, params),
            Self::Value(value) => !value.selects_payload() && value.valid(types, params),
            Self::Difference(end, start) | Self::Equal(end, start) =>
                !end.selects_payload() && !start.selects_payload()
                && end.valid(types, params) && start.valid(types, params),
            Self::BoundedSlice { end, start, limit } => end.valid(types, params)
                && start.valid(types, params) && !limit.selects_payload()
                && matches!(limit, CountTerm::Projected { .. }) && limit.valid(types, params),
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
            Self::Equal(length, original) => {
                let mapped = |term: &CountTerm| {
                    Self::Value(term.clone()).substitute(engine, params, inputs, aliases, args, recursive)
                };
                match (mapped(length), mapped(original)) {
                    (Self::Value(a), Self::Value(b)) if !recursive && a != b => Self::Equal(a, b),
                    (Self::Unknown, b) => b,
                    (a, _) => a,
                }
            }
            Self::BoundedSlice { end, start, limit } => {
                match (map(&CountTerm::Direct(*end)), map(&CountTerm::Direct(*start)), map(limit)) {
                    (Some(CountTerm::Direct(end)), Some(CountTerm::Direct(start)),
                        Some(limit @ CountTerm::Projected { .. })) if !recursive =>
                        Self::BoundedSlice { end, start, limit },
                    (Some(end), Some(start), _) => Self::Difference(end, start),
                    _ => Self::Unknown,
                }
            }
            Self::Elements { count, stride } => map(count)
                .map_or(Self::Unknown, |count| Self::Elements { count, stride: *stride }),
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
            Self::Elements { count, .. } => count.instantiate(types, inputs, args),
            Self::Value(value) | Self::Equal(value, _) | Self::OwnedPrefix(value) =>
                value.instantiate(types, inputs, args),
            Self::BoundedSlice { end, start, .. } => {
                Self::Difference(CountTerm::Direct(*end), CountTerm::Direct(*start))
                    .instantiate(types, aliases, inputs, args)
            }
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
        if let Self::Elements { stride, .. } = self {
            if *stride <= 1 || storage_size_bytes(types, ty) != *stride {
                return false;
            }
            return self.instantiate(types, aliases, inputs, args).is_some_and(|count| {
                Self::range_initialized(types, cells, aliases, address, ty, &count, *stride)
            });
        }
        if storage_size_bytes(types, ty) != 1 {
            return false;
        }
        let initialized = |count: &Place| Self::range_initialized(
            types, cells, aliases, address, ty, count, 1,
        );
        let loop_interval = |value: &CountTerm| {
            let CountTerm::Direct(Operand::Parameter(index)) = value else { return false };
            inputs.zip(args.get(*index)).is_some_and(|(inputs, count)| {
                inputs.loop_interval_is_initialized(cells, aliases, address, count, ty)
            })
        };
        if let Some(count) = self.instantiate(types, aliases, inputs, args) {
            if matches!(self, Self::OwnedPrefix(_))
                && !aliases.i32_condition_is_known_true(&count, I32ValueCondition::NonNegative)
            {
                return false;
            }
            if initialized(&count) {
                return true;
            }
        } else {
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
            if let Self::Value(term) | Self::Equal(term, _) = self {
                if loop_interval(term) {
                    return true;
                }
            }
        }
        let Self::Equal(_, other) = self else { return false };
        match other.instantiate(types, inputs, args) {
            Some(count) => initialized(&count),
            None => loop_interval(other),
        }
    }

    fn range_initialized(
        types: &TypeCtx,
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        address: &Place,
        ty: crate::types::TypeId,
        count: &Place,
        stride: usize,
    ) -> bool {
        if stride == 1 {
            if cells.raw_range_initialized_for_count(address, count, ty, aliases) {
                return true;
            }
        } else {
            // 実行時の i32 の乗算が折り返す可能性があれば、先頭からの連続範囲を仮定しない。
            let bounds = aliases.i32_bounds_with_context(count, &mut Default::default());
            if bounds.min > bounds.max { return false; }
            if bounds.max <= 0 { return true; }
            if bounds.min < 0 || !bounds.scaled_fits(stride) { return false; }
            if cells.initialized_raw_byte_ranges().iter().any(|range| {
                range.covers_typed_source(types, aliases, address, count, ty, stride)
            }) {
                return true;
            }
        }
        let Some(n) = aliases.i32_value(count) else {
            return false;
        };
        if n <= 0 {
            return true;
        }
        let n = n as usize;
        if n.checked_mul(stride).and_then(|bytes| i32::try_from(bytes).ok()).is_none() {
            return false;
        }
        let at = |i| {
            if i == 0 {
                address.clone()
            } else {
                address.clone().with_projection(
                    PlaceProjection::StorageOffset(ResourceOffset::Known(i * stride)), address.ty,
                )
            }
        };
        let last = at(n - 1);
        if cells.initialized_raw_byte_ranges().iter().any(|range| {
            range.ty == ty
                && (stride == 1 || matches!(range.unit(),
                    super::cell_state_raw_range::InitializedRawRangeUnit::Elements { stride: width }
                        if width == stride))
                && raw_byte_range_address_covers(range, address, aliases, stride)
                && raw_byte_range_address_covers(range, &last, aliases, stride)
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
        aliases: &RawCellAddressAliases,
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
            if at + 1 != address.len() || !matches!(offset,
                SummaryOffset::Symbolic { .. } | SummaryOffset::ScaledSymbolic { .. })
            {
                return Some(self.range_read(at, ReadByteCount::Unknown));
            }
        }
        let (base, place, stride) = match address {
            [base @ .., StorageOffset(SummaryOffset::Symbolic { place })] => (base, place, 1),
            [base @ .., StorageOffset(SummaryOffset::ScaledSymbolic { place, scale })] =>
                (base, place, *scale),
            _ => return None,
        };
        if !place.suffix.is_empty() || types.resolve_id(place.ty) != types.i32() {
            return None;
        }
        let arg = args.get(place.parameter_index)?;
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
        if let Some(inputs) = inputs.filter(|f| f.operand(arg).is_some()) {
            // 不変の添字を引数に残したまま上限が集約値のフィールドに移ると、
            // 整数引数間の比較としては表現できない。比較が確認できる段階で
            // 先頭から上限までの初期化を呼び出し元へ要求する。
            if !summarizing || !nonnegative
                || !matches!(inputs.operand(arg), Some(Operand::Parameter(_)))
            {
                return None;
            }
            let Operand::Parameter(limit) = bound? else { return None };
            let count = CountTerm::capture(
                types, &inputs.function().params, inputs, aliases, args.get(limit)?,
            )?;
            if !matches!(count, CountTerm::Projected { .. }) {
                return None;
            }
        }
        // 通常の呼び出しでは既存の定数変位・係数付きの記号変位も利用できる。
        // ループ中の変化し得る引数には、証明が不足しても初回位置を使わない。
        if !repeated && (!nonnegative || bound.is_none()) {
            return None;
        }
        let byte_count = match bound {
            Some(n) if nonnegative => ReadByteCount::indexed(types, self.ty, n, stride),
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
