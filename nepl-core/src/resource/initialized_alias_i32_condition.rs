use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_i32::condition_implication;
use super::initialized_alias_i32_condition_context::{
    condition_index, i32_condition_contradictors, I32ConditionQueryContext,
};
use super::model::{I32ValueCondition, Place};

const I32_CONDITION_DERIVATION_DEPTH: usize = 8;

impl RawCellAddressAliases {
    pub(super) fn i32_condition_truth(
        &self,
        place: &Place,
        condition: I32ValueCondition,
    ) -> Option<bool> {
        self.i32_condition_truth_inner(
            place,
            condition,
            0,
            true,
            &mut I32ConditionQueryContext::default(),
        )
    }

    pub(super) fn i32_condition_is_known_true(
        &self,
        place: &Place,
        condition: I32ValueCondition,
    ) -> bool {
        self.i32_condition_is_known_true_with_context(
            place,
            condition,
            &mut I32ConditionQueryContext::default(),
        )
    }

    pub(super) fn i32_condition_is_known_true_with_context(
        &self,
        place: &Place,
        condition: I32ValueCondition,
        context: &mut I32ConditionQueryContext,
    ) -> bool {
        self.i32_condition_truth_inner(place, condition, 0, false, context) == Some(true)
    }

    pub(super) fn i32_value_with_context(
        &self,
        place: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> Option<i32> {
        if let Some(result) = context.value_result(place) {
            return result;
        }
        let result = self
            .direct_i32_value_with_context(place, context)
            .or_else(|| self.i32_value_from_bounded_offsets_with_context(place, context));
        context.memoize_value(place, result);
        result
    }

    pub(super) fn i32_condition_truth_inner(
        &self,
        place: &Place,
        condition: I32ValueCondition,
        depth: usize,
        derive_false: bool,
        context: &mut I32ConditionQueryContext,
    ) -> Option<bool> {
        context.resolve_condition(
            place,
            condition,
            depth,
            derive_false,
            |context| self.direct_i32_condition_truth(place, condition, context),
            |context| self.derive_i32_condition_truth(place, condition, depth, derive_false, context),
        )
    }

    fn direct_i32_condition_truth(
        &self,
        place: &Place,
        condition: I32ValueCondition,
        context: &mut I32ConditionQueryContext,
    ) -> Option<bool> {
        if let Some(value) = self.direct_i32_value_with_context(place, context) {
            return Some(condition.holds(value));
        }
        if let Some(truth) = self
            .known_i32_conditions_with_context(place, context)
            .truth(condition)
        {
            return Some(truth);
        }
        self.i32_value_with_context(place, context).map(|value| condition.holds(value))
    }

    fn derive_i32_condition_truth(
        &self,
        place: &Place,
        condition: I32ValueCondition,
        depth: usize,
        derive_false: bool,
        context: &mut I32ConditionQueryContext,
    ) -> Option<bool> {
        if depth >= I32_CONDITION_DERIVATION_DEPTH {
            return None;
        }
        if let Some(truth) =
            self.i32_scaled_condition_truth(place, condition, depth + 1, derive_false, context)
        {
            return Some(truth);
        }
        if let Some(truth) =
            self.i32_offset_condition_truth(place, condition, depth + 1, derive_false, context)
        {
            return Some(truth);
        }
        if !derive_false {
            // 再帰が発生したときに限り、同じ比較表に対する照会で判定を共有する。
            if depth > 0
                && context.equality_sources.is_none()
                && self.i32_relations.relations.len() > 1
            {
                context.equality_sources = Some(self.equality_condition_sources(context));
            }
            if context
                .equality_sources
                .is_some_and(|sources| !sources[condition_index(condition)])
            {
                return None;
            }
        }
        if let Some(truth) =
            self.i32_relation_condition_truth(place, condition, depth + 1, derive_false, context)
        {
            return Some(truth);
        }
        if !derive_false {
            return None;
        }
        self.i32_implied_condition_truth(place, condition, depth + 1, context)
    }

    /// 等号が条件を伝えるには、比較表のいずれかの端点でその条件が成立する必要がある。
    /// 直接判定以外に倍率・変位・大小比較からの導出があり得るときは通常の探索を使う。
    /// 残る再帰は同じ条件の等号の照会だけである。深さ上限では直接判定しか使えず、
    /// どの端点でも真を導けない条件は、一段浅い照会でも真にならない。
    fn equality_condition_sources(
        &self,
        context: &mut I32ConditionQueryContext,
    ) -> [bool; I32_CONDITIONS.len()] {
        use alloc::collections::BTreeSet;
        use super::model::ResourceI32RelationOp::{Eq, Ne};

        let relations = &self.i32_relations.relations;
        let fallback = [true; I32_CONDITIONS.len()];
        if relations.iter().any(|fact| !matches!(fact.op, Eq | Ne)) {
            return fallback;
        }
        let mut seen = BTreeSet::new();
        let mut sources = [false; I32_CONDITIONS.len()];
        for fact in relations.iter().filter(|fact| fact.op == Eq) {
            for place in fact.operands.iter().flatten() {
                if !seen.insert(place) {
                    continue;
                }
                if self.i32_scaled_source_with_context(place, context).is_some()
                    || !self.i32_offset_sources_with_context(place, context).is_empty()
                {
                    return fallback;
                }
                for condition in I32_CONDITIONS {
                    let source = &mut sources[condition_index(condition)];
                    if !*source {
                        *source = self.direct_i32_condition_truth(place, condition, context) == Some(true);
                    }
                }
                if sources == fallback {
                    return fallback;
                }
            }
        }
        sources
    }

    fn i32_scaled_condition_truth(
        &self,
        place: &Place,
        condition: I32ValueCondition,
        depth: usize,
        derive_false: bool,
        context: &mut I32ConditionQueryContext,
    ) -> Option<bool> {
        let (source, scale) = self.i32_scaled_source_with_context(place, context)?;
        if scale == 0 {
            return Some(condition.holds(0));
        }
        // 奇数倍では下位 32 ビットが 0 になるのは元の値が 0 のときに限る。
        let zero_test = matches!(
            condition,
            I32ValueCondition::EqZero | I32ValueCondition::NeZero
        );
        if scale == 1 || (zero_test && scale % 2 == 1) {
            return self.i32_condition_truth_inner(
                &source,
                condition,
                depth,
                derive_false,
                context,
            );
        }
        let bounds = self.i32_bounds_with_context(&source, context);
        if bounds.min == bounds.max {
            return Some(condition.holds(bounds.min.wrapping_mul(scale as i32)));
        }
        // 積が表現範囲を超えると、正の定数を掛けても符号が反転したり 0 になったりする。
        if !bounds.scaled_fits(scale) {
            return None;
        }
        if bounds.min >= 0 || bounds.max <= 0 || !zero_test {
            let min = condition.holds(bounds.min);
            if min == condition.holds(bounds.max) {
                return Some(min);
            }
        }
        self.i32_condition_truth_inner(&source, condition, depth, derive_false, context)
    }

    fn i32_offset_condition_truth(
        &self,
        place: &Place,
        condition: I32ValueCondition,
        depth: usize,
        derive_false: bool,
        context: &mut I32ConditionQueryContext,
    ) -> Option<bool> {
        for (source, offset) in self.i32_offset_sources_with_context(place, context) {
            for source_condition in I32_CONDITIONS {
                if !offset_condition_implication(source_condition, offset, condition) {
                    continue;
                }
                if self.i32_condition_truth_inner(
                    &source,
                    source_condition,
                    depth,
                    derive_false,
                    context,
                ) == Some(true)
                {
                    return Some(true);
                }
            }
        }
        None
    }

    fn i32_implied_condition_truth(
        &self,
        place: &Place,
        condition: I32ValueCondition,
        depth: usize,
        context: &mut I32ConditionQueryContext,
    ) -> Option<bool> {
        for &known in i32_condition_contradictors(condition) {
            if self.i32_condition_truth_inner(place, known, depth, false, context) == Some(true) {
                return Some(false);
            }
        }
        None
    }
}

const I32_CONDITIONS: [I32ValueCondition; 6] = [
    I32ValueCondition::EqZero,
    I32ValueCondition::NeZero,
    I32ValueCondition::Positive,
    I32ValueCondition::NonPositive,
    I32ValueCondition::Negative,
    I32ValueCondition::NonNegative,
];

fn offset_condition_implication(
    source_condition: I32ValueCondition,
    offset: i64,
    target_condition: I32ValueCondition,
) -> bool {
    if offset == 0 {
        return condition_implication(source_condition, target_condition) == Some(true);
    }
    if let I32ValueCondition::EqZero = source_condition {
        if let Ok(value) = i32::try_from(offset) {
            return target_condition.holds(value);
        }
    }
    match (source_condition, offset) {
        (I32ValueCondition::Positive, -1) => {
            condition_implication(I32ValueCondition::NonNegative, target_condition) == Some(true)
        }
        (I32ValueCondition::Negative, 1) => {
            condition_implication(I32ValueCondition::NonPositive, target_condition) == Some(true)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use super::super::initialized_alias::RawCellAddressAliases;
    use super::super::model::ResourceI32RelationOp;
    use super::*;
    use crate::types::TypeCtx;
    use I32ValueCondition::{Negative, Positive};

    fn unexpected(_: &mut I32ConditionQueryContext) -> Option<bool> {
        panic!("既知の判定を再実行した")
    }

    #[test]
    fn condition_cache_distinguishes_depth_from_an_active_cycle() {
        let ty = TypeCtx::new().i32();
        let input = Place::local(String::from("input"), ty);
        let mut context = I32ConditionQueryContext::default();
        let first = context.resolve_condition(&input, Positive, 0, false, |_| None, |_| Some(true));
        assert_eq!(first, Some(true));
        let nested = context.resolve_condition(&input, Positive, 1, false, unexpected, |context| {
            // 計算済みの深さでは循環検出より結果を優先する。
            assert_eq!(
                context.resolve_condition(&input, Positive, 0, false, unexpected, unexpected),
                Some(true)
            );
            // 再入を打ち切った時点では深さ 2 の結果は未確定である。
            assert_eq!(
                context.resolve_condition(&input, Positive, 2, false, unexpected, unexpected),
                None
            );
            assert_eq!(
                context.resolve_condition(&input, Positive, 1, true, unexpected, |_| Some(false)),
                Some(false)
            );
            for index in 0..32 {
                let other = Place::i32_constant(index, ty);
                assert_eq!(
                    context.resolve_condition(&other, Positive, 0, false, |_| Some(index > 0), unexpected),
                    Some(index > 0)
                );
            }
            None
        });
        assert_eq!(nested, None);
        assert_eq!(
            context.resolve_condition(&input, Positive, 1, false, unexpected, unexpected),
            None
        );
        assert_eq!(
            context.resolve_condition(&input, Positive, 2, false, unexpected, |_| Some(true)),
            Some(true)
        );
        assert_eq!(
            context.resolve_condition(&input, Negative, 1, false, |_| Some(false), unexpected),
            Some(false)
        );
    }

    #[test]
    fn equality_needs_a_source_and_preserves_the_derivation_limit() {
        let ty = TypeCtx::new().i32();
        let length = Place::local(String::from("len"), ty);
        let capacity = Place::local(String::from("cap"), ty);
        let next = Place::local(String::from("next"), ty);
        let mut aliases = RawCellAddressAliases::default();
        aliases.add_i32_offset(&length, &next, 1);
        aliases.add_i32_condition(&next, Positive);
        aliases.add_i32_relation(&length, ResourceI32RelationOp::Eq, &capacity);

        // 長さに 1 を加えた値が正でも、元の長さは 0 であり得る。
        let mut context = I32ConditionQueryContext::default();
        for place in [&length, &capacity] {
            assert_eq!(aliases.i32_condition_truth_inner(place, Positive, 0, false, &mut context), None);
        }

        aliases.add_i32_condition(&capacity, Positive);
        let mut context = I32ConditionQueryContext::default();
        let limit = I32_CONDITION_DERIVATION_DEPTH;
        assert_eq!(aliases.i32_condition_truth_inner(&length, Positive, limit, false, &mut context), None);
        assert_eq!(aliases.i32_condition_truth_inner(&length, Positive, limit - 1, false, &mut context), Some(true));
        assert_eq!(aliases.i32_condition_truth_inner(&length, Positive, limit, false, &mut context), None);
        assert_eq!(aliases.i32_condition_truth_inner(&length, Negative, 0, false, &mut context), None);
        assert_eq!(aliases.i32_condition_truth_inner(&length, Negative, 0, true, &mut context), Some(false));
    }

    #[test]
    fn equality_shortcut_preserves_each_source_of_evidence() {
        let ty = TypeCtx::new().i32();
        let left = Place::local(String::from("left"), ty);
        let middle = Place::local(String::from("middle"), ty);
        let right = Place::local(String::from("right"), ty);
        let extra = Place::local(String::from("extra"), ty);
        let mut base = RawCellAddressAliases::default();
        base.add_i32_relation(&left, ResourceI32RelationOp::Eq, &middle);
        base.add_i32_relation(&middle, ResourceI32RelationOp::Eq, &right);
        let mut context = I32ConditionQueryContext::default();
        assert_eq!(base.i32_condition_truth_inner(&left, Positive, 0, false, &mut context), None);
        assert_eq!(context.equality_sources, Some([false; I32_CONDITIONS.len()]));

        let mut alias = base.clone();
        alias.copy_explicit_raw_address_alias(&right, &extra);
        alias.i32_facts.add_condition(&extra, Positive);
        let mut offset = RawCellAddressAliases::default();
        offset.add_i32_offset(&extra, &right, 1);
        offset.add_i32_condition(&extra, I32ValueCondition::EqZero);
        offset.add_i32_relation(&left, ResourceI32RelationOp::Eq, &middle);
        offset.add_i32_relation(&middle, ResourceI32RelationOp::Eq, &right);
        let mut scale = RawCellAddressAliases::default();
        scale.add_i32_scale(&extra, &right, 1);
        scale.add_i32_condition(&extra, Positive);
        scale.add_i32_relation(&left, ResourceI32RelationOp::Eq, &middle);
        scale.add_i32_relation(&middle, ResourceI32RelationOp::Eq, &right);
        let mut greater = base.clone();
        greater.add_i32_relation(&right, ResourceI32RelationOp::Gt, &extra);
        greater.add_i32_condition(&extra, I32ValueCondition::NonNegative);
        for (aliases, expected) in [
            (&base, None),
            (&alias, Some(true)),
            (&offset, Some(true)),
            (&scale, Some(true)),
            (&greater, Some(true)),
        ] {
            let mut optimized = I32ConditionQueryContext::default();
            let mut full = I32ConditionQueryContext::default();
            full.equality_sources = Some([true; I32_CONDITIONS.len()]);
            for candidate in [&mut optimized, &mut full] {
                assert_eq!(aliases.i32_condition_truth_inner(&left, Positive, 0, false, candidate), expected);
            }
            for place in [&left, &middle, &right] {
                for condition in I32_CONDITIONS {
                    for derive_false in [false, true] {
                        let query = |context: &mut I32ConditionQueryContext| {
                            aliases.i32_condition_truth_inner(place, condition, 0, derive_false, context)
                        };
                        assert_eq!(query(&mut optimized), query(&mut full));
                    }
                }
            }
        }
    }
}
