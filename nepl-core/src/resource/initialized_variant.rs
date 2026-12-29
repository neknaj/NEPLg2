extern crate alloc;

#[path = "initialized_variant_bulk.rs"]
mod bulk;
#[path = "initialized_variant_return.rs"]
mod forwarded;

use alloc::string::String;
use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::cell_state_raw_range::{InitializedRawRangeUnit, ProjectedRawByteRanges};
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_raw_memory_access::raw_memory_load_reads_zero_initialized_runtime_cell;
use super::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellReleaseRequirementKind,
};
use super::initialized_summary_condition::RawCellValueCondition;
use super::initialized_summary_read_guard::ReadInputs;
use super::initialized_summary_variant_model::{
    RawCellInitializationVariantCondition, RawCellInitializationVariantParamRequirement,
    RawCellInitializationVariantValueCondition,
};
use super::initialized_variant_count::{
    pending_variant_count_place, pending_variant_count_source, PendingVariantRawByteRangeCount,
};
use super::model::{I32ValueCondition, Place, ResourceMatchPattern};
use super::owner_extent_summary::instantiate_summary_type;
use super::place_utils::{
    place_suffix_after_prefix, projected_place_with_concrete_type, replace_embedded_place_prefixes,
    replace_place_prefix,
};
use super::report::ResourceCheckOperation;
use super::summary_projection::{
    instantiate_summary_suffix_on_base_with_types, instantiate_summary_suffix_with_types,
};
use super::variant_name::{match_pattern_variant_name, normalize_variant_name, variant_names_match};
use crate::types::TypeCtx;

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingVariantRawCellInitialization {
    result: Place,
    variant: String,
    arg: Place,
    suffix: Vec<super::model::PlaceProjection>,
    ty: crate::types::TypeId,
    holds_raw_address: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingVariantRawByteRangeInitialization {
    result: Place,
    variant: String,
    address_arg: Place,
    address_suffix: Vec<super::model::PlaceProjection>,
    address_ty: crate::types::TypeId,
    count: PendingVariantRawByteRangeCount,
    unit: InitializedRawRangeUnit,
    ty: crate::types::TypeId,
    write: PendingRangeWrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingRangeWrite {
    Replace,
    Fill,
    Transfer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingUnreachableVariant {
    result: Place,
    variant: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingConcreteVariant {
    result: Place,
    fact: VariantFact,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum VariantFact {
    Constructed(String),
    // 通常復帰時の列挙子は初期化範囲の判定に用いる。呼び出し側の
    // 移動と解放は宣言された型に含まれるすべての分岐で検査する。
    Returned(String),
    // 実際の戻り値に存在しない列挙子から束縛した値には読み取り領域がない。
    AbsentPayload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingVariantValueCondition {
    result: Place,
    variant: String,
    place: Place,
    condition: I32ValueCondition,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct PendingVariantRawCellInitializations {
    entries: Vec<PendingVariantRawCellInitialization>,
    byte_ranges: Vec<PendingVariantRawByteRangeInitialization>,
    unreachable_variants: Vec<PendingUnreachableVariant>,
    concrete_variants: Vec<PendingConcreteVariant>,
    value_conditions: Vec<PendingVariantValueCondition>,
}

impl PendingVariantRawCellInitializations {
    pub(super) fn record_call(
        &mut self,
        types: &TypeCtx,
        raw_aliases: &RawCellAddressAliases,
        output: &Place,
        args: &[Place],
        type_args: &[crate::types::TypeId],
        summary: &RawCellInitializationFunctionSummary,
        callee: Option<&ReadInputs<'_>>,
    ) {
        self.clear_result(output);
        self.record_unreachable_variants(
            types,
            raw_aliases,
            output,
            args,
            &summary.type_params,
            type_args,
            &summary.variant_conditions,
        );
        self.record_value_conditions(
            types,
            raw_aliases,
            output,
            args,
            &summary.type_params,
            type_args,
            &summary.variant_conditions,
        );
        for cell in &summary.variant_param_cells {
            let Some(arg) = args.get(cell.param_index) else {
                continue;
            };
            let arg = raw_aliases.canonicalize(arg);
            let cell_ty = instantiate_summary_type(&summary.type_params, type_args, cell.ty);
            let Some(suffix) = instantiate_summary_suffix_with_types(
                types,
                args,
                Some(raw_aliases),
                arg.ty,
                &cell.suffix,
                cell_ty,
            ) else {
                continue;
            };
            self.push_unique_entry(PendingVariantRawCellInitialization {
                result: output.clone(),
                variant: normalize_variant_name(&cell.variant),
                arg,
                suffix,
                ty: cell_ty,
                holds_raw_address: cell.holds_raw_address,
            });
        }
        for range in &summary.variant_param_byte_ranges {
            let Some(address_arg) = args.get(range.address_param_index) else {
                continue;
            };
            let address_arg = raw_aliases.canonicalize(address_arg);
            let address_ty =
                instantiate_summary_type(&summary.type_params, type_args, range.address_ty);
            let Some(address_suffix) = instantiate_summary_suffix_with_types(
                types,
                args,
                Some(raw_aliases),
                address_arg.ty,
                &range.address_suffix,
                address_ty,
            ) else {
                continue;
            };
            let Some(mut count) = pending_variant_count_source(
                types,
                raw_aliases,
                args,
                &summary.type_params,
                type_args,
                &range.count,
            ) else {
                continue;
            };
            if let PendingVariantRawByteRangeCount::VariantPayloadI32 { upper } = &mut count {
                if range.unit != InitializedRawRangeUnit::Bytes
                    || super::place_utils::enum_payload_type(types, output.ty, &range.variant)
                        != Some(types.i32())
                {
                    continue;
                }
                *upper = callee.and_then(|body| {
                    super::initialized_summary_read_range::payload_limit(types, body, &range.variant)
                }).and_then(|index| args.get(index))
                    .filter(|arg| types.resolve_id(arg.ty) == types.i32())
                    .map(|arg| raw_aliases.canonicalize_scalar(arg));
            }
            self.push_unique_byte_range(PendingVariantRawByteRangeInitialization {
                result: output.clone(),
                variant: normalize_variant_name(&range.variant),
                address_arg,
                address_suffix,
                address_ty,
                count,
                unit: range.unit,
                ty: instantiate_summary_type(&summary.type_params, type_args, range.ty),
                write: if summary
                    .param_release_requirements
                    .iter()
                    .any(|requirement| requirement.kind == RawCellReleaseRequirementKind::Fill)
                    && summary
                        .param_release_requirements
                        .iter()
                        .all(|requirement| {
                            requirement.param_index == range.address_param_index
                                && matches!(
                                    requirement.kind,
                                    RawCellReleaseRequirementKind::Fill
                                        | RawCellReleaseRequirementKind::Store
                                )
                        })
                {
                    PendingRangeWrite::Fill
                } else {
                    PendingRangeWrite::Replace
                },
            });
        }
    }

    /// 関数内の読み出しは呼び出し時点の初期化を要する。
    /// 戻り値の利用や、その後の書き込みは判定に影響しない。
    pub(super) fn check_call_reads(
        &self,
        engine: &mut ResourceCheckEngine<'_>,
        cells: &CellTable,
        raw_aliases: &RawCellAddressAliases,
        output: &Place,
        args: &[Place],
        type_args: &[crate::types::TypeId],
        summary: &RawCellInitializationFunctionSummary,
        span: crate::span::Span,
    ) -> bool {
        let mut valid = true;
        let types = engine.types;
        let inputs = engine.raw_init_summaries.read_inputs(engine.function);
        self.for_each_call_read(
            types,
            cells,
            raw_aliases,
            output,
            args,
            type_args,
            summary,
            inputs,
            false,
            |place, requirement| {
                valid &= engine.ensure_available_with_aliases(
                    cells,
                    &requirement.unchecked_read(&place),
                    Some(raw_aliases),
                    ResourceCheckOperation::RawMemoryLoadCell,
                    span,
                );
            },
        );
        valid
    }

    /// 要約の作成時にも、戻り値に依存する到達不能な読み出しを除外する。
    pub(super) fn call_read_conditions(
        types: &TypeCtx,
        raw_aliases: &RawCellAddressAliases,
        output: &Place,
        args: &[Place],
        type_args: &[crate::types::TypeId],
        summary: &RawCellInitializationFunctionSummary,
    ) -> Self {
        let mut pending = Self::default();
        if summary.variant_required_param_cells.iter().any(|cell| cell.variant.is_some()) {
            pending.record_unreachable_variants(
                types,
                raw_aliases,
                output,
                args,
                &summary.type_params,
                type_args,
                &summary.variant_conditions,
            );
        }
        pending
    }

    /// 呼び出し元での証明と、さらに外側への条件の伝播で同じ位置を参照する。
    pub(super) fn for_each_call_read(
        &self,
        types: &TypeCtx,
        cells: &CellTable,
        raw_aliases: &RawCellAddressAliases,
        output: &Place,
        args: &[Place],
        type_args: &[crate::types::TypeId],
        summary: &RawCellInitializationFunctionSummary,
        inputs: Option<&ReadInputs<'_>>,
        summarizing: bool,
        mut visit: impl FnMut(Place, &RawCellInitializationVariantParamRequirement),
    ) {
        for cell in &summary.variant_required_param_cells {
            if cell.variant.as_deref().is_some_and(|v| self.variant_is_unreachable(output, v))
                || cell.guards.iter().any(|guard| guard.excludes(inputs, args))
                || cell.inactive_owned_prefix(types, args, self)
            {
                continue;
            }
            let interval = cell.dynamic_read(types, inputs, args, summarizing, raw_aliases);
            let cell = interval.as_ref().unwrap_or(cell);
            let Some(arg) = args.get(cell.param_index) else {
                continue;
            };
            if self.absent_payload(arg) {
                continue;
            }
            let arg = raw_aliases.canonicalize(arg);
            let cell_ty = instantiate_summary_type(&summary.type_params, type_args, cell.ty);
            let project = |read: &RawCellInitializationVariantParamRequirement| {
                let suffix = instantiate_summary_suffix_with_types(
                    types, args, Some(raw_aliases), arg.ty, &read.suffix, cell_ty,
                )?;
                let place = projected_place_with_concrete_type(types, &arg, &suffix, cell_ty);
                Some(raw_aliases.resolve_nonzero_read(raw_aliases.canonicalize_cell(&place)))
            };
            let Some(place) = project(cell) else { continue };
            if let Some((address, _)) = RawCellAddressAliases::cell_address_and_suffix(&place) {
                let address = raw_aliases.canonicalize(&address);
                let initialized = |at: &Place| match &cell.byte_count {
                    Some(count) => count.covered(
                        types, cells, raw_aliases, inputs, args, at, cell_ty,
                    ),
                    None => cells.raw_cell_initialized_by_byte_range(
                        at, cell_ty, raw_aliases, types,
                    ) || raw_memory_load_reads_zero_initialized_runtime_cell(
                        cells, raw_aliases, at, cell_ty, types,
                    ),
                };
                // 列挙子から取り出したポインタや値引数へ写した範囲は、
                // 別名の代表と異なる起点を持つ。同一性が確定した位置だけを照合する。
                if initialized(&address) || raw_aliases.aliases_for(&address).iter()
                    .any(|alias| cells.raw_cell_is_untracked_external(alias)
                        || (alias != &address && initialized(alias)))
                {
                    continue;
                }
            }
            // 正確な区間を直接証明できないときだけ、同じ基底から上限までを照合する。
            if let Some(prefix) = cell.enclosing_read() {
                if let (Some(base), Some(limit)) = (project(&prefix), &prefix.byte_count) {
                    if let Some((address, _)) = RawCellAddressAliases::cell_address_and_suffix(&base) {
                        if limit.covered(
                            types, cells, raw_aliases, inputs, args,
                            &raw_aliases.canonicalize(&address), cell_ty,
                        ) {
                            continue;
                        }
                    }
                }
            }
            visit(place, cell);
        }
    }

    pub(super) fn apply_match_arm(
        &self,
        types: &TypeCtx,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        scrutinee: &Place,
        pattern: &ResourceMatchPattern,
    ) {
        self.apply_variant(types, cells, raw_aliases, scrutinee, pattern, None);
    }

    /// 値を取り出した枝では、検査に使う長さをその枝の局所変数から参照する。
    /// 直接 match した一時値には永続的な由来を設定できない。
    pub(super) fn apply_bound_arm(
        &mut self,
        types: &TypeCtx,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        scrutinee: &Place,
        arm: &super::model::ResourceMatchArm,
    ) {
        let binding = arm.bind_local.as_ref().filter(|_| {
            !matches!(arm.bind_mode, Some(super::model::ResourceMatchBindMode::Borrowed { .. }))
        });
        if let (Some(bound), ResourceMatchPattern::Variant(selected)) = (binding, &arm.pattern) {
            let absent = self.absent_payload(scrutinee) || self.range_variants().any(|(known, tag)| {
                known == scrutinee && !variant_names_match(tag, selected)
            });
            if absent {
                self.record_variant(bound, VariantFact::AbsentPayload);
            }
        }
        self.apply_variant(types, cells, raw_aliases, scrutinee, &arm.pattern, binding);
    }

    pub(super) fn apply_variant(
        &self,
        types: &TypeCtx,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        scrutinee: &Place,
        pattern: &ResourceMatchPattern,
        binding: Option<&Place>,
    ) {
        let Some(variant) = match_pattern_variant_name(pattern) else {
            return;
        };
        if self
            .concrete_variant(scrutinee)
            .is_some_and(|concrete| concrete != variant)
        {
            return;
        }
        if self.variant_is_unreachable(scrutinee, &variant) {
            return;
        }
        let mut ranges = ProjectedRawByteRanges::default();
        let mut byte_writes = true;
        for range in &self.byte_ranges {
            if range.result != *scrutinee || range.variant != variant {
                continue;
            }
            let address_arg = raw_aliases.canonicalize(&range.address_arg);
            let address = projected_place_with_concrete_type(
                types,
                &address_arg,
                &range.address_suffix,
                range.address_ty,
            );
            let count = match (&range.count, binding) {
                (PendingVariantRawByteRangeCount::VariantPayloadI32 { .. }, Some(value))
                    if types.resolve_id(value.ty) == types.i32() => value.clone(),
                _ => pending_variant_count_place(
                    types, raw_aliases, scrutinee, &variant, &range.count,
                ),
            };
            // 一括転送では呼び出し時に転送先の古い状態を失効させている。
            // 同じ型の fill は、以前に初期化した他の要素の保証を保つ。
            if range.write != PendingRangeWrite::Replace {
                if let Some(length) = raw_aliases.i32_value(&count) {
                    if length <= 0 {
                        continue;
                    }
                    let start = raw_aliases.canonicalize(&address);
                    if range.write == PendingRangeWrite::Fill {
                        cells.initialized_raw_byte_ranges.retain(|old| {
                            types.same_type(old.ty(), range.ty)
                                || !super::cell_state::raw_addresses_overlap(old.address(), &start)
                        });
                    }
                    cells.add_initialized_raw_byte_range(
                        &start,
                        &Place::i32_constant(length, types.i32()),
                        range.unit,
                        range.ty,
                    );
                    continue;
                }
            }
            if let PendingVariantRawByteRangeCount::VariantPayloadI32 { upper } = &range.count {
                // 成功した経路が全て保証する非負の長さを、この列挙子の中だけで用いる。
                raw_aliases.add_i32_condition(&count, I32ValueCondition::NonNegative);
                if let Some(limit) = upper {
                    raw_aliases.add_i32_relation(&count, super::model::ResourceI32RelationOp::Le, limit);
                }
            }
            // 長さをセルに返す場合も、追記先が先頭範囲の末尾と一致すれば
            // その手前のバイトには書き込まない。
            byte_writes &= matches!(range.write, PendingRangeWrite::Replace | PendingRangeWrite::Transfer)
                && range.unit == InitializedRawRangeUnit::Bytes;
            ranges.push(&address, &count, range.unit, range.ty, raw_aliases);
        }
        if byte_writes {
            ranges.apply_counted(cells, raw_aliases);
        } else {
            ranges.apply(cells);
        }
        for condition in &self.value_conditions {
            if condition.result != *scrutinee || condition.variant != variant {
                continue;
            }
            let place = raw_aliases.canonicalize(&condition.place);
            raw_aliases.add_i32_condition(&place, condition.condition);
        }
        for entry in &self.entries {
            if entry.result != *scrutinee || entry.variant != variant {
                continue;
            }
            let arg = raw_aliases.canonicalize(&entry.arg);
            let place = projected_place_with_concrete_type(types, &arg, &entry.suffix, entry.ty);
            let place = raw_aliases.canonicalize_cell(&place);
            cells.mark_initialized_param_cell(types, &place);
            if entry.holds_raw_address {
                mark_known_raw_address(raw_aliases, &place);
            }
        }
    }

    pub(super) fn match_arm_reachable(
        &self,
        scrutinee: &Place,
        pattern: &ResourceMatchPattern,
    ) -> bool {
        let Some(variant) = match_pattern_variant_name(pattern) else {
            return true;
        };
        if let Some(concrete) = self.concrete_variant(scrutinee) {
            return concrete == variant;
        }
        !self.variant_is_unreachable(scrutinee, &variant)
    }

    pub(super) fn concrete_results(&self) -> impl Iterator<Item = (&Place, &str)> {
        self.concrete_variants.iter().filter_map(|entry| match &entry.fact {
            VariantFact::Constructed(tag) => Some((&entry.result, tag.as_str())),
            _ => None,
        })
    }

    pub(super) fn range_variants(&self) -> impl Iterator<Item = (&Place, &str)> {
        self.concrete_variants.iter().filter_map(|entry| match &entry.fact {
            VariantFact::Constructed(tag) | VariantFact::Returned(tag) => {
                Some((&entry.result, tag.as_str()))
            }
            VariantFact::AbsentPayload => None,
        })
    }

    fn absent_payload(&self, argument: &Place) -> bool {
        self.concrete_variants.iter().any(|entry| {
            matches!(entry.fact, VariantFact::AbsentPayload) && entry.result == *argument
        })
    }

    pub(super) fn record_concrete_variant(&mut self, result: &Place, variant: &str) {
        self.record_variant(result, VariantFact::Constructed(normalize_variant_name(variant)));
    }

    pub(super) fn record_returned_range_variant(&mut self, result: &Place, variant: &str) {
        self.record_variant(result, VariantFact::Returned(normalize_variant_name(variant)));
    }

    /// 共有借用の間は列挙子が変わらない。参照先の情報は範囲の判定に限定し、
    /// 元の値の移動可否や書き込みの記録は参照へ複製しない。
    pub(super) fn record_shared_borrow(
        &mut self,
        types: &TypeCtx,
        source: &Place,
        reference: &Place,
        target: &Place,
    ) {
        if self.concrete_variants.is_empty() || !types.same_type(source.ty, target.ty) {
            return;
        }
        use super::model::PlaceProjection::EnumPayload;
        use VariantFact::{AbsentPayload, Constructed, Returned};
        let fact = self.concrete_variants.iter().find_map(|entry| {
            match (source.suffix_after(&entry.result)?, &entry.fact) {
                ([], Constructed(tag) | Returned(tag)) => Some(Returned(tag.clone())),
                ([], AbsentPayload) | ([EnumPayload { .. }], AbsentPayload) => Some(AbsentPayload),
                ([EnumPayload { variant }], Constructed(tag) | Returned(tag))
                    if !variant_names_match(variant, tag) => Some(AbsentPayload),
                _ => None,
            }
        });
        if let Some(fact) = fact {
            if matches!(fact, AbsentPayload) {
                self.record_variant(reference, AbsentPayload);
            }
            self.record_variant(target, fact);
        }
    }

    fn record_variant(&mut self, result: &Place, fact: VariantFact) {
        self.concrete_variants.retain(|entry| entry.result != *result);
        self.push_unique_concrete(PendingConcreteVariant { result: result.clone(), fact });
    }

    pub(super) fn copy_result(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        let copies = self
            .entries
            .iter()
            .filter_map(|entry| {
                let result = replace_place_prefix(&entry.result, source, target)?;
                Some(PendingVariantRawCellInitialization {
                    result,
                    variant: entry.variant.clone(),
                    arg: replace_embedded_place_prefixes(&entry.arg, source, target),
                    suffix: entry.suffix.clone(),
                    ty: entry.ty,
                    holds_raw_address: entry.holds_raw_address,
                })
            })
            .collect::<Vec<_>>();
        let byte_range_copies = self
            .byte_ranges
            .iter()
            .filter_map(|entry| {
                let result = replace_place_prefix(&entry.result, source, target)?;
                Some(PendingVariantRawByteRangeInitialization {
                    result,
                    variant: entry.variant.clone(),
                    address_arg: replace_embedded_place_prefixes(
                        &entry.address_arg,
                        source,
                        target,
                    ),
                    address_suffix: entry.address_suffix.clone(),
                    address_ty: entry.address_ty,
                    count: replace_byte_range_count_prefix(&entry.count, source, target),
                    unit: entry.unit,
                    ty: entry.ty,
                    write: entry.write,
                })
            })
            .collect::<Vec<_>>();
        let unreachable_copies = self
            .unreachable_variants
            .iter()
            .filter_map(|entry| {
                let result = replace_place_prefix(&entry.result, source, target)?;
                Some(PendingUnreachableVariant {
                    result,
                    variant: entry.variant.clone(),
                })
            })
            .collect::<Vec<_>>();
        let concrete_copies = self
            .concrete_variants
            .iter()
            .filter_map(|entry| {
                let result = replace_place_prefix(&entry.result, source, target)?;
                Some(PendingConcreteVariant { result, fact: entry.fact.clone() })
            })
            .collect::<Vec<_>>();
        let value_condition_copies = self
            .value_conditions
            .iter()
            .filter_map(|entry| {
                let result = replace_place_prefix(&entry.result, source, target)?;
                Some(PendingVariantValueCondition {
                    result,
                    variant: entry.variant.clone(),
                    place: replace_embedded_place_prefixes(&entry.place, source, target),
                    condition: entry.condition,
                })
            })
            .collect::<Vec<_>>();
        self.remove_result_at_or_below(target);
        for entry in copies {
            self.push_unique_entry(entry);
        }
        for entry in byte_range_copies {
            self.push_unique_byte_range(entry);
        }
        for entry in unreachable_copies {
            self.push_unique_unreachable(entry);
        }
        for entry in concrete_copies {
            self.push_unique_concrete(entry);
        }
        for entry in value_condition_copies {
            self.push_unique_value_condition(entry);
        }
    }

    pub(super) fn clear_result(&mut self, result: &Place) {
        self.remove_result_at_or_below(result);
    }

    pub(super) fn invalidate_range_inputs(&mut self, changed: &Place) {
        use super::cell_state_raw_range_value::{displacement_depends_on, range_value_depends_on};
        self.byte_ranges.retain_mut(|entry| {
            if let PendingVariantRawByteRangeCount::VariantPayloadI32 { upper } = &mut entry.count {
                if upper.as_ref().is_some_and(|limit| range_value_depends_on(limit, changed)) {
                    *upper = None;
                }
            }
            !range_value_depends_on(&entry.address_arg, changed)
                && !displacement_depends_on(&entry.address_suffix, changed)
                && !matches!(&entry.count,
                    PendingVariantRawByteRangeCount::ArgProjection { arg, suffix, .. }
                        if range_value_depends_on(arg, changed)
                            || displacement_depends_on(suffix, changed))
        });
    }

    pub(super) fn resource_payload_entries_equal(&self, other: &Self) -> bool {
        // 各経路のバリアントに対応する初期化を統合前に照合する。
        self.entries == other.entries && self.byte_ranges == other.byte_ranges
    }

    fn remove_result_at_or_below(&mut self, result: &Place) {
        self.entries
            .retain(|entry| place_suffix_after_prefix(&entry.result, result).is_none());
        self.byte_ranges
            .retain(|entry| place_suffix_after_prefix(&entry.result, result).is_none());
        self.unreachable_variants
            .retain(|entry| place_suffix_after_prefix(&entry.result, result).is_none());
        self.concrete_variants
            .retain(|entry| place_suffix_after_prefix(&entry.result, result).is_none());
        self.value_conditions
            .retain(|entry| place_suffix_after_prefix(&entry.result, result).is_none());
    }

    pub(super) fn merge_path_refs(paths: &[&PendingVariantRawCellInitializations]) -> Self {
        let Some(first) = paths.first() else {
            return Self::default();
        };
        let mut out = Self::default();
        for entry in &first.entries {
            if paths
                .iter()
                .skip(1)
                .all(|path| path.entries.iter().any(|existing| existing == entry))
            {
                out.push_unique_entry(entry.clone());
            }
        }
        for entry in &first.byte_ranges {
            if paths
                .iter()
                .skip(1)
                .all(|path| path.byte_ranges.iter().any(|existing| existing == entry))
            {
                out.push_unique_byte_range(entry.clone());
            }
        }
        for entry in &first.unreachable_variants {
            if paths.iter().skip(1).all(|path| {
                path.unreachable_variants
                    .iter()
                    .any(|existing| existing == entry)
            }) {
                out.push_unique_unreachable(entry.clone());
            }
        }
        for entry in &first.concrete_variants {
            if paths.iter().skip(1).all(|path| {
                path.concrete_variants
                    .iter()
                    .any(|existing| existing == entry)
            }) {
                out.push_unique_concrete(entry.clone());
            }
        }
        for entry in &first.value_conditions {
            if paths.iter().skip(1).all(|path| {
                path.value_conditions
                    .iter()
                    .any(|existing| existing == entry)
            }) {
                out.push_unique_value_condition(entry.clone());
            }
        }
        out
    }

    pub(super) fn concrete_variant(&self, result: &Place) -> Option<&str> {
        self.concrete_results().find_map(|(place, variant)| (place == result).then_some(variant))
    }

    fn record_unreachable_variants(
        &mut self,
        types: &TypeCtx,
        raw_aliases: &RawCellAddressAliases,
        output: &Place,
        args: &[Place],
        summary_type_params: &[crate::types::TypeId],
        type_args: &[crate::types::TypeId],
        conditions: &[RawCellInitializationVariantCondition],
    ) {
        let mut variants = Vec::new();
        for condition in conditions {
            if !variants.iter().any(|variant| variant == &condition.variant) {
                variants.push(condition.variant.clone());
            }
        }
        for variant in variants {
            let mut saw_path = false;
            let mut all_paths_false = true;
            for condition in conditions
                .iter()
                .filter(|condition| condition.variant == variant)
            {
                saw_path = true;
                if !variant_path_condition_is_known_false(
                    types,
                    raw_aliases,
                    args,
                    summary_type_params,
                    type_args,
                    condition,
                ) {
                    all_paths_false = false;
                    break;
                }
            }
            if saw_path && all_paths_false {
                self.push_unique_unreachable(PendingUnreachableVariant {
                    result: output.clone(),
                    variant: normalize_variant_name(&variant),
                });
            }
        }
    }

    fn record_value_conditions(
        &mut self,
        types: &TypeCtx,
        raw_aliases: &RawCellAddressAliases,
        output: &Place,
        args: &[Place],
        summary_type_params: &[crate::types::TypeId],
        type_args: &[crate::types::TypeId],
        conditions: &[RawCellInitializationVariantCondition],
    ) {
        let mut variants = Vec::new();
        for condition in conditions {
            if !variants.iter().any(|variant| variant == &condition.variant) {
                variants.push(condition.variant.clone());
            }
        }
        for variant in variants {
            let viable_paths = conditions
                .iter()
                .filter(|condition| condition.variant == variant)
                .filter(|condition| {
                    !variant_path_condition_is_known_false(
                        types,
                        raw_aliases,
                        args,
                        summary_type_params,
                        type_args,
                        condition,
                    )
                })
                .collect::<Vec<_>>();
            let Some(first_path) = viable_paths.first() else {
                continue;
            };
            for condition in &first_path.conditions {
                if !viable_paths
                    .iter()
                    .skip(1)
                    .all(|path| path.conditions.iter().any(|existing| existing == condition))
                {
                    continue;
                }
                let Some(place) = instantiate_variant_value_condition_place(
                    types,
                    raw_aliases,
                    args,
                    summary_type_params,
                    type_args,
                    condition,
                ) else {
                    continue;
                };
                self.push_unique_value_condition(PendingVariantValueCondition {
                    result: output.clone(),
                    variant: normalize_variant_name(&variant),
                    place,
                    condition: raw_cell_value_condition_to_i32(condition.condition),
                });
            }
        }
    }

    fn variant_is_unreachable(&self, result: &Place, variant: &str) -> bool {
        self.unreachable_variants
            .iter()
            .any(|entry| entry.result == *result && entry.variant == variant)
    }

    fn push_unique_entry(&mut self, entry: PendingVariantRawCellInitialization) {
        if self.entries.iter().any(|existing| existing == &entry) {
            return;
        }
        self.entries.push(entry);
    }

    fn push_unique_byte_range(&mut self, entry: PendingVariantRawByteRangeInitialization) {
        if self.byte_ranges.iter().any(|existing| existing == &entry) {
            return;
        }
        self.byte_ranges.push(entry);
    }

    fn push_unique_unreachable(&mut self, entry: PendingUnreachableVariant) {
        if self
            .unreachable_variants
            .iter()
            .any(|existing| existing == &entry)
        {
            return;
        }
        self.unreachable_variants.push(entry);
    }

    fn push_unique_concrete(&mut self, entry: PendingConcreteVariant) {
        if self
            .concrete_variants
            .iter()
            .any(|existing| existing == &entry)
        {
            return;
        }
        self.concrete_variants.push(entry);
    }

    fn push_unique_value_condition(&mut self, entry: PendingVariantValueCondition) {
        if self
            .value_conditions
            .iter()
            .any(|existing| existing == &entry)
        {
            return;
        }
        self.value_conditions.push(entry);
    }
}

fn variant_path_condition_is_known_false(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    args: &[Place],
    summary_type_params: &[crate::types::TypeId],
    type_args: &[crate::types::TypeId],
    condition: &RawCellInitializationVariantCondition,
) -> bool {
    condition.conditions.iter().any(|condition| {
        variant_value_condition_truth(
            types,
            raw_aliases,
            args,
            summary_type_params,
            type_args,
            condition,
        )
        .is_some_and(|holds| !holds)
    })
}

fn variant_value_condition_truth(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    args: &[Place],
    summary_type_params: &[crate::types::TypeId],
    type_args: &[crate::types::TypeId],
    condition: &RawCellInitializationVariantValueCondition,
) -> Option<bool> {
    let place = instantiate_variant_value_condition_place(
        types,
        raw_aliases,
        args,
        summary_type_params,
        type_args,
        condition,
    )?;
    raw_aliases
        .i32_value(&place)
        .map(|value| condition.condition.holds(value))
}

fn instantiate_variant_value_condition_place(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    args: &[Place],
    summary_type_params: &[crate::types::TypeId],
    type_args: &[crate::types::TypeId],
    condition: &RawCellInitializationVariantValueCondition,
) -> Option<Place> {
    let arg = args.get(condition.param_index)?;
    let condition_ty = instantiate_summary_type(summary_type_params, type_args, condition.ty);
    let place = instantiate_summary_suffix_on_base_with_types(
        types,
        args,
        None,
        arg,
        &condition.suffix,
        condition_ty,
    )?;
    Some(raw_aliases.canonicalize(&place))
}

fn mark_known_raw_address(raw_aliases: &mut RawCellAddressAliases, place: &Place) {
    if !raw_aliases.contains_exact(place) {
        raw_aliases.mark(place);
    }
}

fn raw_cell_value_condition_to_i32(condition: RawCellValueCondition) -> I32ValueCondition {
    match condition {
        RawCellValueCondition::EqZero => I32ValueCondition::EqZero,
        RawCellValueCondition::NeZero => I32ValueCondition::NeZero,
        RawCellValueCondition::Positive => I32ValueCondition::Positive,
        RawCellValueCondition::NonPositive => I32ValueCondition::NonPositive,
        RawCellValueCondition::Negative => I32ValueCondition::Negative,
        RawCellValueCondition::NonNegative => I32ValueCondition::NonNegative,
    }
}

fn replace_byte_range_count_prefix(
    count: &PendingVariantRawByteRangeCount,
    source: &Place,
    target: &Place,
) -> PendingVariantRawByteRangeCount {
    match count {
        PendingVariantRawByteRangeCount::VariantPayloadI32 { upper } => {
            PendingVariantRawByteRangeCount::VariantPayloadI32 {
                upper: upper.as_ref().map(|limit| replace_embedded_place_prefixes(limit, source, target)),
            }
        }
        PendingVariantRawByteRangeCount::ArgProjection { arg, suffix, ty } => {
            PendingVariantRawByteRangeCount::ArgProjection {
                arg: replace_embedded_place_prefixes(arg, source, target),
                suffix: suffix.clone(),
                ty: *ty,
            }
        }
        PendingVariantRawByteRangeCount::KnownI32 { value, ty } => {
            PendingVariantRawByteRangeCount::KnownI32 {
                value: *value,
                ty: *ty,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TypeId;

    fn local(name: &str) -> Place {
        Place::local(String::from(name), TypeId(1))
    }

    fn field0(place: &Place) -> Place {
        place.clone().with_projection(
            super::super::model::PlaceProjection::Field {
                index: 0,
                offset_bytes: 0,
            },
            TypeId(2),
        )
    }

    #[test]
    fn returned_range_tags_do_not_prune_a_match_arm_in_the_caller() {
        let source = local("input");
        let target = local("output");
        let field = field0(&target);
        let mut pending = PendingVariantRawCellInitializations::default();
        pending.record_returned_range_variant(&field0(&source), "Result::Ok");
        pending.copy_result(&source, &target);
        assert!(pending.range_variants().any(|entry| entry == (&field, "Ok")));
        assert_eq!(pending.concrete_variant(&field), None);
        for tag in ["Ok", "Err"] {
            let arm = ResourceMatchPattern::Variant(tag.into());
            assert!(pending.match_arm_reachable(&field, &arm));
        }
        let mut other = pending.clone();
        other.record_returned_range_variant(&field, "Result::Err");
        let merged = PendingVariantRawCellInitializations::merge_path_refs(&[&pending, &other]);
        assert!(!merged.range_variants().any(|(p, _)| p == &field));
        pending.clear_result(&target);
        assert!(!pending.range_variants().any(|(p, _)| p == &field));
    }

    #[test]
    fn copy_result_preserves_concrete_variant_under_aggregate_projection() {
        let source = local("source");
        let target = local("target");
        let mut pending = PendingVariantRawCellInitializations::default();

        pending.record_concrete_variant(&field0(&source), "VecStorage::Empty");
        pending.copy_result(&source, &target);

        assert_eq!(pending.concrete_variant(&field0(&target)), Some("Empty"));
    }

    #[test]
    fn clear_result_removes_concrete_variant_under_aggregate_projection() {
        let target = local("target");
        let mut pending = PendingVariantRawCellInitializations::default();

        pending.record_concrete_variant(&field0(&target), "VecStorage::Empty");
        pending.clear_result(&target);

        assert_eq!(pending.concrete_variant(&field0(&target)), None);
    }
}
