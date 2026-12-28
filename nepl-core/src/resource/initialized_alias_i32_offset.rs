extern crate alloc;

use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_i32_condition_context::I32ConditionQueryContext;
use super::model::{Place, PlaceProjection, PlaceRoot, ResourceI32RelationOp};

const I32_OFFSET_RELATION_DERIVATION_DEPTH: usize = 8;
const I32_OFFSET_RELATION_MAX_STATES: usize = 128;

impl RawCellAddressAliases {
    pub(super) fn i32_offset_relation_truth(
        &self,
        left: &Place,
        op: ResourceI32RelationOp,
        right: &Place,
    ) -> Option<bool> {
        self.i32_offset_relation_truth_with_context(
            left,
            op,
            right,
            &mut I32ConditionQueryContext::default(),
        )
    }

    pub(super) fn i32_offset_relation_truth_with_context(
        &self,
        left: &Place,
        op: ResourceI32RelationOp,
        right: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> Option<bool> {
        let left_reachable = self.i32_offset_reachable_from_with_context(left, context);
        let right_reachable = self.i32_offset_reachable_from_with_context(right, context);
        // 同じ値までの二つの差から、right - left の下位 32 ビットを求める。
        let mut delta = None;
        for (left_place, left_offset) in &left_reachable {
            for (right_place, right_offset) in &right_reachable {
                if left_place == right_place {
                    let difference = (*left_offset as i32).wrapping_sub(*right_offset as i32);
                    merge_i32_derived_value(&mut delta, Some(difference))?;
                }
            }
        }
        let residue = i64::from(delta? as u32);
        if residue == 0 || matches!(op, ResourceI32RelationOp::Eq | ResourceI32RelationOp::Ne) {
            return Some(relation_holds_i64(0, op, residue));
        }

        // 符号付きの差は residue と residue - 2^32 の二通りある。
        // 両端の範囲から一方を除外できるときだけ大小関係を確定する。
        let lhs = self.i32_bounds_with_context(left, context);
        let rhs = self.i32_bounds_with_context(right, context);
        let lower = i64::from(rhs.min) - i64::from(lhs.max);
        let upper = i64::from(rhs.max) - i64::from(lhs.min);
        let possible = lower..=upper;
        let negative = residue - (1_i64 << 32);
        match (possible.contains(&residue), possible.contains(&negative)) {
            (true, false) => Some(relation_holds_i64(0, op, residue)),
            (false, true) => Some(relation_holds_i64(0, op, negative)),
            _ => None,
        }
    }

    pub(super) fn i32_offset_reachable_from(&self, start: &Place) -> Vec<(Place, i64)> {
        let mut out = Vec::new();
        let mut queue = Vec::new();
        for alias in self.scalar_aliases_for(start) {
            push_i32_offset_reachable_state(
                &mut out,
                &mut queue,
                self.canonicalize_scalar(&alias),
                0,
                0,
            );
        }
        push_i32_offset_reachable_state(
            &mut out,
            &mut queue,
            self.canonicalize_scalar(start),
            0,
            0,
        );

        let mut index = 0;
        while index < queue.len() {
            let (place, offset, depth) = queue[index].clone();
            index += 1;
            if depth >= I32_OFFSET_RELATION_DERIVATION_DEPTH {
                continue;
            }
            for (target, step) in self.i32_offset_targets(&place) {
                let Some(next_offset) = offset.checked_add(step) else {
                    continue;
                };
                push_i32_offset_reachable_state(
                    &mut out,
                    &mut queue,
                    self.canonicalize_scalar(&target),
                    next_offset,
                    depth + 1,
                );
            }
            for (source, step) in self.i32_offset_sources(&place) {
                let Some(next_offset) = offset.checked_sub(step) else {
                    continue;
                };
                push_i32_offset_reachable_state(
                    &mut out,
                    &mut queue,
                    self.canonicalize_scalar(&source),
                    next_offset,
                    depth + 1,
                );
            }
        }
        out
    }

    pub(super) fn i32_offset_reachable_from_with_context(
        &self,
        start: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> Vec<(Place, i64)> {
        if let Some(reachable) = context.offset_reachable(start) {
            return reachable;
        }
        let mut out = Vec::new();
        let mut queue = Vec::new();
        for alias in self.scalar_aliases_for_value_with_context(start, context) {
            push_i32_offset_reachable_state(
                &mut out,
                &mut queue,
                self.canonicalize_scalar_with_context(&alias, context),
                0,
                0,
            );
        }
        push_i32_offset_reachable_state(
            &mut out,
            &mut queue,
            self.canonicalize_scalar_with_context(start, context),
            0,
            0,
        );

        let mut index = 0;
        while index < queue.len() {
            let (place, offset, depth) = queue[index].clone();
            index += 1;
            if depth >= I32_OFFSET_RELATION_DERIVATION_DEPTH {
                continue;
            }
            for (target, step) in self.i32_offset_targets_with_context(&place, context) {
                let Some(next_offset) = offset.checked_add(step) else {
                    continue;
                };
                push_i32_offset_reachable_state(
                    &mut out,
                    &mut queue,
                    self.canonicalize_scalar_with_context(&target, context),
                    next_offset,
                    depth + 1,
                );
            }
            for (source, step) in self.i32_offset_sources_with_context(&place, context) {
                let Some(next_offset) = offset.checked_sub(step) else {
                    continue;
                };
                push_i32_offset_reachable_state(
                    &mut out,
                    &mut queue,
                    self.canonicalize_scalar_with_context(&source, context),
                    next_offset,
                    depth + 1,
                );
            }
        }
        context.memoize_offset_reachable(start, out.clone());
        out
    }

    pub(super) fn i32_offset_sources_with_context(
        &self,
        target: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> Vec<(Place, i64)> {
        if let Some(sources) = context.offset_sources(target) {
            return sources;
        }
        let sources = context.with_scalar_aliases(self, target, |entry| {
            self.i32_offsets.offset_sources_for_target_aliases(&entry.aliases)
        });
        self.cache_offset_sources(target, sources, context)
    }

    /// 事前に計算済みの target scalar aliases から offset source を引く。
    ///
    /// `aliases` は `target` に対する完全な scalar alias 集合でなければならない。
    /// 結果は `target` 単位で memoize されるため、部分集合を渡すと後続の同じ
    /// target query まで狭まり、offset proof を失う。
    pub(super) fn i32_offset_sources_for_target_aliases_with_context(
        &self,
        target: &Place,
        aliases: &[Place],
        context: &mut I32ConditionQueryContext,
    ) -> Vec<(Place, i64)> {
        if let Some(sources) = context.offset_sources(target) {
            return sources;
        }
        let sources = self.i32_offsets.offset_sources_for_target_aliases(aliases);
        self.cache_offset_sources(target, sources, context)
    }

    fn cache_offset_sources(
        &self,
        target: &Place,
        sources: Vec<(Place, i64)>,
        context: &mut I32ConditionQueryContext,
    ) -> Vec<(Place, i64)> {
        let sources: Vec<_> = sources
            .into_iter()
            .map(|(source, offset)| {
                (
                    self.canonicalize_scalar_with_context(&source, context),
                    offset,
                )
            })
            .collect();
        context.memoize_offset_sources(target, sources.clone());
        sources
    }

    pub(super) fn i32_offset_targets_with_context(
        &self,
        source: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> Vec<(Place, i64)> {
        if let Some(targets) = context.offset_targets(source) {
            return targets;
        }
        let targets = context.with_scalar_aliases(self, source, |entry| {
            self.i32_offsets.offset_targets_for_source_aliases(&entry.aliases)
        });
        let targets: Vec<_> = targets
            .into_iter()
            .map(|(target, offset)| {
                (
                    self.canonicalize_scalar_with_context(&target, context),
                    offset,
                )
            })
            .collect();
        context.memoize_offset_targets(source, targets.clone());
        targets
    }
}

fn push_i32_offset_reachable_state(
    out: &mut Vec<(Place, i64)>,
    queue: &mut Vec<(Place, i64, usize)>,
    place: Place,
    offset: i64,
    depth: usize,
) {
    if out
        .iter()
        .any(|(existing, existing_offset)| existing == &place && *existing_offset == offset)
    {
        return;
    }
    if out.len() >= I32_OFFSET_RELATION_MAX_STATES {
        return;
    }
    out.push((place.clone(), offset));
    queue.push((place, offset, depth));
}


pub(super) fn merge_i32_derived_value(
    value: &mut Option<i32>,
    candidate: Option<i32>,
) -> Option<()> {
    let Some(candidate) = candidate else {
        return Some(());
    };
    match value {
        Some(existing) if *existing != candidate => None,
        Some(_) => Some(()),
        None => {
            *value = Some(candidate);
            Some(())
        }
    }
}

fn relation_holds_i64(left: i64, op: ResourceI32RelationOp, right: i64) -> bool {
    match op {
        ResourceI32RelationOp::Eq => left == right,
        ResourceI32RelationOp::Ne => left != right,
        ResourceI32RelationOp::Lt => left < right,
        ResourceI32RelationOp::Le => left <= right,
        ResourceI32RelationOp::Gt => left > right,
        ResourceI32RelationOp::Ge => left >= right,
    }
}

pub(super) fn place_has_raw_address_projection(place: &Place) -> bool {
    place.projections.iter().any(|projection| {
        matches!(
            projection,
            PlaceProjection::Deref | PlaceProjection::StorageOffset(_)
        )
    })
}

pub(super) fn scalar_alias_rank(place: &Place) -> (u8, u8, usize) {
    (
        if place_has_raw_address_projection(place) {
            1
        } else {
            0
        },
        scalar_place_rank(place),
        place.projections.len(),
    )
}

fn scalar_place_rank(place: &Place) -> u8 {
    match &place.root {
        PlaceRoot::Local(_) => 0,
        PlaceRoot::I32Constant(_) => 0,
        PlaceRoot::Return => 1,
        PlaceRoot::Storage(_) => 2,
        PlaceRoot::Temporary(_) => 3,
        PlaceRoot::Unknown => 4,
    }
}
