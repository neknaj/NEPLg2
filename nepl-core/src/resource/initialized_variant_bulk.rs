use alloc::string::String;
use alloc::vec::Vec;

use crate::layout::storage_size_bytes;
use crate::resource::cell_state::{raw_addresses_overlap, raw_cell_address_prefix, CellTable};
use crate::resource::cell_state_raw_access::{address_is_identifiable, position};
use crate::resource::checked_transfer::CheckedTransfer;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellInitializationFunctionSummaryIndex,
    RawCellReleaseRequirementKind,
};
use crate::resource::model::{CellState, EffectOp, Place, PlaceProjection, ResourceOffset};
use crate::resource::place_utils::projected_place_with_concrete_type;
use crate::resource::summary_projection::{
    instantiate_summary_suffix_on_base_with_types, SummaryOffset, SummaryProjection,
};
use crate::types::TypeCtx;

use super::{
    InitializedRawRangeUnit, PendingVariantRawByteRangeCount,
    PendingVariantRawByteRangeInitialization, PendingVariantRawCellInitializations,
};

#[cfg(test)]
#[path = "initialized_variant_bulk_tests.rs"]
mod tests;

impl PendingVariantRawCellInitializations {
    /// MemPtr の一括転送では、呼び出し時点で初期化済みの要素だけが
    /// Ok のときに転送先で読み出せる。mem_move は範囲が重なるため、
    /// 書き込み先を失効させる前に転送元の区間を全て確定する。
    pub(in crate::resource) fn record_checked_bulk(
        &mut self,
        types: &TypeCtx,
        cells: &mut CellTable,
        aliases: &RawCellAddressAliases,
        output: &Place,
        args: &[Place],
        summary: &RawCellInitializationFunctionSummary,
        index: &RawCellInitializationFunctionSummaryIndex<'_>,
        effect: &EffectOp,
    ) {
        use RawCellReleaseRequirementKind::{BulkDestination, BulkSource};

        if !summary.param_release_requirements.iter().any(|r| r.kind == BulkDestination) {
            return;
        }
        let address = |which| {
            let mut matches = summary.param_release_requirements.iter().filter(|r| r.kind == which);
            let requirement = matches.next()?;
            if matches.next().is_some() || requirement.suffix.iter().any(|step| {
                matches!(step, SummaryProjection::StorageOffset(offset)
                    if !matches!(offset, SummaryOffset::Known(_)))
            }) {
                return None;
            }
            let arg = aliases.canonicalize(args.get(requirement.param_index)?);
            let projected = instantiate_summary_suffix_on_base_with_types(
                types, args, Some(aliases), &arg, &requirement.suffix, requirement.ty,
            )?;
            Some(aliases.canonicalize(&projected))
        };
        let (Some(transfer), Some(source), Some(destination)) = (
            CheckedTransfer::at_call(types, index, &summary.function, effect, args),
            address(BulkSource),
            address(BulkDestination),
        ) else {
            // 転送先の由来だけが確定した場合も、上書き前の値を復元してはならない。
            for requirement in &summary.param_release_requirements {
                if requirement.kind != RawCellReleaseRequirementKind::BulkDestination {
                    continue;
                }
                let Some(arg) = args.get(requirement.param_index) else { continue };
                let address = requirement.address(
                    types, aliases, args, &summary.type_params, &[], &aliases.canonicalize(arg),
                );
                let mut destination = aliases.canonicalize(&address);
                while matches!(
                    destination.projections.last(),
                    Some(PlaceProjection::StorageOffset(_))
                ) {
                    destination.projections.pop();
                }
                self.invalidate_transfer(types, cells, aliases, output, &destination, None, None);
            }
            return;
        };
        let element = &transfer.element;
        let count = &transfer.count;
        let stride = storage_size_bytes(types, *element);
        if stride == 0 || !types.is_copy(*element) {
            return;
        }
        let value = aliases.i32_value(count);
        if value.is_some_and(|n| n <= 0) || source == destination {
            return;
        }
        // 同じ基点・要素幅の連続範囲が転送元を覆う場合、転送長は呼び出し時の
        // 実引数で表せる。転送先の失効前に根拠を検査し、成功時だけ反映する。
        // 幅 1 の Copy 要素だけは、転送個数がそのまま連続するバイト数となる。
        let unit = if stride == 1 {
            InitializedRawRangeUnit::Bytes
        } else {
            InitializedRawRangeUnit::Elements { stride }
        };
        let ty = types.resolve_named_type_id(types.resolve_id(*element));
        let byte_element = (stride == 1).then_some(ty);
        let transferred_range = |address, count| PendingVariantRawByteRangeInitialization {
            result: output.clone(),
            variant: String::from("Ok"),
            address_arg: address,
            address_suffix: Vec::new(),
            address_ty: types.i32(),
            count,
            unit,
            ty,
            write: super::PendingRangeWrite::Transfer,
        };
        if value.is_none() && cells.initialized_raw_byte_ranges().iter().any(|range| {
            range.covers_typed_source(types, aliases, &source, count, *element, stride)
        }) {
            self.invalidate_transfer(types, cells, aliases, output, &destination, None, byte_element);
            if transfer.completed {
                let count = aliases.canonicalize_range_count(count);
                cells.add_initialized_raw_byte_range(&destination, &count, unit, ty);
                return;
            }
            self.push_unique_byte_range(transferred_range(
                destination,
                PendingVariantRawByteRangeCount::ArgProjection {
                    arg: count.clone(),
                    suffix: Vec::new(),
                    ty: types.i32(),
                },
            ));
            return;
        }
        let bytes = value
            .and_then(|n| (n as usize).checked_mul(stride))
            .filter(|size| *size <= i32::MAX as usize);
        let mut initialized = Vec::new();
        if let Some(length) = bytes {
            let mut transfer = |at: &Place, size: usize| {
                let Some((start, end)) = intersection(&source, length, at, size) else {
                    return;
                };
                if start % stride == 0 && end % stride == 0 {
                    initialized.push((start, end));
                }
            };
            for entry in cells.entries() {
                if matches!(entry.state, CellState::Initialized(ty) if types.same_type(ty, *element))
                    && matches!(entry.place.projections.last(), Some(PlaceProjection::Deref))
                {
                    if let Some(at) = raw_cell_address_prefix(&entry.place) {
                        transfer(&at, stride);
                    }
                }
            }
            for range in cells.initialized_raw_byte_ranges() {
                if types.same_type(range.ty(), *element) {
                    if let Some(size) = extent(aliases, range.count(), range.unit()) {
                        transfer(range.address(), size);
                    }
                }
            }
        }
        self.invalidate_transfer(types, cells, aliases, output, &destination, bytes, byte_element);
        // 要素数に比例する展開を避け、連続した保証を一つの区間にまとめる。
        initialized.sort_unstable();
        let mut iter = initialized.into_iter().peekable();
        while let Some((start, mut end)) = iter.next() {
            while let Some((_, next_end)) = iter.next_if(|(next, _)| *next <= end) {
                end = end.max(next_end);
            }
            let at = if start == 0 && byte_element.is_some() && address_is_identifiable(&destination) {
                destination.clone()
            } else if let Some(at) = advance(&destination, start) {
                at
            } else {
                continue;
            };
            let value = ((end - start) / stride) as i32;
            if transfer.completed {
                cells.add_initialized_raw_byte_range(
                    &at, &Place::i32_constant(value, types.i32()), unit, ty,
                );
                continue;
            }
            self.push_unique_byte_range(transferred_range(
                at,
                PendingVariantRawByteRangeCount::KnownI32 {
                    value,
                    ty: types.i32(),
                },
            ));
        }
    }

    fn invalidate_transfer(
        &mut self,
        types: &TypeCtx,
        cells: &mut CellTable,
        aliases: &RawCellAddressAliases,
        output: &Place,
        destination: &Place,
        bytes: Option<usize>,
        byte_element: Option<crate::types::TypeId>,
    ) {
        // 書き込みは、どの経路でも同じ位置を指す別名と、一部の経路で
        // 同じ位置を指し得る別名の両方に影響する。対象は一度だけ列挙する。
        let destinations = aliases.possible_aliases_for(destination);
        let overlaps_at = |destination: &Place, at: &Place, size: Option<usize>| {
            if at.root != destination.root {
                return false;
            }
            let (Some((base, start)), Some((path, other))) =
                (position(&destination.projections), position(&at.projections))
            else {
                return raw_addresses_overlap(destination, at);
            };
            if base != path {
                return raw_addresses_overlap(destination, at);
            }
            // 長さが不明でも、先に始まる範囲の終端が次の始点以下なら交わらない。
            if start <= other {
                bytes.is_none_or(|length| other - start < length)
            } else {
                size.is_none_or(|length| start - other < length)
            }
        };
        let overlaps = |at: &Place, size: Option<usize>| {
            destinations.iter().any(|target| overlaps_at(target, at, size))
        };
        cells.clear_overwritten_raw_cells(destination, |at, ty| {
            overlaps(at, Some(storage_size_bytes(types, ty)))
        });
        for target in &destinations {
            if target != destination {
                cells.raw_cell_value_flows.clear_under_address(target);
            }
        }
        // 先行する書き込みの Result を後から取り出しても、上書き前の保証を再利用できない。
        self.entries.retain(|entry| {
            if entry.result == *output { return true; }
            let arg = aliases.canonicalize(&entry.arg);
            let place = projected_place_with_concrete_type(types, &arg, &entry.suffix, entry.ty);
            let place = aliases.canonicalize_cell(&place);
            raw_cell_address_prefix(&place)
                .is_none_or(|at| !overlaps(&at, Some(storage_size_bytes(types, entry.ty))))
        });
        self.byte_ranges.retain(|entry| {
            if entry.result == *output { return true; }
            let arg = aliases.canonicalize(&entry.address_arg);
            let address = projected_place_with_concrete_type(
                types,
                &arg,
                &entry.address_suffix,
                entry.address_ty,
            );
            let count = super::pending_variant_count_place(
                types, aliases, &entry.result, &entry.variant, &entry.count,
            );
            !overlaps(&aliases.canonicalize(&address), extent(aliases, &count, entry.unit))
        });
        // 転送範囲外の両端は、転送元の初期化状態によらず以前の値を保つ。
        let mut remainder = Vec::new();
        cells.initialized_raw_byte_ranges.retain(|range| {
            if byte_element.is_some_and(|ty| types.same_type(ty, range.ty()))
                && range.ends_at_address(destination, aliases)
            {
                return true;
            }
            let size = extent(aliases, range.count(), range.unit());
            let mut affected = destinations.iter().filter(|target| {
                overlaps_at(target, range.address(), size)
            });
            let Some(target) = affected.next() else { return true };
            // 複数の位置に書き込み得る場合、一つの候補だけから残存範囲を求められない。
            if affected.next().is_some() {
                return false;
            }
            let (Some(size), Some(length)) = (size, bytes) else {
                return false;
            };
            let Some((start, end)) = intersection(range.address(), size, target, length)
            else {
                return false;
            };
            let unit = unit_width(range.unit());
            if unit > 0 {
                for (begin, limit) in [(0, start), (end, size)] {
                    let begin = begin.div_ceil(unit) * unit;
                    if begin < limit && limit - begin >= unit {
                        if let Some(at) = advance(range.address(), begin) {
                            let mut part = range.clone();
                            part.address = at;
                            part.count =
                                Place::i32_constant(((limit - begin) / unit) as i32, types.i32());
                            remainder.push(part);
                        }
                    }
                }
            }
            false
        });
        cells.extend_initialized_raw_byte_ranges(remainder);
    }
}

fn unit_width(unit: InitializedRawRangeUnit) -> usize {
    match unit {
        InitializedRawRangeUnit::Bytes => 1,
        InitializedRawRangeUnit::Elements { stride } => stride,
    }
}

fn extent(
    aliases: &RawCellAddressAliases,
    count: &Place,
    unit: InitializedRawRangeUnit,
) -> Option<usize> {
    let count = usize::try_from(aliases.i32_value(count)?).ok()?;
    count.checked_mul(unit_width(unit))
}

/// 同じ基底を持つ二つの区間の共通部分を、転送開始位置からの変位で返す。
fn intersection(base: &Place, len: usize, at: &Place, size: usize) -> Option<(usize, usize)> {
    if base.root != at.root {
        return None;
    }
    let (b, start) = position(&base.projections)?;
    let (a, offset) = position(&at.projections)?;
    if b != a {
        return None;
    }
    let lower = start.max(offset);
    let upper = start.checked_add(len)?.min(offset.checked_add(size)?);
    (lower < upper).then(|| (lower - start, upper - start))
}

fn advance(base: &Place, offset: usize) -> Option<Place> {
    let (path, start) = position(&base.projections)?;
    let distance = start.checked_add(offset)?;
    let mut at = base.clone();
    at.projections.truncate(path.len());
    if distance > 0 {
        at.projections
            .push(PlaceProjection::StorageOffset(ResourceOffset::Known(
                distance,
            )));
    }
    Some(at)
}
