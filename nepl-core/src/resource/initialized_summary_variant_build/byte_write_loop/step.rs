//! 反復中の値の由来。初回だけ一致する整数やアドレスは根拠に使わない。
//! 現在位置を進める命令が、対応する 1 バイトの格納成功に支配されるか調べる。
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use super::{
    mem_ptr_raw_field_place, Direction, Place, ResourceCheckEngine, ResourceLocal, ResourceOp,
};
use crate::resource::initialized_summary::RawCellReleaseRequirementKind;
use crate::resource::model::{
    EffectOp, PlaceProjection, PlaceRoot, RawAddressViewKind, RawMemoryOp, ResourceCallTarget,
    ResourceExprKind, ResourceOffset,
};
use crate::resource::raw_pointer_type::type_can_carry_checked_pointer_input;
use crate::resource::scalar_primitive::I32ArithmeticPrimitive;
use crate::resource::summary_projection::{
    instantiate_summary_suffix_with_types, SummaryProjection,
};
use crate::resource::variant_name::{match_pattern_variant_name, variant_names_match};
use crate::resource_primitives::type_is_raw_pointer;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Current,
    Next,
    Delta(i32),
    Base(usize),
    Slot(usize),
    Outcome,
}

struct Step<'a, 'b> {
    engine: &'a ResourceCheckEngine<'b>,
    params: &'a [ResourceLocal],
    index: &'a Place,
    direction: Direction,
    values: BTreeMap<PlaceRoot, Value>,
    destination: Option<usize>,
    written: Vec<String>,
    advanced: bool,
}

pub(super) fn destination<'a>(
    engine: &ResourceCheckEngine<'_>,
    params: &'a [ResourceLocal],
    body: &[ResourceOp],
    index: &Place,
    direction: Direction,
) -> Option<&'a Place> {
    let mut values = BTreeMap::new();
    values.insert(index.root.clone(), Value::Current);
    for (i, param) in params.iter().enumerate() {
        if !param.mutable && type_is_raw_pointer(engine.types, param.ty) {
            values.insert(param.place.root.clone(), Value::Base(i));
        }
    }
    let mut step = Step {
        engine,
        params,
        index,
        direction,
        values,
        destination: None,
        written: Vec::new(),
        advanced: false,
    };
    step.scan(body, false)?;
    step.advanced
        .then_some(&params.get(step.destination?)?.place)
}

impl Step<'_, '_> {
    fn value(&self, place: &Place) -> Option<Value> {
        if !place.projections.is_empty() {
            return None;
        }
        self.values.get(&place.root).copied()
    }

    fn scan(&mut self, ops: &[ResourceOp], stored: bool) -> Option<()> {
        use ResourceOp::*;
        for (position, op) in ops.iter().enumerate() {
            match op {
                Expr {
                    kind: ResourceExprKind::LiteralI32(n),
                    output,
                    ..
                } if matches!(*n, 1 | -1) => {
                    self.values.insert(output.root.clone(), Value::Delta(*n));
                }
                Expr { .. } => {}
                Read { source, output, .. } => {
                    if let Some(value) = self.value(source) {
                        self.values.insert(output.root.clone(), value);
                    }
                }
                DeclareLocal {
                    place,
                    initializer,
                    mutable,
                    ..
                } => {
                    self.fresh(place)?;
                    if !mutable {
                        if let Some(value) = initializer.as_ref().and_then(|p| self.value(p)) {
                            self.values.insert(place.root.clone(), value);
                        }
                    }
                }
                Assign { target, value, .. } if target == self.index => {
                    if self.advanced || !stored || self.value(value) != Some(Value::Next) {
                        return None;
                    }
                    self.advanced = true;
                }
                Assign { target, .. } => {
                    self.fresh(target)?;
                    let types = self.engine.types;
                    let ty = types.resolve_id(target.ty);
                    if ty != types.i32() && ty != types.bool() {
                        return None;
                    }
                }
                Branch {
                    then_ops, else_ops, ..
                } => {
                    self.scan(then_ops, stored)?;
                    self.scan(else_ops, stored)?;
                }
                Match {
                    scrutinee, arms, ..
                } => {
                    let checked = self.value(scrutinee) == Some(Value::Outcome);
                    for arm in arms {
                        if let Some(local) = &arm.bind_local {
                            self.fresh(local)?;
                        }
                        let success = checked
                            && match_pattern_variant_name(&arm.pattern).is_some_and(|tag| {
                                self.written.iter().any(|v| variant_names_match(v, &tag))
                            });
                        self.scan(&arm.ops, stored || success)?;
                    }
                }
                CallEffect { effect, .. } if acceptable_effect(effect) => {}
                Call {
                    target,
                    args,
                    output,
                    effect,
                    ..
                } if effect.is_proof_pure() => {
                    // Pure でも引数が指す領域の保持は保証されない。ポインタを
                    // 渡せるのは、同じ入力の変位を表すと検証された呼び出しに限る。
                    if args
                        .iter()
                        .any(|arg| type_can_carry_checked_pointer_input(self.engine.types, arg.ty))
                        && !matches!(
                            (args.as_slice(), ops.get(position + 1)),
                            ([base, _], Some(RawAddressView {
                                source, target, kind: RawAddressViewKind::MemPtrOffset, ..
                            })) if source.root == base.root && target.root == output.root
                        )
                    {
                        return None;
                    }
                    if let ResourceCallTarget::User { name, .. } = target {
                        if self
                            .engine
                            .raw_init_summaries
                            .get(name)
                            .is_some_and(|summary| !summary.param_release_requirements.is_empty())
                        {
                            return None;
                        }
                    }
                    if self.unit_step(target, args) {
                        self.values.insert(output.root.clone(), Value::Next);
                    }
                }
                Call {
                    target: ResourceCallTarget::User { name, .. },
                    args,
                    output,
                    effect:
                        EffectOp::UnsafeMemory {
                            operation: RawMemoryOp::StoreU8,
                        },
                    ..
                } => self.store(name, args, output)?,
                RawAddressView {
                    source,
                    target,
                    kind: RawAddressViewKind::MemPtrOffset,
                    ..
                } => {
                    self.slot(source, target)?;
                }
                RawAddressView {
                    kind: RawAddressViewKind::Offset,
                    ..
                } => {}
                EndScope { locals, .. } => {
                    for local in locals {
                        if local == self.index || self.params.iter().any(|p| p.place == *local) {
                            return None;
                        }
                        self.values.remove(&local.root);
                    }
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn fresh(&self, place: &Place) -> Option<()> {
        (place.projections.is_empty()
            && !self.values.contains_key(&place.root)
            && self.params.iter().all(|p| p.place.root != place.root))
        .then_some(())
    }

    /// 上りでは i < n、下りでは i > 0 が保証されるので、どちらも桁あふれしない。
    fn unit_step(&self, target: &ResourceCallTarget, args: &[Place]) -> bool {
        use I32ArithmeticPrimitive::{Add, Sub};
        use Value::{Current, Delta};
        let [left, right] = args else { return false };
        let Some(op) = I32ArithmeticPrimitive::from_resource_call_target(target) else {
            return false;
        };
        let step = match (op, self.value(left), self.value(right)) {
            (Add, Some(Current), Some(Delta(n))) | (Add, Some(Delta(n)), Some(Current)) => n,
            (Sub, Some(Current), Some(Delta(n))) => -n,
            _ => return false,
        };
        step == if self.direction == Direction::Forward {
            1
        } else {
            -1
        }
    }

    fn slot(&mut self, source: &Place, target: &Place) -> Option<()> {
        let Value::Base(base) = *self.values.get(&source.root)? else {
            return None;
        };
        let [fields @ .., PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place })] =
            source.projections.as_slice()
        else {
            return None;
        };
        let types = self.engine.types;
        let raw = mem_ptr_raw_field_place(types, &self.params[base].place, types.i32());
        let offset = match self.direction {
            Direction::Forward => Value::Current,
            Direction::Backward => Value::Next,
        };
        if fields != raw.projections
            || target.projections != raw.projections
            || self.value(place) != Some(offset)
        {
            return None;
        }
        self.values.insert(target.root.clone(), Value::Slot(base));
        Some(())
    }

    /// 呼び出した定義の要約から、同じ格納先の同じバイトを書いた列挙子だけを選ぶ。
    fn store(&mut self, name: &str, args: &[Place], output: &Place) -> Option<()> {
        let types = self.engine.types;
        let summary = self.engine.raw_init_summaries.get(name)?;
        if self.destination.is_some()
            || summary
                .param_release_requirements
                .iter()
                .any(|r| r.kind != RawCellReleaseRequirementKind::Store)
        {
            return None;
        }
        for cell in &summary.variant_param_cells {
            let arg = args.get(cell.param_index)?;
            let Some(Value::Slot(base)) = self.value(arg) else {
                continue;
            };
            if types.resolve_id(cell.ty) != types.u8() || !type_is_raw_pointer(types, arg.ty) {
                continue;
            }
            let Some((SummaryProjection::Deref, address)) = cell.suffix.split_last() else {
                continue;
            };
            let suffix = instantiate_summary_suffix_with_types(
                types,
                args,
                None,
                arg.ty,
                address,
                types.i32(),
            )?;
            if suffix == mem_ptr_raw_field_place(types, arg, types.i32()).projections {
                if self.destination.is_some_and(|previous| previous != base) {
                    return None;
                }
                self.destination = Some(base);
                self.written.push(cell.variant.clone());
            }
        }
        self.destination?;
        self.values.insert(output.root.clone(), Value::Outcome);
        Some(())
    }
}

fn acceptable_effect(effect: &EffectOp) -> bool {
    effect.is_proof_pure()
        || matches!(
            effect,
            EffectOp::UnsafeMemory {
                operation: RawMemoryOp::StoreU8
            }
        )
}
