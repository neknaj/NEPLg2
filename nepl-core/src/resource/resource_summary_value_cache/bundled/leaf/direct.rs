//! 同じ命令列の中で、解決した直接呼び出しに付随する証拠と結果を照合する。
//! オペランドの一時番号は書き出し時に本体内の出現順へ変換する。

use crate::ast::Effect;
use crate::effects::raw_operation_effect;
use crate::resource::lower_call::resource_effect_from_internal;
use crate::resource::model::{
    EffectOp, Place, PlaceProjection, PlaceRoot, RawAddressViewKind, ResourceCallTarget,
    ResourceExprKind, ResourceOffset, ResourceOp,
};
use crate::scalar_primitives::I32ArithmeticPrimitive;
use crate::types::TypeCtx;

use super::{BodySink, Witness};

impl Witness<'_, '_> {
    pub(super) fn check_direct(&mut self, ops: &[ResourceOp], index: usize) -> Option<()> {
        let ResourceOp::Call {
            target: ResourceCallTarget::User {
                name, type_args, scalar, non_owning_address_view: false,
            },
            effect, args, output, span,
        } = &ops[index] else { return None };
        if !type_args.is_empty() || !matches!(output.root, PlaceRoot::Temporary(_)) {
            return None;
        }
        let targets = self.targets?;
        let (callee, declaration, path) = targets.resolve(name, args, output)?;
        if !matches!(effect, EffectOp::Pure)
            && !matches!(ops[..index].last(),
                Some(ResourceOp::CallEffect { effect: previous, span: at })
                    if previous == effect && at == span)
        {
            return None;
        }
        let tail = &ops[index + 1..];
        let memory = match effect {
            EffectOp::Pure => None,
            EffectOp::UserCall { name: symbol, effect: Effect::Pure } if symbol == name => None,
            EffectOp::InternalAlloc { operation } | EffectOp::UnsafeMemory { operation }
                if scalar.is_none()
                    && resource_effect_from_internal(raw_operation_effect(*operation)) == *effect
                    && targets.admits_scalar_memory_op(callee, *span, *operation) =>
            {
                Some(*operation)
            }
            _ => return None,
        };

        let mut consumed = 0;
        if let Some(operation) = memory {
            let ResourceOp::RawMemory {
                operation: op, args: inputs, output: result, span: at,
            } = tail.first()? else { return None };
            if *op != operation || inputs != args || result != output || at != span {
                return None;
            }
            consumed += 1;
        } else if let Some(ResourceOp::RawAddressView {
            source, target, kind: RawAddressViewKind::Offset, span: at,
        }) = tail.first() {
            if target != output || at != span {
                return None;
            }
            let valid = match *scalar {
                Some(primitive) => {
                    scalar_offset(targets.types, primitive.arithmetic()?, args, output, source)
                }
                None => targets.returns_offset(callee, args, source),
            };
            if !valid {
                return None;
            }
            consumed += 1;
        }
        let result = |op: &ResourceOp| matches!(op,
            ResourceOp::Expr { kind: ResourceExprKind::Call, output: value, ty, span: at }
                if value == output && *ty == output.ty && at == span
        );
        if !result(tail.get(consumed)?) {
            return None;
        }
        consumed += 1;
        // RawMemory と呼び出しにそれぞれ結果の命令を発行する場合も、同じ値に限る。
        if memory.is_some() && tail.get(consumed).is_some_and(result) {
            consumed += 1;
        }

        self.calls.push(callee);
        self.checked_tail = consumed;
        self.write_span(*span)?;
        self.write_str("direct_target");
        self.write_str(&path);
        self.bytes.extend_from_slice(&declaration.start.to_le_bytes());
        self.bytes.extend_from_slice(&declaration.end.to_le_bytes());
        Some(())
    }
}

/// 加減算から得た変位だけを記録する。変位の不明な式から範囲は推論しない。
/// 実引数と演算、既知の変位、記号参照、変位不明は本体の検査記録で区別する。
fn scalar_offset(
    types: &TypeCtx,
    arithmetic: I32ArithmeticPrimitive,
    args: &[Place],
    output: &Place,
    source: &Place,
) -> bool {
    use I32ArithmeticPrimitive::{Add, Sub};
    let [left, right] = args else { return false };
    if !matches!(arithmetic, Add | Sub)
        || ![left, right, output, source].iter().all(|p| types.same_type(p.ty, types.i32()))
    {
        return false;
    }
    let [PlaceProjection::StorageOffset(offset)] = source.projections.as_slice() else {
        return false;
    };
    let other = if source.root == left.root {
        right
    } else if arithmetic == Add && source.root == right.root {
        left
    } else {
        return false;
    };
    match offset {
        ResourceOffset::Known(_) | ResourceOffset::Unknown => true,
        ResourceOffset::Symbolic { place } => arithmetic == Add && place.as_ref() == other,
        _ => false,
    }
}
