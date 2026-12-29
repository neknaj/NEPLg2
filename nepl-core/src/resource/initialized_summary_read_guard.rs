//! 読み出しの必要条件を不変の整数引数とリテラルで表す。
//! 呼び出しのたびに変化する位置や算術式は条件から除き、読み出し自体を残す。
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::cell::OnceCell;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_relation_op::relation_holds;
use super::model::{
    I32ValueCondition, Place, PlaceProjection, PlaceRoot, ResourceExprKind, ResourceFunction,
    ResourceI32RelationOp, ResourceId, ResourceLocal, ResourceOp, ResourceScalar,
};
use crate::types::TypeCtx;

mod loop_interval;
mod loop_offset;
mod loop_window;
pub(super) use loop_offset::LoopOffset;

pub(super) struct ReadInputs<'a> {
    function: &'a ResourceFunction,
    operands: OnceCell<OperandIndex>,
    nullable: OnceCell<Option<Vec<PlaceProjection>>>,
    loop_offsets: OnceCell<loop_offset::LoopReads>,
    loop_intervals: OnceCell<loop_interval::Intervals>,
}

impl<'a> ReadInputs<'a> {
    pub(super) fn new(function: &'a ResourceFunction) -> Self {
        Self {
            function,
            operands: OnceCell::new(),
            nullable: OnceCell::new(),
            loop_offsets: OnceCell::new(),
            loop_intervals: OnceCell::new(),
        }
    }

    pub(super) fn function(&self) -> &'a ResourceFunction {
        self.function
    }

    fn operands(&self) -> &OperandIndex {
        self.operands.get_or_init(|| {
            let mut index = OperandIndex::default();
            for block in &self.function.blocks {
                index.collect(&block.ops, &self.function.params, false);
            }
            index
        })
    }

    pub(super) fn loop_offset(&self, place: &Place) -> Option<LoopOffset> {
        self.loop_read(place).map(|(offset, _)| offset)
    }

    /// 同じ反復で添字以外の数値や基底が書き換わる場合、初回の基底へ範囲を適用しない。
    pub(super) fn literal_index_limit(&self, place: &Place) -> Option<i32> {
        match self.loop_read(place)? {
            (LoopOffset::Below(Operand::Literal(limit)), Some(_)) if limit > 0 => Some(limit),
            _ => None,
        }
    }

    fn loop_read(&self, place: &Place) -> Option<(LoopOffset, Option<&loop_window::LoopWindow>)> {
        let PlaceRoot::Temporary(id) = place.root else { return None };
        if !place.projections.is_empty() || !self.repeated(place) {
            return None;
        }
        self.loop_offsets.get_or_init(|| loop_offset::collect(self)).get(&id)
    }

    pub(super) fn repeated(&self, place: &Place) -> bool {
        matches!(place.root, PlaceRoot::Temporary(id) if self.operands().repeated.contains(&id))
    }

    /// ループの初回だけ成立する別名や整数値を全反復に適用しない。
    /// 定義がリテラルまたは不変の仮引数の読み出しである値だけを転送する。
    pub(super) fn operand(&self, place: &Place) -> Option<Operand> {
        if !place.projections.is_empty() {
            return None;
        }
        match place.root {
            PlaceRoot::I32Constant(value) => Some(Operand::Literal(value)),
            PlaceRoot::Temporary(id) => self.operands().values.get(&id).copied(),
            PlaceRoot::Local(_) => self.function.params.iter()
                .position(|p| !p.mutable && p.place == *place)
                .map(Operand::Parameter),
            _ => None,
        }
    }

    fn literal(&self, place: &Place) -> Option<i32> {
        match self.operand(place)? {
            Operand::Literal(value) => Some(value),
            Operand::Parameter(_) => None,
        }
    }

    pub(super) fn nullable_projection(&self, types: &TypeCtx) -> Option<&[PlaceProjection]> {
        self.nullable
            .get_or_init(|| {
                super::initialized_nullable_read::nullable_projection(types, self.function)
            })
            .as_deref()
    }
}

#[derive(Default)]
struct OperandIndex {
    values: BTreeMap<ResourceId, Operand>,
    repeated: BTreeSet<ResourceId>,
    literal_comparisons: BTreeMap<ResourceId, (ResourceId, Operand, Operand)>,
}

impl OperandIndex {
    fn collect(&mut self, ops: &[ResourceOp], params: &[ResourceLocal], repeated: bool) {
        for op in ops {
            match op {
                ResourceOp::Expr { kind: ResourceExprKind::LiteralI32(value), output, .. } => {
                    if let PlaceRoot::Temporary(id) = output.root {
                        if output.projections.is_empty() {
                            self.values.insert(id, Operand::Literal(*value));
                        }
                    }
                }
                ResourceOp::Read { source, output, .. } => {
                    if let PlaceRoot::Temporary(id) = output.root {
                        if let Some(position) = params.iter().position(|p| !p.mutable && p.place == *source) {
                            self.values.insert(id, Operand::Parameter(position));
                        }
                    }
                }
                ResourceOp::Expr { output, .. } if repeated => {
                    if let PlaceRoot::Temporary(id) = output.root {
                        self.repeated.insert(id);
                    }
                }
                ResourceOp::Call { target, args, .. }
                    if matches!(target.scalar(), Some(ResourceScalar::Comparison(_))) =>
                {
                    let [left, right] = args.as_slice() else { continue };
                    let (PlaceRoot::Temporary(a), PlaceRoot::Temporary(b)) =
                        (&left.root, &right.root) else { continue };
                    if !left.projections.is_empty() || !right.projections.is_empty() {
                        continue;
                    }
                    let (Some(&x), Some(&y)) = (self.values.get(a), self.values.get(b))
                        else { continue };
                    if matches!((x, y),
                        (Operand::Literal(_), Operand::Parameter(_))
                        | (Operand::Parameter(_), Operand::Literal(_))
                    ) {
                        self.literal_comparisons.insert(*a, (*b, x, y));
                    }
                }
                ResourceOp::Branch { then_ops, else_ops, .. } => {
                    self.collect(then_ops, params, repeated);
                    self.collect(else_ops, params, repeated);
                }
                ResourceOp::Match { arms, .. } => {
                    for arm in arms {
                        self.collect(&arm.ops, params, repeated);
                    }
                }
                ResourceOp::Loop { condition_ops, body_ops, .. } => {
                    self.collect(condition_ops, params, true);
                    self.collect(body_ops, params, true);
                }
                _ => {}
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(super) enum Operand {
    Parameter(usize),
    Literal(i32),
}

impl Operand {
    pub(super) fn valid(self, types: &TypeCtx, params: &[ResourceLocal]) -> bool {
        match self {
            Self::Literal(_) => true,
            Self::Parameter(i) => params.get(i).is_some_and(|p| {
                !p.mutable && types.resolve_id(p.ty) == types.i32()
            }),
        }
    }

    fn direct(types: &TypeCtx, params: &[ResourceLocal], place: &Place) -> Option<Self> {
        params.iter().position(|p| {
            !p.mutable && types.resolve_id(p.ty) == types.i32() && p.place == *place
        }).map(Self::Parameter)
    }

    pub(super) fn literal(self, inputs: Option<&ReadInputs<'_>>, args: &[Place]) -> Option<i32> {
        match self {
            Self::Literal(value) => Some(value),
            Self::Parameter(index) => inputs?.literal(args.get(index)?),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(super) enum ReadGuard {
    Value(Operand, I32ValueCondition),
    Relation(Operand, ResourceI32RelationOp, Operand),
}

impl ReadGuard {
    pub(super) fn valid(self, types: &TypeCtx, params: &[ResourceLocal]) -> bool {
        match self {
            Self::Value(v, _) => v.valid(types, params),
            Self::Relation(left, _, right) => left.valid(types, params) && right.valid(types, params),
        }
    }

    pub(super) fn excludes(self, inputs: Option<&ReadInputs<'_>>, args: &[Place]) -> bool {
        match self {
            Self::Value(v, condition) => {
                v.literal(inputs, args).is_some_and(|value| !condition.holds(value))
            }
            Self::Relation(left, op, right) => left.literal(inputs, args)
                .zip(right.literal(inputs, args))
                .is_some_and(|(a, b)| !relation_holds(a, op, b)),
        }
    }

    /// 同じ値を受け取る引数の番号を呼び出し元の番号に置き換える。
    /// 出自を確定できない値については、その条件による除外を行わない。
    pub(super) fn substitute(
        inputs: Option<&ReadInputs<'_>>,
        args: &[Place],
        guards: &[Self],
    ) -> Vec<Self> {
        let map = |operand: Operand| {
            let Operand::Parameter(index) = operand else { return Some(operand) };
            inputs?.operand(args.get(index)?)
        };
        guards.iter().filter_map(|guard| match *guard {
            Self::Value(v, condition) => Some(Self::Value(map(v)?, condition)),
            Self::Relation(a, op, b) => Some(Self::Relation(map(a)?, op, map(b)?)),
        }).collect()
    }

    pub(super) fn capture(
        types: &TypeCtx,
        params: &[ResourceLocal],
        aliases: &RawCellAddressAliases,
        inputs: Option<&ReadInputs<'_>>,
        inherited: &[Self],
    ) -> Vec<Self> {
        use I32ValueCondition::*;
        let mut result = inherited.to_vec();
        for (i, p) in params.iter().enumerate() {
            let operand = Operand::Parameter(i);
            if !operand.valid(types, params) {
                continue;
            }
            let known = aliases.i32_facts.known_conditions(core::slice::from_ref(&p.place));
            for condition in [EqZero, NeZero, Positive, NonPositive, Negative, NonNegative] {
                if known.truth(condition) == Some(true) {
                    result.push(Self::Value(operand, condition));
                }
            }
        }
        for relation in &aliases.i32_relations.relations {
            let [left, right] = &relation.operands;
            // ループ初回の別名には、更新される変数の初期値も含まれる。
            // 不変引数とリテラルを直接比較した組に限り、定数項を保存する。
            if let Some(inputs) = inputs {
                let comparisons = &inputs.operands().literal_comparisons;
                for p in left {
                    let PlaceRoot::Temporary(id) = p.root else { continue };
                    let Some(&(other, x, y)) = comparisons.get(&id) else { continue };
                    if p.projections.is_empty()
                        && x.valid(types, params) && y.valid(types, params)
                        && right.iter().any(|q| {
                            q.root == PlaceRoot::Temporary(other) && q.projections.is_empty()
                        })
                    {
                        result.push(Self::Relation(x, relation.op, y));
                    }
                }
            }
            let direct = |p: &Place| Operand::direct(types, params, p);
            let right = right.iter().filter_map(direct).collect::<Vec<_>>();
            for a in left.iter().filter_map(direct) {
                for &b in &right {
                    result.push(Self::Relation(a, relation.op, b));
                }
            }
        }
        result.sort_unstable();
        result.dedup();
        result
    }
}
