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
    /// 入力の一部への参照と、入力に格納された参照値を区別する。
    pub(super) reborrowed: bool,
    pub(super) origin: Option<crate::span::Span>,
    /// 再借用を経由した参照先。借用元の所有者に加えて親の参照からの操作も制限する。
    parents: Vec<Place>,
}

impl BorrowBinding {
    fn projected_copy(&self, source: &Place, output: &Place) -> Option<Self> {
        if let Some(suffix) = place_suffix_after_prefix(&self.token, source) {
            if suffix.contains(&PlaceProjection::Deref) {
                return None;
            }
            let mut next = self.clone();
            next.token = place_with_suffix(output, &suffix, self.token.ty);
            return Some(next);
        }
        // 仮引数に含まれる参照を抽出したときは、その位置を入力側にも記録する。
        self.parameter?;
        let path = place_suffix_after_prefix(source, &self.token)?;
        if path.iter().any(|p| {
            matches!(
                p,
                PlaceProjection::Deref | PlaceProjection::StorageOffset(_)
            )
        }) {
            return None;
        }
        let mut next = self.clone();
        next.source = place_with_suffix(&self.source, &path, source.ty);
        next.token = output.clone();
        Some(next)
    }

    /// 参照を保持する位置と、参照を経由して読み書きする位置を区別する。
    /// 仮引数の参照先は呼び出し側で確定するので、逆参照を経路に残す。
    fn project_deref(&self, place: &Place, index: usize) -> Option<Place> {
        let token = &self.token;
        if token.root != place.root || !place.projections[..index].starts_with(&token.projections) {
            return None;
        }
        let mut target = self.source.clone();
        if self.parameter.is_some() {
            target
                .projections
                .extend_from_slice(&place.projections[token.projections.len()..index]);
            if !self.reborrowed {
                target.projections.push(PlaceProjection::Deref);
            }
        } else if token.projections.len() != index {
            return None;
        }
        target
            .projections
            .extend_from_slice(&place.projections[index + 1..]);
        target.ty = place.ty;
        Some(target)
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct BorrowTable {
    sources: Vec<BorrowStateEntry>,
    bindings: Vec<BorrowBinding>,
    /// 全経路で上書きした仮引数の参照先。分岐の合流時に積集合を取る。
    overwritten: Vec<Place>,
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

    pub(super) fn borrow(
        &mut self,
        source: &Place,
        token: &Place,
        kind: BorrowKind,
        span: crate::span::Span,
    ) {
        self.insert_binding(BorrowBinding {
            token: token.clone(),
            source: source.clone(),
            kind,
            parameter: None,
            reborrowed: false,
            origin: Some(span),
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
            reborrowed: false,
            origin: None,
            parents: Vec::new(),
        });
    }

    /// 参照を介してフィールドを借用すると、その参照の借用元に
    /// フィールドの経路を連結する。参照変数の寿命と借用元の寿命を区別する。
    pub(super) fn reborrow(&mut self, source: &Place, output: &Place, kind: BorrowKind) -> bool {
        let mut pending = Vec::new();
        let resolved = self.collect_reborrows(source, output, kind, &mut pending);
        self.apply_bindings(pending);
        resolved
    }

    pub(super) fn collect_reborrows(
        &self,
        source: &Place,
        output: &Place,
        kind: BorrowKind,
        pending: &mut Vec<BorrowBinding>,
    ) -> bool {
        let Some(index) = source
            .projections
            .iter()
            .position(|p| matches!(p, PlaceProjection::Deref))
        else {
            return false;
        };
        if source
            .projections
            .iter()
            .any(|p| matches!(p, PlaceProjection::StorageOffset(_)))
        {
            return false;
        }
        let before = pending.len();
        for binding in &self.bindings {
            let Some(target) = binding.project_deref(source, index) else {
                continue;
            };
            let mut next = binding.clone();
            next.source = target;
            next.reborrowed = true;
            next.kind = kind;
            push_unique_place(&mut next.parents, source);
            next.token = output.clone();
            pending.push(next);
        }
        pending.len() > before
    }

    pub(super) fn bindings(&self) -> &[BorrowBinding] {
        &self.bindings
    }

    /// 分岐で異なる参照が合流したときは、各参照先を代入先の候補に含める。
    pub(super) fn deref_targets(&self, place: &Place) -> Vec<Place> {
        let mut targets = Vec::new();
        if let Some(index) = place
            .projections
            .iter()
            .position(|p| *p == PlaceProjection::Deref)
        {
            for binding in &self.bindings {
                if let Some(target) = binding.project_deref(place, index) {
                    push_unique_place(&mut targets, &target);
                }
            }
        }
        targets
    }

    pub(super) fn overwrite(&mut self, target: &Place) {
        self.release_token_tree(target);
        if target.projections.contains(&PlaceProjection::Deref) {
            push_unique_place(&mut self.overwritten, target);
        }
    }

    pub(super) fn was_overwritten(&self, place: &Place) -> bool {
        self.overwritten
            .iter()
            .any(|target| place_suffix_after_prefix(place, target).is_some())
    }

    /// 参照を介した読み出しでは、参照先のフィールドが保持する借用を引き継ぐ。
    pub(super) fn read(&mut self, source: &Place, output: &Place, copy: bool) {
        if !source.projections.contains(&PlaceProjection::Deref) {
            return self.copy_or_move_token_tree(source, output, copy);
        }
        let mut pending = Vec::new();
        self.collect_read(source, output, &mut pending);
        self.apply_bindings(pending);
    }

    pub(super) fn collect_read(
        &self,
        source: &Place,
        output: &Place,
        pending: &mut Vec<BorrowBinding>,
    ) {
        let collect = |place: &Place, pending: &mut Vec<BorrowBinding>| {
            pending.extend(
                self.bindings
                    .iter()
                    .filter_map(|b| b.projected_copy(place, output)),
            );
        };
        let Some(index) = source
            .projections
            .iter()
            .position(|p| *p == PlaceProjection::Deref)
        else {
            return collect(source, pending);
        };
        let mut resolved = false;
        for binding in &self.bindings {
            let Some(target) = binding.project_deref(source, index) else {
                continue;
            };
            resolved = true;
            if binding.parameter.is_some() && !self.was_overwritten(&target) {
                let mut input = binding.clone();
                input.source = target.clone();
                input.token = output.clone();
                input.reborrowed = false;
                input.parents.clear();
                pending.push(input);
            }
            collect(&target, pending);
        }
        if !resolved {
            collect(source, pending);
        }
    }

    pub(super) fn apply_bindings(&mut self, bindings: Vec<BorrowBinding>) {
        for binding in bindings {
            self.insert_binding(binding);
        }
    }

    pub(super) fn copy_or_move_token_tree(
        &mut self,
        source: &Place,
        output: &Place,
        copy_shared: bool,
    ) {
        for index in 0..self.bindings.len() {
            let binding = &self.bindings[index];
            if (!copy_shared || binding.kind == BorrowKind::Unique)
                && binding.token.root == source.root
                && binding.token.projections.starts_with(&source.projections)
            {
                let suffix = &binding.token.projections[source.projections.len()..];
                if !suffix.contains(&PlaceProjection::Deref) {
                    self.bindings[index].token =
                        place_with_suffix(output, suffix, binding.token.ty);
                }
            } else if let Some(next) = binding.projected_copy(source, output) {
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

    /// 所有者のスコープを越えた参照は、その時点で失効する。
    /// 同じ戻り値に格納された他のフィールドや分岐元の借用は残す。
    pub(super) fn expire_binding(&mut self, binding: &BorrowBinding) {
        if let Some(index) = self.bindings.iter().position(|item| item == binding) {
            self.bindings.remove(index);
            if binding.parameter.is_none() {
                self.release_source(&binding.source);
            }
        }
    }

    pub(super) fn release_token_tree(&mut self, token: &Place) {
        let mut index = 0;
        while index < self.bindings.len() {
            if !place_suffix_after_prefix(&self.bindings[index].token, token)
                .is_some_and(|path| !path.contains(&PlaceProjection::Deref))
            {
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
        let mut live: Vec<_> = self
            .bindings
            .iter()
            .map(|binding| {
                binding.token.projections.contains(&PlaceProjection::Deref) || is_used(binding)
            })
            .collect();
        // 参照先の構造体に格納された参照は、構造体の名前が以後現れなくても
        // 参照経由で読み出せる。入れ子の参照を含めて到達可能な借用を保持する。
        while live.contains(&false) {
            let mut changed = false;
            for (i, binding) in self.bindings.iter().enumerate() {
                if live[i] && binding.parameter.is_none() {
                    for (j, other) in self.bindings.iter().enumerate() {
                        if !live[j] && places_overlap(&other.token, &binding.source) {
                            live[j] = true;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        for (index, is_live) in live.into_iter().enumerate().rev() {
            if is_live {
                continue;
            }
            let binding = self.bindings.remove(index);
            if binding.parameter.is_none() {
                self.release_source(&binding.source);
            }
        }
    }

    /// 参照の移動や再借用を経由した書き込みを、呼び出し元の引数に対応付ける。
    pub(super) fn deref_parameter(&self, place: &Place) -> Option<usize> {
        let end = place
            .projections
            .iter()
            .position(|p| *p == PlaceProjection::Deref)?;
        self.bindings.iter().find_map(|binding| {
            let token = &binding.token;
            if token.root == place.root && place.projections[..end].starts_with(&token.projections)
            {
                binding.parameter
            } else {
                None
            }
        })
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

    /// 競合が確定した時点で生きている借用の起点を集める。
    /// 参照のコピーは同じ起点を持つ。再借用は親の参照を経由した操作にも影響する。
    pub(super) fn conflicting_origins(
        &self,
        place: &Place,
        active: &BorrowState,
    ) -> Vec<crate::span::Span> {
        let deref = place
            .projections
            .iter()
            .position(|p| *p == PlaceProjection::Deref);
        let mut origins = Vec::new();
        for binding in &self.bindings {
            let Some(origin) = binding.origin else { continue };
            let matches_state = match active {
                BorrowState::Shared { .. } => binding.kind == BorrowKind::Shared,
                BorrowState::Unique { source } => {
                    binding.kind == BorrowKind::Unique && binding.source == **source
                }
                BorrowState::Unborrowed | BorrowState::Released => false,
            };
            if !matches_state {
                continue;
            }
            let through_token = deref.is_some_and(|end| {
                binding.token.root == place.root
                    && binding.token.projections == place.projections[..end]
            });
            if through_token
                || places_overlap(&binding.source, place)
                || binding
                    .parents
                    .iter()
                    .any(|parent| places_overlap(parent, place))
            {
                origins.push(origin);
            }
        }
        origins.sort_unstable_by_key(|span| (span.file_id.0, span.start, span.end));
        origins.dedup();
        origins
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
        if let Some(first) = paths.first() {
            for target in &first.overwritten {
                if paths.iter().all(|path| path.was_overwritten(target)) {
                    out.overwritten.push(target.clone());
                }
            }
        }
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
