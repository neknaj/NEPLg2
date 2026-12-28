//! 実引数で復帰経路が一意になる集約値の構築を検査する。
//! 所有者の由来は既存の別名要約と構築式の双方で確認する。
//! 不明な演算、可変の仮引数、真偽が確定しない条件には元の条件付き要約を使用する。

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use crate::resource::condition_fact::simple_condition_value_constraint;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::initialized_alias_relation_op::relation_holds;
use crate::resource::initialized_scalar_flow::I32ScalarReturnSummaryIndex;
use crate::resource::initialized_summary::RawCellInitializationFunctionSummaryIndex;
use crate::resource::initialized_summary_read_guard::{Operand, ReadInputs};
use crate::resource::model::{
    AggregateKind, Place, PlaceProjection, PlaceRoot, ResourceCallTarget, ResourceConditionFact,
    ResourceExprKind, ResourceOp, ResourceTerminator,
};
use crate::resource::place_utils::construct_aggregate_field_place;
use crate::types::{TypeCtx, TypeKind};

use super::{classify_mappings, ReturnMapping};

/// 呼び出し先の一時番号はこの検査の中だけで参照する。呼び出し元に渡せるのは
/// 実引数と戻り値のフィールドの対応、またはそのフィールドの確定した定数である。
pub(in crate::resource) fn selected_return_mappings(
    types: &TypeCtx,
    summaries: &RawCellInitializationFunctionSummaryIndex<'_>,
    scalars: &I32ScalarReturnSummaryIndex<'_>,
    aliases: &RawCellAddressAliases,
    output: &Place,
    target: &ResourceCallTarget,
    args: &[Place],
    possible: &[ReturnMapping],
) -> Option<Vec<ReturnMapping>> {
    let conditional = possible.iter().any(|mapping| mapping.conditional);
    if !conditional && !possible.iter().any(|mapping| {
        mapping.target.suffix_after(output).is_some_and(|path| !path.is_empty())
            && args.contains(&mapping.source)
            && !types.is_copy(mapping.source.ty)
            && types.same_type(mapping.source.ty, mapping.target.ty)
            && crate::resource::owner_summary_owner_token_type::type_contains_owner_token(
                types, mapping.source.ty,
            )
    }) {
        return None;
    }
    let ResourceCallTarget::User { name, .. } = target else { return None };
    let ty = types.resolve_named_type_id(types.resolve_id(output.ty));
    if !matches!(
        types.get_ref(ty),
        TypeKind::Struct { .. } | TypeKind::Tuple { .. }
            | TypeKind::Enum { .. } | TypeKind::Apply { .. }
    ) {
        return None;
    }
    let inputs = summaries.read_inputs(name)?;
    let function = inputs.function();
    if function.params.len() != args.len() || !types.same_type(output.ty, function.result) {
        return None;
    }
    let (ops, result) = returned_value(inputs)?;
    let proof = Construction { types, args, possible, output };
    // 条件分岐を含まない構築式も、所有者を格納したフィールドへの移動を伴う。
    // 読み出しと構築だけで既存の対応を再現できたときに限り移動先を確定する。
    if !conditional {
        let fields = proof.fields(inputs, ops, result)?;
        return (fields.len() == possible.len() && possible.iter().all(|m| fields.contains(m)))
            .then_some(fields);
    }
    let (ops, value) = select(types, aliases, inputs, args, ops, result)?;
    let mappings = if let Some(arms) = ops.iter().find_map(|op| match op {
        ResourceOp::Match { output, arms, .. } if output == value => Some(arms),
        _ => None,
    }) {
        // パターンが未確定でも、全分岐が同じ定数を返す部分は保持できる。
        // 解放や代入を伴う経路から所有者の対応は導出しない。
        let mut common = None;
        for arm in arms {
            let fields = proof.fields_or_constants(inputs, scalars, &arm.ops, &arm.value)?;
            if !fields.iter().all(|m| matches!(m.source.root, PlaceRoot::I32Constant(_)))
                || common.as_ref().is_some_and(|prior| *prior != fields)
            {
                return None;
            }
            common = Some(fields);
        }
        common?
    } else {
        proof.fields_or_constants(inputs, scalars, ops, value)?
    };
    if mappings.is_empty() {
        return None;
    }
    Some(classify_mappings(mappings, false, types))
}

fn returned_value<'a>(inputs: &ReadInputs<'a>) -> Option<(&'a [ResourceOp], &'a Place)> {
    let [block] = inputs.function().blocks.as_slice() else { return None };
    let ResourceTerminator::Return { value: Some(value), .. } = &block.terminator else {
        return None;
    };
    Some((&block.ops, value))
}

fn select<'a>(
    types: &TypeCtx,
    aliases: &RawCellAddressAliases,
    inputs: &ReadInputs<'_>,
    args: &[Place],
    ops: &'a [ResourceOp],
    result: &Place,
) -> Option<(&'a [ResourceOp], &'a Place)> {
    let integer = |place: &Place| {
        let operand = inputs.operand(place)?;
        if types.resolve_id(place.ty) != types.i32()
            || !operand.valid(types, &inputs.function().params)
        {
            return None;
        }
        match operand {
            Operand::Literal(n) => Some(n),
            Operand::Parameter(index) => {
                let arg = args.get(index)?;
                if types.resolve_id(arg.ty) != types.i32() {
                    return None;
                }
                aliases.direct_i32_value(arg)
            }
        }
    };
    let mut selected = None;
    for op in ops {
        match op {
            ResourceOp::Branch {
                output, condition_fact: Some(fact), then_ops, then_value, else_ops, else_value, ..
            } if output == result && selected.is_none() => {
                let truth = if let Some((place, condition)) = simple_condition_value_constraint(fact, true) {
                    if let Some(n) = integer(place) {
                        condition.holds(n)
                    } else {
                        let operand = inputs.operand(place)?;
                        if !operand.valid(types, &inputs.function().params) {
                            return None;
                        }
                        let Operand::Parameter(index) = operand else { return None };
                        let arg = args.get(index)?;
                        if types.resolve_id(place.ty) != types.i32()
                            || types.resolve_id(arg.ty) != types.i32()
                        {
                            return None;
                        }
                        argument_condition(aliases, arg, condition)?
                    }
                } else if let ResourceConditionFact::I32Relation { left, op, right } = fact {
                    relation_holds(integer(left)?, *op, integer(right)?)
                } else {
                    return None;
                };
                selected = Some(if truth {
                    (then_ops.as_slice(), then_value)
                } else {
                    (else_ops.as_slice(), else_value)
                });
            }
            ResourceOp::Read { .. } | ResourceOp::Move { .. }
            | ResourceOp::Expr { .. } | ResourceOp::EndScope { .. } => {}
            ResourceOp::Call { target: ResourceCallTarget::User { scalar: Some(_), .. }, .. } => {}
            ResourceOp::CallEffect { effect, .. } if effect.is_proof_pure() => {}
            _ => return None,
        }
    }
    selected
}

/// 非負の整数同士で被減数が大きい場合、差は正の i32 となる。
/// 差が不明な場合は双方の復帰経路を残す。
fn argument_condition(
    aliases: &RawCellAddressAliases,
    argument: &Place,
    condition: crate::resource::model::I32ValueCondition,
) -> Option<bool> {
    use crate::resource::model::{I32ValueCondition, ResourceI32RelationOp};
    if let Some(truth) = aliases.i32_condition_truth(argument, condition) {
        return Some(truth);
    }
    for (end, start) in aliases.i32_difference_sources(argument) {
        if aliases.i32_condition_is_known_true(&start, I32ValueCondition::NonNegative)
            && aliases.i32_relation_truth(&end, ResourceI32RelationOp::Ge, &start) == Some(true)
            && aliases.i32_relation_truth(&end, ResourceI32RelationOp::Ne, &start) == Some(true)
        {
            return Some(condition.holds(1));
        }
    }
    None
}

struct Construction<'a> {
    types: &'a TypeCtx,
    args: &'a [Place],
    possible: &'a [ReturnMapping],
    output: &'a Place,
}

impl Construction<'_> {
    /// 引数なしの関数の戻り値には、整数要約で確定した定数を使う。
    /// 未確定の列挙型の値や異なる型に同じオフセットを適用しない。
    fn fields_or_constants(
        &self,
        inputs: &ReadInputs<'_>,
        scalars: &I32ScalarReturnSummaryIndex<'_>,
        ops: &[ResourceOp],
        result: &Place,
    ) -> Option<Vec<ReturnMapping>> {
        if !matches!(result.root, PlaceRoot::Temporary(_)) || !result.projections.is_empty() {
            return None;
        }
        if let Some(name) = ops.iter().find_map(|op| match op {
            ResourceOp::Call {
                target: ResourceCallTarget::User { name, .. }, output, args, effect, ..
            } if output == result && args.is_empty() && effect.is_proof_pure() => Some(name),
            _ => None,
        }) {
            if !ops.iter().all(|op| match op {
                ResourceOp::Call { output, .. } => output == result,
                ResourceOp::CallEffect { effect, .. } => effect.is_proof_pure(),
                ResourceOp::Expr { .. } | ResourceOp::EndScope { .. } => true,
                _ => false,
            }) {
                return None;
            }
            let callee = scalars.get(name)?;
            if !callee.parameters.is_empty() || !self.types.same_type(result.ty, self.output.ty) {
                return None;
            }
            let mut fields = Vec::new();
            for fact in &callee.facts.constants {
                if self.types.resolve_id(fact.scalar_ty) != self.types.i32()
                    || fact.return_projection.is_empty()
                    || !fact.return_projection.iter().all(|p| matches!(
                        p, PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. }
                    ))
                {
                    return None;
                }
                fields.push(ReturnMapping {
                    source: Place::i32_constant(fact.value, self.types.i32()),
                    target: super::projected_place_with_concrete_type(
                        self.types, self.output, &fact.return_projection, fact.scalar_ty,
                    ),
                    conditional: false,
                });
            }
            Some(fields)
        } else {
            self.fields(inputs, ops, result)
        }
    }

    /// 一時値の生成位置を索引化して、返却される構築式から各引数まで逆向きにたどる。
    /// 同一の一時値を複数回展開する式や循環を対象から外す。
    fn fields(
        &self,
        inputs: &ReadInputs<'_>,
        ops: &[ResourceOp],
        value: &Place,
    ) -> Option<Vec<ReturnMapping>> {
        let mut constructors = BTreeMap::new();
        for op in ops {
            match op {
                ResourceOp::Construct { output, kind, inputs, .. } => {
                    let arity_ok = match kind {
                        AggregateKind::Struct { field_offsets, .. }
                        | AggregateKind::Tuple { field_offsets } => field_offsets.len() == inputs.len(),
                        AggregateKind::Enum { .. } => inputs.len() <= 1,
                    };
                    if !arity_ok || !matches!(output.root, PlaceRoot::Temporary(_))
                        || !output.projections.is_empty()
                        || constructors.insert(output, (kind, inputs)).is_some()
                    {
                        return None;
                    }
                }
                ResourceOp::Read { .. } | ResourceOp::Move { .. } | ResourceOp::EndScope { .. }
                | ResourceOp::Expr {
                    kind: ResourceExprKind::Block | ResourceExprKind::LocalRead
                        | ResourceExprKind::Construct | ResourceExprKind::LiteralI32(_), ..
                } => {}
                _ => return None,
            }
        }
        if !constructors.contains_key(value) {
            return None;
        }
        let mut pending = vec![(value, self.output.clone())];
        let mut fields = Vec::new();
        while let Some((part, target)) = pending.pop() {
            if let Some((kind, fields)) = constructors.remove(part) {
                for (index, field) in fields.iter().enumerate() {
                    pending.push((field, construct_aggregate_field_place(&target, kind, index, field)));
                }
                continue;
            }
            let source = match inputs.operand(part)? {
                Operand::Literal(n) if self.types.resolve_id(target.ty) == self.types.i32() => {
                    Place::i32_constant(n, self.types.i32())
                }
                Operand::Literal(_) => return None,
                Operand::Parameter(index) => {
                    let actual = self.args.get(index)?;
                    if !crate::resource::type_pattern::type_pattern_matches(
                        self.types, part.ty, actual.ty,
                    ) {
                        return None;
                    }
                    self.possible.iter().find(|m| {
                        m.source == *actual && m.target.root == target.root
                            && m.target.projections == target.projections
                    })?;
                    // 列挙型の宣言には型変数が残り得るため、構築式で確定したフィールド型を使う。
                    actual.clone()
                }
            };
            fields.push(ReturnMapping { source, target, conditional: false });
        }
        Some(fields)
    }
}
