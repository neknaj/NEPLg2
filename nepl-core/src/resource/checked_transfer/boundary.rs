//! 一括転送の要素型、要素数および成功条件を呼び出し境界で対応付ける。
//! 転送先と転送元の射影は通常の解放要件が確定したものだけを使う。

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use crate::resource::initialized_summary::RawCellInitializationFunctionSummaryIndex;
use crate::resource::initialized_summary_read_guard::{Operand, ReadInputs};
use crate::resource::model::{
    EffectOp, Place, RawMemoryOp, ResourceCallTarget, ResourceMatchPattern, ResourceOp,
    ResourceTerminator,
};
use crate::resource::result_variant::ResultVariant;
use crate::resource::variant_name::variant_names_match;
use crate::resource_primitives::type_is_raw_pointer;
use crate::types::{TypeCtx, TypeId, TypeKind};

pub(in crate::resource) struct CheckedTransfer {
    pub(in crate::resource) element: TypeId,
    pub(in crate::resource) count: Place,
    pub(in crate::resource) completed: bool,
}

struct Call<'a> {
    name: &'a str,
    effect: &'a EffectOp,
    args: &'a [Place],
}

enum Outcome {
    Forwarded,
    Checked,
    Ignored,
}

impl CheckedTransfer {
    /// 転送が証明された本体まで直接呼び出しをたどる。循環からは証明を得ない。
    /// 戻る方向に実引数の位置と成功条件を対応させ、各呼び出しの要素数を求める。
    pub(in crate::resource) fn at_call(
        types: &TypeCtx,
        index: &RawCellInitializationFunctionSummaryIndex<'_>,
        name: &str,
        effect: &EffectOp,
        args: &[Place],
    ) -> Option<Self> {
        let mut call = Call { name, effect, args };
        let mut seen = BTreeSet::new();
        let mut path = Vec::new();
        let mut checked = loop {
            if let Some(operation) = index.checked_transfer(call.name) {
                break Self::direct(types, operation, call.effect, call.args)?;
            }
            if !seen.insert(call.name) {
                return None;
            }
            let inputs = index.read_inputs(call.name)?;
            let (next, outcome) = Self::forwarding_call(types, index, inputs)?;
            path.push((inputs, call.args, outcome));
            call = next;
        };
        for (inputs, args, outcome) in path.into_iter().rev() {
            checked.count = match inputs.operand(&checked.count)? {
                Operand::Parameter(i) => args.get(i)?.clone(),
                Operand::Literal(n) => Place::i32_constant(n, types.i32()),
            };
            match outcome {
                Outcome::Forwarded => {}
                Outcome::Checked => checked.completed = true,
                Outcome::Ignored if checked.completed => {}
                Outcome::Ignored => return None,
            }
        }
        Some(checked)
    }

    /// 本体が転送を一度だけ実行する直線経路であり、成功時に限り通常復帰するか、
    /// 転送の結果をそのまま返すかを判定する。転送が完了済みなら戻り値は不要である。
    fn forwarding_call<'a>(
        types: &TypeCtx,
        index: &RawCellInitializationFunctionSummaryIndex<'_>,
        inputs: &ReadInputs<'a>,
    ) -> Option<(Call<'a>, Outcome)> {
        let [block] = inputs.function().blocks.as_slice() else {
            return None;
        };
        let ResourceTerminator::Return { value, .. } = &block.terminator else {
            return None;
        };
        let mut call = None;
        let mut completed = false;
        let mut result = None;
        for op in &block.ops {
            match op {
                ResourceOp::Expr { .. }
                | ResourceOp::CallEffect { .. }
                | ResourceOp::EndScope { .. }
                | ResourceOp::RawAddressView { .. } => {}
                ResourceOp::Read { source, output, .. }
                | ResourceOp::Move { source, output, .. }
                | ResourceOp::DeclareLocal {
                    place: output, initializer: Some(source), mutable: false, ..
                } => {
                    if result == Some(source) {
                        result = Some(output);
                    }
                }
                ResourceOp::Call {
                    target: ResourceCallTarget::User { name, non_owning_address_view, .. },
                    effect, args: inner, output, ..
                } => {
                    if call.is_some() {
                        let [input] = inner.as_slice() else { return None };
                        if completed || !effect.is_proof_pure() || result != Some(input) {
                            return None;
                        }
                        let ResourceMatchPattern::Variant(variant) = &index.returning_arm(name)?.pattern
                        else {
                            return None;
                        };
                        if !variant_names_match(variant, ResultVariant::Ok.name()) {
                            return None;
                        }
                        completed = true;
                    } else if *non_owning_address_view && effect.is_proof_pure()
                        && type_is_raw_pointer(types, output.ty) && inner.len() == 1
                    {
                        continue;
                    } else {
                        call = Some(Call { name, effect, args: inner });
                        result = Some(output);
                    }
                }
                _ => return None,
            }
        }
        let outcome = if completed {
            Outcome::Checked
        } else if result == value.as_ref() {
            Outcome::Forwarded
        } else {
            Outcome::Ignored
        };
        Some((call?, outcome))
    }

    fn direct(
        types: &TypeCtx,
        operation: RawMemoryOp,
        effect: &EffectOp,
        args: &[Place],
    ) -> Option<Self> {
        match effect {
            EffectOp::UnsafeMemory { operation: op } if *op == operation => {}
            _ if effect.is_proof_pure() => {}
            _ => return None,
        }
        let [dst, src, count] = args else { return None };
        if !type_is_raw_pointer(types, dst.ty) || !types.same_type(dst.ty, src.ty) {
            return None;
        }
        let TypeKind::Apply { args, .. } = types.get_ref(types.resolve_id(dst.ty)) else {
            return None;
        };
        let [element] = args.as_slice() else { return None };
        Some(Self { element: *element, count: count.clone(), completed: false })
    }
}
