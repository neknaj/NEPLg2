use alloc::boxed::Box;
use alloc::vec::Vec;

use super::model::{
    BorrowKind, BorrowState, BorrowStateEntry, Place, PlaceProjection, ResourceFunction,
};
use super::place_utils::{
    place_suffix_after_prefix, place_with_suffix, places_overlap, push_unique_place, should_track,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BorrowBinding {
    pub(super) token: Place,
    pub(super) source: Place,
    pub(super) kind: BorrowKind,
    /// 呼び出し元から渡された参照の起点を示す。関数内で発生した借用と区別する。
    pub(super) parameter: Option<usize>,
    /// 再借用を経由した参照先。借用元の所有者に加えて親の参照からの操作も制限する。
    parents: Vec<Place>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct BorrowTable {
    sources: Vec<BorrowStateEntry>,
    bindings: Vec<BorrowBinding>,
}

impl BorrowTable {
    pub(super) fn for_parameters(function: &ResourceFunction) -> Self {
        let mut table = Self::default();
        for (index, param) in function.params.iter().enumerate() {
            table.add_parameter(index, &param.place);
        }
        table
    }

    pub(super) fn has_new_bindings(&self, previous: &Self) -> bool {
        self.bindings.iter().any(|binding| {
            (binding.parameter.is_some() || should_track(&binding.source))
                && !previous.bindings.contains(binding)
        })
    }

    pub(super) fn into_entries(self) -> Vec<BorrowStateEntry> {
        self.sources
    }

    pub(super) fn state(&self, place: &Place) -> BorrowState {
        self.sources
            .iter()
            .find(|entry| entry.place == *place)
            .map(|entry| entry.state.clone())
            .unwrap_or(BorrowState::Unborrowed)
    }

    pub(super) fn active_state_overlapping(&self, place: &Place) -> Option<BorrowState> {
        self.sources
            .iter()
            .filter(|entry| places_overlap(&entry.place, place))
            .map(|entry| entry.state.clone())
            .find(|state| {
                matches!(
                    state,
                    BorrowState::Shared { .. } | BorrowState::Unique { .. }
                )
            })
    }

    pub(super) fn unique_state_overlapping(&self, place: &Place) -> Option<BorrowState> {
        self.sources
            .iter()
            .filter(|entry| places_overlap(&entry.place, place))
            .map(|entry| entry.state.clone())
            .find(|state| matches!(state, BorrowState::Unique { .. }))
    }

    pub(super) fn borrow(&mut self, source: &Place, token: &Place, kind: BorrowKind) {
        self.insert_binding(BorrowBinding {
            token: token.clone(),
            source: source.clone(),
            kind,
            parameter: None,
            parents: Vec::new(),
        });
    }

    pub(super) fn active_reborrow(&self, place: &Place) -> Option<BorrowState> {
        let mut count = 0;
        for binding in &self.bindings {
            if !binding
                .parents
                .iter()
                .any(|parent| places_overlap(parent, place))
            {
                continue;
            }
            match binding.kind {
                BorrowKind::Shared => count += 1,
                BorrowKind::Unique => {
                    return Some(BorrowState::Unique {
                        source: Box::new(binding.source.clone()),
                    })
                }
            }
        }
        (count > 0).then_some(BorrowState::Shared { count })
    }

    fn add_parameter(&mut self, index: usize, place: &Place) {
        self.bindings.push(BorrowBinding {
            token: place.clone(),
            source: place.clone(),
            kind: BorrowKind::Shared,
            parameter: Some(index),
            parents: Vec::new(),
        });
    }

    /// 参照を介してフィールドを借用すると、その参照の借用元に
    /// フィールドの経路を連結する。参照変数の寿命と借用元の寿命を区別する。
    pub(super) fn reborrow(&mut self, source: &Place, output: &Place, kind: BorrowKind) -> bool {
        let Some(index) = source
            .projections
            .iter()
            .position(|p| matches!(p, PlaceProjection::Deref))
        else {
            return false;
        };
        let fields = &source.projections[index + 1..];
        if source
            .projections
            .iter()
            .any(|p| matches!(p, PlaceProjection::StorageOffset(_)))
        {
            return false;
        }
        let mut propagated = false;
        for pos in 0..self.bindings.len() {
            let binding = &self.bindings[pos];
            let token = &binding.token;
            if token.root != source.root
                || !source.projections[..index].starts_with(&token.projections)
            {
                continue;
            }
            let mut next = binding.clone();
            if binding.parameter.is_some() {
                next.source
                    .projections
                    .extend_from_slice(&source.projections[token.projections.len()..index]);
                if !next.source.projections.contains(&PlaceProjection::Deref) {
                    next.source.projections.push(PlaceProjection::Deref);
                }
            } else if token.projections.len() != index {
                continue;
            }
            next.source.projections.extend_from_slice(fields);
            next.source.ty = source.ty;
            next.kind = kind;
            push_unique_place(&mut next.parents, source);
            next.token = output.clone();
            self.insert_binding(next);
            propagated = true;
        }
        propagated
    }

    pub(super) fn copy_or_move_token_tree(
        &mut self,
        source: &Place,
        output: &Place,
        copy_shared: bool,
    ) {
        for index in 0..self.bindings.len() {
            let binding = &self.bindings[index];
            if let Some(suffix) = place_suffix_after_prefix(&binding.token, source) {
                let token = place_with_suffix(output, &suffix, binding.token.ty);
                if copy_shared && binding.kind == BorrowKind::Shared {
                    let mut next = binding.clone();
                    next.token = token;
                    self.insert_binding(next);
                } else {
                    self.bindings[index].token = token;
                }
            } else if binding.parameter.is_some() {
                // 入力の一部を取り出した場合、その経路を仮引数側に記録する。
                // 参照先の値や生のメモリは仮引数そのものの構成要素に含めない。
                let Some(path) = place_suffix_after_prefix(source, &binding.token) else {
                    continue;
                };
                if path.iter().any(|p| {
                    matches!(
                        p,
                        PlaceProjection::Deref | PlaceProjection::StorageOffset(_)
                    )
                }) {
                    continue;
                }
                let mut next = binding.clone();
                next.source = place_with_suffix(&binding.source, &path, source.ty);
                next.token = output.clone();
                self.insert_binding(next);
            }
        }
    }

    fn insert_binding(&mut self, binding: BorrowBinding) {
        if self.bindings.contains(&binding) {
            return;
        }
        if binding.parameter.is_none() {
            let source = &binding.source;
            let state = match (binding.kind, self.state(source)) {
                (BorrowKind::Unique, _) => BorrowState::Unique {
                    source: Box::new(source.clone()),
                },
                (_, active @ BorrowState::Unique { .. }) => active,
                (_, BorrowState::Shared { count }) => BorrowState::Shared { count: count + 1 },
                _ => BorrowState::Shared { count: 1 },
            };
            self.set_source(source, state);
        }
        self.bindings.push(binding);
    }

    pub(super) fn release_token_tree(&mut self, token: &Place) {
        let mut index = 0;
        while index < self.bindings.len() {
            if place_suffix_after_prefix(&self.bindings[index].token, token).is_none() {
                self.bindings[index]
                    .parents
                    .retain(|parent| place_suffix_after_prefix(parent, token).is_none());
                index += 1;
                continue;
            }
            let binding = self.bindings.remove(index);
            if binding.parameter.is_none() {
                self.release_source(&binding.source);
            }
        }
    }

    pub(super) fn release_tokens_not_used_by<F>(&mut self, mut is_used: F)
    where
        F: FnMut(&BorrowBinding) -> bool,
    {
        let mut index = 0;
        while index < self.bindings.len() {
            if is_used(&self.bindings[index]) {
                index += 1;
                continue;
            }
            let binding = self.bindings.remove(index);
            if binding.parameter.is_none() {
                self.release_source(&binding.source);
            }
        }
    }

    pub(super) fn active_state_for_deref_access(&self, place: &Place) -> Option<BorrowState> {
        let deref_index = place
            .projections
            .iter()
            .position(|projection| matches!(projection, super::model::PlaceProjection::Deref))?;
        let mut token = place.clone();
        token.projections.truncate(deref_index);
        self.bindings
            .iter()
            .filter(|binding| {
                binding.parameter.is_none()
                    && binding.token.root == token.root
                    && binding.token.projections == token.projections
            })
            .map(|binding| self.state(&binding.source))
            .find(|state| {
                matches!(
                    state,
                    BorrowState::Shared { .. } | BorrowState::Unique { .. }
                )
            })
    }

    pub(super) fn bindings_overlapping_token(&self, place: &Place) -> Vec<BorrowBinding> {
        self.bindings
            .iter()
            .filter(|binding| places_overlap(&binding.token, place))
            .cloned()
            .collect()
    }

    pub(super) fn bindings_with_source_overlapping(&self, place: &Place) -> Vec<BorrowBinding> {
        self.bindings
            .iter()
            .filter(|binding| places_overlap(&binding.source, place))
            .cloned()
            .collect()
    }

    pub(super) fn merge_paths(paths: &[BorrowTable]) -> Self {
        let mut out = BorrowTable::default();
        let mut places = Vec::new();
        for path in paths {
            for entry in &path.sources {
                push_unique_place(&mut places, &entry.place);
            }
        }
        for place in places {
            let mut merged = BorrowState::Unborrowed;
            for path in paths {
                merged = merge_borrow_states(merged, path.state(&place));
            }
            out.set_source(&place, merged);
        }
        for path in paths {
            for binding in &path.bindings {
                if !out.bindings.contains(binding) {
                    out.bindings.push(binding.clone());
                }
            }
        }
        let sources = out.sources.clone();
        out.bindings.retain(|binding| {
            if binding.parameter.is_some() {
                return true;
            }
            let state = sources
                .iter()
                .find(|entry| entry.place == binding.source)
                .map(|entry| entry.state.clone())
                .unwrap_or(BorrowState::Unborrowed);
            matches!(
                state,
                BorrowState::Shared { .. } | BorrowState::Unique { .. }
            )
        });
        // 同じ参照を異なる位置に返す経路があると、合流後に追跡する位置の
        // 総数は各経路の最大値を上回る。最後の位置まで借用を保持する。
        for entry in &mut out.sources {
            if let BorrowState::Shared { count } = &mut entry.state {
                *count = out
                    .bindings
                    .iter()
                    .filter(|binding| {
                        binding.parameter.is_none()
                            && binding.source == entry.place
                            && binding.kind == BorrowKind::Shared
                    })
                    .count();
            }
        }
        out
    }

    fn release_source(&mut self, source: &Place) {
        // 可変参照から共有参照を得た場合、元の参照を解放しても再借用は存続する。
        let mut count = 0;
        for binding in &self.bindings {
            if binding.parameter.is_some() || binding.source != *source {
                continue;
            }
            if binding.kind == BorrowKind::Unique {
                return;
            }
            count += 1;
        }
        let state = if count == 0 {
            BorrowState::Released
        } else {
            BorrowState::Shared { count }
        };
        self.set_source(source, state);
    }

    fn set_source(&mut self, place: &Place, state: BorrowState) {
        if !should_track(place) {
            return;
        }
        if let Some(entry) = self.sources.iter_mut().find(|entry| entry.place == *place) {
            entry.state = state;
        } else {
            self.sources.push(BorrowStateEntry {
                place: place.clone(),
                state,
            });
        }
    }
}

fn merge_borrow_states(left: BorrowState, right: BorrowState) -> BorrowState {
    if left == right {
        return left;
    }
    match (left, right) {
        (BorrowState::Unique { source }, _) | (_, BorrowState::Unique { source }) => {
            BorrowState::Unique { source }
        }
        (BorrowState::Shared { count: left_count }, BorrowState::Shared { count: right_count }) => {
            BorrowState::Shared {
                count: left_count.max(right_count),
            }
        }
        (BorrowState::Shared { count }, BorrowState::Unborrowed)
        | (BorrowState::Unborrowed, BorrowState::Shared { count })
        | (BorrowState::Shared { count }, BorrowState::Released)
        | (BorrowState::Released, BorrowState::Shared { count }) => BorrowState::Shared { count },
        (BorrowState::Released, BorrowState::Unborrowed)
        | (BorrowState::Unborrowed, BorrowState::Released)
        | (BorrowState::Released, BorrowState::Released) => BorrowState::Released,
        (BorrowState::Unborrowed, BorrowState::Unborrowed) => BorrowState::Unborrowed,
    }
}
