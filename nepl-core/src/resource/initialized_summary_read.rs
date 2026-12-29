extern crate alloc;

use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::cell_state::{raw_cell_suffix_after_address, CellTable};
use super::cell_state_raw_range::InitializedRawByteRange;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_raw_memory_access::raw_memory_load_reads_zero_initialized_runtime_cell;
use super::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellReleaseParamRequirement,
};
use super::initialized_summary_variant_model::RawCellInitializationVariantParamRequirement;
use super::initialized_summary_read_guard::{ReadGuard, ReadInputs};
use super::initialized_summary_read_range::ReadByteCount;
use super::initialized_summary_slot_read::CertifiedSlotRead;
use super::initialized_summary_variant_requirement::raw_load_has_local_initialization;
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::model::{
    CellState, Place, PlaceProjection, RawMemoryOp, ResourceLocal, ResourceOffset,
};
use super::place_utils::{place_with_suffix, raw_memory_cell_place};
use super::summary_recursion::widen_recursive_access;
use super::summary_projection::{summary_projection_for_params, SummaryOffset, SummaryProjection};
use super::variant_name::normalize_variant_name;

mod callback;
pub(super) use callback::CallbackReads;

/// 読み出しと解放の事前条件は同じ命令順で求める。書き込みは後続の命令だけに作用する。
pub(super) struct ParamAccessRequirements<'a> {
    /// ループ本体で観測した記号変位。初期化を保証するには全経路の検査を要する。
    pub(super) loop_candidates: Option<Vec<InitializedRawByteRange>>,
    pub(super) releases: &'a mut Vec<RawCellReleaseParamRequirement>,
    pub(super) reads: &'a mut Vec<RawCellInitializationVariantParamRequirement>,
    pub(super) guarded_loads: bool,
    pub(super) slot_reads: &'a [CertifiedSlotRead<'a>],
    pub(super) recursive_targets: &'a [&'a str],
}

impl ParamAccessRequirements<'_> {
    pub(super) fn record_load(
        &mut self,
        types: &TypeCtx,
        inputs: Option<&ReadInputs<'_>>,
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        params: &[ResourceLocal],
        operation: &RawMemoryOp,
        output: &Place,
        args: &[Place],
    ) {
        // 列挙子の構築に至る経路の直接の読み出しは、各経路の条件を付けて収集する。
        if self.guarded_loads {
            return;
        }
        let ty = match operation {
            RawMemoryOp::Load => output.ty,
            RawMemoryOp::LoadU8 => types.u8(),
            _ => return,
        };
        let Some(address) = args.first() else { return };
        let address = aliases.canonicalize(address);
        if raw_load_has_local_initialization(cells, aliases, &address, ty, types)
            || raw_memory_load_reads_zero_initialized_runtime_cell(cells, aliases, &address, ty, types)
            || (ty == types.u8() && inputs.is_some_and(|f| {
                f.loop_byte_is_initialized(cells, aliases, &address, ty)
            }))
        {
            return;
        }
        let start = self.reads.len();
        record_param_read(
            self.reads,
            types,
            aliases,
            params,
            &raw_memory_cell_place(&address, ty),
            inputs,
            None,
            None,
            &[],
            None,
        );
        self.discharge_slot_read(types, output, start);
    }

    fn discharge_slot_read(&mut self, types: &TypeCtx, output: &Place, start: usize) {
        // 先行する読み出しや他の経路が既に要求した条件は削除しない。
        if start < self.reads.len()
            && self.slot_reads.iter().any(|proof| {
                proof.covers(types, output, &self.reads[start..])
            })
        {
            self.reads.truncate(start);
        }
    }

    pub(super) fn record_call(
        &mut self,
        engine: &ResourceCheckEngine<'_>,
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        params: &[ResourceLocal],
        output: &Place,
        args: &[Place],
        type_args: &[TypeId],
        summary: Option<&RawCellInitializationFunctionSummary>,
    ) {
        let Some(summary) = summary else { return };
        if summary.variant_required_param_cells.is_empty() {
            return;
        }
        let types = engine.types;
        let summaries = engine.raw_init_summaries;
        let inputs = summaries.read_inputs(engine.function);
        let start = self.reads.len();
        let recursive = self.recursive_targets.contains(&summary.function.as_str());
        let pending = PendingVariantRawCellInitializations::call_read_conditions(
            types, aliases, output, args, type_args, summary,
        );
        pending.for_each_call_read(
            types,
            cells,
            aliases,
            output,
            args,
            type_args,
            summary,
            inputs,
            true,
            |place, source| {
                if matches!(
                    cells.availability_state_with_aliases(
                        types, &source.unchecked_read(&place), Some(aliases),
                    ),
                    CellState::Initialized(_)
                ) {
                    return;
                }
                // 内側の列挙子の到達可能性は直前に判定済みである。
                // 呼び出し側が同名の列挙子を返す場合にも、両者の条件は独立である。
                record_param_read(
                    self.reads,
                    types,
                    aliases,
                    params,
                    &place,
                    inputs,
                    None,
                    Some(CallReadSource { requirement: source, args, recursive }),
                    &ReadGuard::substitute(inputs, args, &source.guards),
                    source.byte_count.as_ref().map(|count| {
                        count.substitute(engine, params, inputs, aliases, args, recursive)
                    }),
                );
            },
        );
        self.discharge_slot_read(types, output, start);
    }
}

pub(super) struct CallReadSource<'a> {
    requirement: &'a RawCellInitializationVariantParamRequirement,
    args: &'a [Place],
    recursive: bool,
}

/// 事前条件は可能な読み出し位置の和集合である。局所変数依存の位置は未知として
/// 保持する。位置が未確定であることを理由に初期化の必要性を消去してはならない。
pub(super) fn record_param_read(
    out: &mut Vec<RawCellInitializationVariantParamRequirement>,
    types: &TypeCtx,
    aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
    cell: &Place,
    inputs: Option<&ReadInputs<'_>>,
    variant: Option<&str>,
    source: Option<CallReadSource<'_>>,
    inherited: &[ReadGuard],
    byte_count: Option<ReadByteCount>,
) {
    let Some((address, tail)) = RawCellAddressAliases::cell_address_and_suffix(cell) else {
        return;
    };
    let mut guards = None;
    // 関数が集約値から所有者を取り出した場合、そのフィールドを呼び出し側で検査する。
    let mut sources = aliases.possible_aliases_for(&address);
    for index in 0..sources.len() {
        let origin = aliases.stable_scalar_origin(&sources[index]);
        if origin != sources[index] && !sources.contains(&origin) {
            sources.push(origin);
        }
    }
    for alias in sources {
        let candidate = place_with_suffix(&alias, tail, cell.ty);
        for (param_index, param) in params.iter().enumerate() {
            for base in aliases.aliases_for(&param.place) {
                let Some(mut path) = raw_cell_suffix_after_address(&candidate, &base) else {
                    continue;
                };
                let mut count = byte_count.clone();
                // 繰り返し更新される添字を、初回の定数へ変換する前に検査する。
                let indexed = match path.as_slice() {
                    [.., PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place }),
                        PlaceProjection::Deref] => Some((place, 1)),
                    [.., PlaceProjection::StorageOffset(ResourceOffset::ScaledSymbolic { place, scale }),
                        PlaceProjection::Deref] => Some((place, *scale)),
                    _ => None,
                };
                if let Some((place, stride)) = indexed {
                    if let Some(offset) = inputs.and_then(|f| f.loop_offset(place)) {
                        count = Some(if count.is_none() {
                            ReadByteCount::from_loop_offset(types, params, offset, cell.ty, stride)
                        } else {
                            ReadByteCount::Unknown
                        });
                        path.remove(path.len() - 2);
                    }
                }
                let mut suffix = path.iter().map(|projection| {
                    summary_projection_for_params(params, Some(types), Some(aliases), projection)
                        .unwrap_or(SummaryProjection::StorageOffset(SummaryOffset::Unknown))
                }).collect::<Vec<_>>();
                if let Some(source) = source.as_ref().filter(|s| s.recursive) {
                    widen_recursive_access(&source.requirement.suffix, &mut suffix);
                }
                let conditions = guards.get_or_insert_with(|| {
                    // 戻り値の列挙子を選んだ時点で判明した事実は、それ以前の
                    // 読み出しには遡及しない。命令位置で取得した条件だけを用いる。
                    if variant.is_some() {
                        inherited.to_vec()
                    } else {
                        ReadGuard::capture(types, params, aliases, inputs, inherited)
                    }
                });
                let mut read = RawCellInitializationVariantParamRequirement {
                    variant: variant.map(normalize_variant_name),
                    guards: conditions.clone(),
                    byte_count: count,
                    param_index,
                    suffix,
                    ty: cell.ty,
                };
                if variant.is_none() && !source.as_ref().is_some_and(|s| s.recursive) {
                    read.capture_related_length(types, params, aliases);
                }
                if let Some(ReadByteCount::Value(term)) = read.byte_count.as_ref() {
                    let original = read.byte_count.replace(ReadByteCount::OwnedPrefix(term.clone()));
                    if read.owned_prefix(types, params).is_none() {
                        read.byte_count = original;
                    }
                }
                if matches!(read.byte_count, Some(ReadByteCount::Unknown)) {
                    if let Some(count) = source.as_ref().filter(|s| !s.recursive).and_then(|s| {
                        s.requirement.input_prefix_for_update(types, s.args, params, &read, &path)
                    }) {
                        read.byte_count = Some(count);
                    }
                }
                if matches!(read.byte_count, Some(ReadByteCount::OwnedPrefix(_)))
                    && read.owned_prefix(types, params).is_none()
                {
                    read.byte_count = Some(ReadByteCount::Unknown);
                }
                if let Some(earlier) = out.iter_mut().find(|earlier| {
                    earlier.variant == read.variant
                        && earlier.param_index == read.param_index
                        && earlier.byte_count == read.byte_count
                        && earlier.suffix == read.suffix
                        && earlier.ty == read.ty
                }) {
                    // 同じ位置を複数の経路で読む場合、全経路に共通の条件だけを要求する。
                    earlier.guards.retain(|guard| read.guards.contains(guard));
                } else {
                    out.push(read);
                }
            }
        }
    }
}
