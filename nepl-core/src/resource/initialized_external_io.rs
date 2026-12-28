use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::cell_state_raw_range::InitializedRawRangeUnit;
use super::host_memory_address::host_memory_address_place;
use super::host_memory_contract::{
    host_memory_spans, HostMemoryDirectUnit, HostMemoryDirection, HostMemoryInitializedLength,
    HostMemoryLength, HostMemorySpan,
};
use super::host_size_contract::{dependent_host_memory_spans, host_size_outputs};
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary_read_guard::Operand;
use super::model::{EffectOp, Place, ResourceCallTarget, ResourceOp, ResourceTerminator};
use super::place_utils::raw_memory_cell_place;

impl ResourceCheckEngine<'_> {
    /// 外部関数の戻り値をそのまま返す委譲では、呼び出し側の実引数から
    /// バッファのアドレス、要素数、実際の転送量の格納先を確定できる。
    /// 分岐や別の操作を含む本体には、通常の関数要約だけを適用する。
    pub(super) fn forwarded_host_memory_call(
        &self,
        target: &ResourceCallTarget,
        effect: &EffectOp,
        args: &[Place],
    ) -> Option<(EffectOp, Vec<Place>)> {
        if !matches!(effect, EffectOp::UserCall { .. }) || effect.is_proof_pure() {
            return None;
        }
        let ResourceCallTarget::User { name, .. } = target else { return None };
        let mut inputs = self.raw_init_summaries.read_inputs(name)?;
        let mut seen = Vec::new();
        let mut actual: Option<Vec<Place>> = None;
        loop {
            let function = inputs.function();
            let [block] = function.blocks.as_slice() else { return None };
            let ResourceTerminator::Return { value: Some(result), .. } = &block.terminator else {
                return None;
            };
            let mut call = None;
            for op in &block.ops {
                match op {
                    ResourceOp::Expr { .. }
                    | ResourceOp::Read { .. }
                    | ResourceOp::CallEffect { .. } => {}
                    ResourceOp::EndScope { locals, .. } if locals.is_empty() => {}
                    ResourceOp::Call { target, output, effect, args, .. }
                        if output == result && call.is_none() => {
                        call = Some((target, effect, args));
                    }
                    _ => return None,
                }
            }
            let (target, effect, forwarded) = call?;
            let source = actual.as_deref().unwrap_or(args);
            if source.len() != function.params.len() {
                return None;
            }
            let mapped = forwarded.iter().map(|arg| {
                let value = match inputs.operand(arg)? {
                    Operand::Parameter(i) => source.get(i)?.clone(),
                    Operand::Literal(n) => Place::i32_constant(n, self.types.i32()),
                };
                self.types.same_type(arg.ty, value.ty).then_some(value)
            }).collect::<Option<Vec<_>>>()?;
            if !host_memory_spans(effect).is_empty() {
                return Some((effect.clone(), mapped));
            }
            let ResourceCallTarget::User { name, .. } = target else { return None };
            if effect.is_proof_pure() || seen.contains(&name) {
                return None;
            }
            seen.push(name);
            inputs = self.raw_init_summaries.read_inputs(name)?;
            actual = Some(mapped);
        }
    }

    pub(super) fn apply_external_io_initialized_effect(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        effect: &EffectOp,
        args: &[Place],
    ) {
        for contract in host_memory_spans(effect) {
            self.apply_host_memory_initialized_output(cells, raw_aliases, contract, args);
        }
        for output in host_size_outputs(effect) {
            self.record_host_size_output(raw_aliases, output, args);
        }
        for contract in dependent_host_memory_spans(effect) {
            self.apply_dependent_host_memory_initialized_output(cells, raw_aliases, contract, args);
        }
    }

    fn apply_host_memory_initialized_output(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        contract: &HostMemorySpan,
        args: &[Place],
    ) {
        match *contract {
            HostMemorySpan::Direct {
                address_arg,
                length,
                unit: HostMemoryDirectUnit::I32Cell,
                direction: HostMemoryDirection::Output,
                ..
            } => {
                if let Some(address) = args.get(address_arg) {
                    let address = host_memory_address_place(self.types, raw_aliases, address);
                    self.mark_raw_cell_initialized(cells, raw_aliases, &address, self.types.i32());
                }
                let _ = length;
            }
            HostMemorySpan::Direct {
                address_arg,
                length,
                initialized_length,
                unit: HostMemoryDirectUnit::Bytes,
                direction: HostMemoryDirection::Output,
            } => {
                let Some(address) = args.get(address_arg) else {
                    return;
                };
                let Some(length) = self.host_initialized_length_place(
                    initialized_length,
                    length,
                    args,
                    raw_aliases,
                ) else {
                    return;
                };
                let address = host_memory_address_place(self.types, raw_aliases, address);
                for alias in raw_aliases.raw_address_aliases_for_value(&address) {
                    self.add_initialized_host_byte_range(cells, raw_aliases, &alias, &length);
                }
            }
            HostMemorySpan::IovPayload {
                iovs_arg,
                iov_count_arg,
                transferred_count_arg,
                direction: HostMemoryDirection::Output,
            } => self.apply_iov_read_buffers_initialized(
                cells,
                raw_aliases,
                args.get(iovs_arg),
                args.get(iov_count_arg),
                transferred_count_arg.and_then(|index| args.get(index)),
            ),
            HostMemorySpan::Direct {
                direction: HostMemoryDirection::Input,
                ..
            }
            | HostMemorySpan::IovPayload {
                direction: HostMemoryDirection::Input,
                ..
            }
            | HostMemorySpan::IovDescriptor { .. } => {}
        }
    }

    fn host_initialized_length_place(
        &self,
        initialized_length: HostMemoryInitializedLength,
        span_length: HostMemoryLength,
        args: &[Place],
        raw_aliases: &RawCellAddressAliases,
    ) -> Option<Place> {
        match initialized_length {
            HostMemoryInitializedLength::SameAsLength => {
                span_length.resolve(args, self.types.i32(), raw_aliases)
            }
            HostMemoryInitializedLength::OutputI32Cell { address_arg } => {
                let address = args.get(address_arg)?;
                let address = host_memory_address_place(self.types, raw_aliases, address);
                Some(raw_memory_cell_place(&address, self.types.i32()))
            }
        }
    }

    fn add_initialized_host_byte_range(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        address: &Place,
        length: &Place,
    ) {
        raw_aliases.clear_scalar_facts(address);
        for ty in [self.types.u8(), self.types.i32()] {
            cells.add_initialized_raw_byte_range(
                address,
                length,
                InitializedRawRangeUnit::Bytes,
                ty,
            );
        }
    }
}
