use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::layout::aggregate_fields_with_offsets;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::cell_state_raw_access::{
    address_is_identifiable, cell_overlaps_access, exact_address_suffix, has_symbolic_offset,
    storage_path_overlaps_access,
};
use super::cell_state_raw_range::{
    merge_initialized_raw_byte_range_refs, rekey_initialized_raw_byte_ranges,
    InitializedRawByteRange,
};
use super::cell_state_raw_range_merge::merge_initialized_raw_byte_range_refs_with_raw_aliases;
use super::initialized_alias::RawCellAddressAliases;
use super::lower_aggregate_projection::aggregate_field_projection_by_index;
use super::model::{BorrowKind, CellState, CellStateEntry, Place, PlaceProjection, ResourceOffset};
use super::place_utils::{
    place_with_suffix, projection_result_type, push_unique_place, raw_memory_cell_place, should_track,
};
use super::raw_cell_value_flow::RawCellValueFlowFacts;
use super::type_pattern::type_pattern_matches;

/// 読み出しの可否と破棄義務を区別する。未初期化の経路と移動済みの
/// 経路の合流では読み出しを拒否するが、生存する所有者は存在しない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CellJoin {
    General,
    MissingWrite,
    Vacant,
}

#[derive(Debug, Clone)]
pub(super) struct TrackedCell {
    entry: CellStateEntry,
    join: CellJoin,
}

impl TrackedCell {
    fn new(place: Place, state: CellState, join: CellJoin) -> Self {
        Self { entry: CellStateEntry { place, state }, join }
    }

    fn set_state(&mut self, state: CellState) {
        self.entry.state = state;
        self.join = CellJoin::General;
    }
}

impl core::ops::Deref for TrackedCell {
    type Target = CellStateEntry;

    fn deref(&self) -> &Self::Target {
        &self.entry
    }
}

// 診断の理由だけが異なる経路はまとめられる。破棄義務が異なる経路は区別する。
impl PartialEq for TrackedCell {
    fn eq(&self, other: &Self) -> bool {
        self.entry == other.entry
            && (self.join == CellJoin::Vacant) == (other.join == CellJoin::Vacant)
    }
}
impl Eq for TrackedCell {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct CellTable {
    cells: Vec<TrackedCell>,
    owned_raw_storage_roots: Vec<Place>,
    external_raw_storage_roots: Vec<Place>,
    pub(super) raw_cell_value_flows: RawCellValueFlowFacts,
    pub(super) initialized_raw_byte_ranges: Vec<InitializedRawByteRange>,
}
impl CellTable {
    pub(super) fn into_entries(self) -> Vec<CellStateEntry> {
        self.cells.into_iter().map(|cell| cell.entry).collect()
    }

    pub(super) fn entries(&self) -> &[TrackedCell] {
        &self.cells
    }

    /// 同じ検査状態を持つ経路の重複を除く際は、全経路で一致する理由を残す。
    pub(super) fn retain_common_read_causes(&mut self, other: &Self) {
        for (entry, other) in self.cells.iter_mut().zip(&other.cells) {
            if entry.join != other.join {
                entry.join = CellJoin::General;
            }
        }
    }

    /// 別のフィールドや重なるアドレスの状態からは、読み出し失敗の原因を断定しない。
    pub(super) fn read_failure_state(&self, place: &Place, state: CellState) -> CellState {
        if state == CellState::MaybeMoved
            && self.cells.iter().any(|entry| entry.join == CellJoin::MissingWrite && entry.place == *place)
        {
            CellState::Uninit
        } else {
            state
        }
    }

    pub(super) fn has_maybe_moved_non_copy_entries(&self, types: &TypeCtx) -> bool {
        self.cells.iter().any(|entry| {
            matches!(entry.state, CellState::MaybeMoved) && !types.is_copy(entry.place.ty)
        })
    }

    pub(super) fn availability_state(&self, place: &Place) -> CellState {
        self.availability_state_by(place, None, None, None, &|left, right| left == right)
    }

    pub(super) fn availability_state_with_types(
        &self,
        types: &TypeCtx,
        place: &Place,
    ) -> CellState {
        self.availability_state_with_aliases(types, place, None)
    }

    pub(super) fn availability_state_with_aliases(
        &self,
        types: &TypeCtx,
        place: &Place,
        aliases: Option<&RawCellAddressAliases>,
    ) -> CellState {
        self.availability_state_by(place, Some(types), aliases, None, &|left, right| {
            type_pattern_matches(types, left, right)
        })
    }

    pub(super) fn availability_state_for_borrow(
        &self,
        types: &TypeCtx,
        place: &Place,
        kind: BorrowKind,
    ) -> CellState {
        self.availability_state_by(place, Some(types), None, Some(kind), &|left, right| {
            type_pattern_matches(types, left, right)
        })
    }

    fn availability_state_by(
        &self,
        place: &Place,
        types: Option<&TypeCtx>,
        aliases: Option<&RawCellAddressAliases>,
        borrow: Option<BorrowKind>,
        type_matches: &impl Fn(TypeId, TypeId) -> bool,
    ) -> CellState {
        let exact_state = self
            .cells
            .iter()
            .find(|entry| entry.place == *place)
            .map(|entry| entry.state.clone());
        if let Some(state) = exact_state.as_ref() {
            if !matches!(state, CellState::Initialized(_)) {
                return state.clone();
            }
        }
        let mut ancestor_state = None;
        let mut descendant_state = None;
        let mut raw_cell_state = None;
        for entry in &self.cells {
            if borrow == Some(BorrowKind::Unique)
                && matches!(entry.state, CellState::Initialized(_))
                && types.is_some_and(|types| shared_reference_source(types, &entry.place, place))
            {
                // 共有参照の指示先が明示的に初期化済みでも、排他的な借用の根拠にはならない。
                return CellState::Uninit;
            }
            if entry.place != *place && !matches!(entry.state, CellState::Initialized(_)) {
                if ancestor_state.is_none()
                    && (cell_descendant_state_flows(&entry.place, place)
                        || types.is_some_and(|types| {
                            shared_reference_source(types, &entry.place, place)
                        }))
                {
                    ancestor_state = Some(entry.state.clone());
                }
                if descendant_state.is_none() && cell_descendant_state_flows(place, &entry.place) {
                    descendant_state = Some(entry.state.clone());
                }
                if raw_cell_state.is_none()
                    && raw_cell_state_flows_to_query(&entry.place, place, types)
                {
                    raw_cell_state = Some(entry.state.clone());
                }
            }
        }
        if let Some(state) = ancestor_state {
            return state;
        }
        if let Some(state) = descendant_state {
            return state;
        }
        if let Some(state) = raw_cell_state {
            return state;
        }
        // 位置が不明な書き込みも移動や破棄の検査対象に残す。
        // 同じ表現の読み出しを、初期化した位置と同一とは判定できない。
        if place.projections.contains(&PlaceProjection::Deref) && !address_is_identifiable(place) {
            return if self.missing_cell_is_external(place) {
                CellState::Initialized(place.ty)
            } else {
                CellState::Uninit
            };
        }
        if let Some(state @ CellState::Initialized(_)) = exact_state {
            return state;
        }
        for entry in &self.cells {
            if let CellState::Initialized(ty) = entry.state {
                if initialized_state_flows_to_by(&entry.place, place, ty, types, borrow, type_matches) {
                    return CellState::Initialized(place.ty);
                }
                // 同じ添字の再読にも新しい一時値が割り当てられる。
                // 代入で失効する別名は、読み出し時点の事実だけを使う。
                let Some(aliases) = aliases else {
                    continue;
                };
                if entry.place.root == place.root
                    && (has_symbolic_offset(place) || has_symbolic_offset(&entry.place))
                    && entry.place.projections.contains(&PlaceProjection::Deref)
                    && type_matches(ty, place.ty)
                    && super::raw_cell_value_flow_alias::raw_cell_places_equivalent_with_aliases(
                        &entry.place, place, aliases,
                    )
                {
                    return CellState::Initialized(place.ty);
                }
            }
        }
        if self.missing_cell_is_external(place) {
            return CellState::Initialized(place.ty);
        }
        CellState::Uninit
    }

    pub(super) fn mark_initialized(&mut self, place: &Place) {
        // 同じ場所の行を更新し、上書きで無効になる射影だけを同じ走査で除く。
        // 定数そのものを記録しない場合も、その参照先の古い状態は除く。
        let mut insert = should_track(place);
        self.cells.retain_mut(|entry| {
            if entry.place == *place {
                if insert {
                    entry.set_state(CellState::Initialized(place.ty));
                    insert = false;
                }
                true
            } else {
                entry.place.suffix_after(place).is_none()
            }
        });
        if insert {
            self.cells.push(TrackedCell::new(
                place.clone(), CellState::Initialized(place.ty), CellJoin::General,
            ));
        }
    }

    pub(super) fn mark_raw_cell_moved(&mut self, address: &Place, ty: TypeId, types: &TypeCtx) {
        self.cells
            .retain(|entry| !raw_cell_entry_invalidated_by_raw_move(entry, address, ty, types));
        self.clear_initialized_raw_byte_ranges_under(address);
        let cell = raw_memory_cell_place(address, ty);
        self.set_state(&cell, CellState::Moved);
    }

    pub(super) fn set_state(&mut self, place: &Place, state: CellState) {
        self.set_state_with_join(place, state, CellJoin::General);
    }

    fn set_state_with_join(&mut self, place: &Place, state: CellState, join: CellJoin) {
        if !should_track(place) {
            return;
        }
        if let Some(cell) = self.cells.iter_mut().find(|entry| entry.place == *place) {
            cell.entry.state = state;
            cell.join = join;
        } else {
            self.cells.push(TrackedCell::new(place.clone(), state, join));
        }
    }

    pub(super) fn mark_owned_raw_storage_root(&mut self, address: &Place) {
        push_unique_place(&mut self.owned_raw_storage_roots, address);
    }

    pub(super) fn mark_external_raw_storage_root(&mut self, address: &Place) {
        push_unique_place(&mut self.external_raw_storage_roots, address);
    }

    pub(super) fn release_owned_raw_storage_under(&mut self, address: &Place) {
        self.owned_raw_storage_roots
            .retain(|root| !raw_addresses_overlap(root, address));
    }

    pub(super) fn owns_raw_storage_under(&self, address: &Place) -> bool {
        self.owned_raw_storage_roots
            .iter()
            .any(|root| raw_addresses_overlap(root, address))
    }

    pub(super) fn raw_cell_is_untracked_external(&self, address: &Place) -> bool {
        !self.has_raw_cell_entry_under(address)
            && !self.owns_raw_storage_under(address)
            && self
                .external_raw_storage_roots
                .iter()
                .any(|root| external_raw_storage_address_overlaps(root, address))
    }

    pub(super) fn external_raw_storage_overlaps(&self, address: &Place) -> bool {
        self.external_raw_storage_roots
            .iter()
            .any(|root| external_raw_storage_address_overlaps(root, address))
    }

    pub(super) fn raw_address_has_tracked_storage(&self, address: &Place) -> bool {
        self.has_raw_cell_entry_under(address)
            || self.owns_raw_storage_under(address)
            || self.external_raw_storage_overlaps(address)
    }

    /// 実行時の初期化を参照できるかを、読み出すバイト区間について判定する。
    /// 所有する領域は全体を追跡する。外部のポインタを保持する隣のセルは
    /// 読み出す区間と重なる場合に限り、この位置の初期状態を失効させる。
    pub(super) fn raw_access_has_tracked_storage(
        &self,
        address: &Place,
        ty: TypeId,
        types: &TypeCtx,
    ) -> bool {
        self.owns_raw_storage_under(address)
            || self.external_raw_storage_roots.iter().any(|root| {
                external_raw_storage_address_overlaps(root, address)
                    && storage_path_overlaps_access(root, address, ty, types) != Some(false)
            })
            || self.cells.iter().any(|entry| {
                storage_path_overlaps_access(&entry.place, address, ty, types).unwrap_or_else(|| {
                    entry.place.root == address.root
                        && entry.place.projections.contains(&PlaceProjection::Deref)
                })
            })
    }

    /// 一部の経路で失われた値は、読み出しにも解放済みの証明にも使えない。
    pub(super) fn invalidate_possible_raw_cells_under(&mut self, address: &Place) {
        for entry in &mut self.cells {
            if (entry.join != CellJoin::General || matches!(entry.state, CellState::Initialized(_)))
                && raw_cell_suffix_after_address(&entry.place, address).is_some()
            {
                entry.set_state(CellState::MaybeMoved);
            }
        }
        self.raw_cell_value_flows.clear_under_address(address);
        self.clear_initialized_raw_byte_ranges_under(address);
    }

    /// 範囲転送の書き込み先に重なるセルだけを失効させる。
    pub(super) fn clear_overwritten_raw_cells(
        &mut self,
        address: &Place,
        overlaps: impl Fn(&Place, TypeId) -> bool,
    ) {
        self.cells.retain(|entry| {
            raw_cell_address_prefix(&entry.place)
                .is_none_or(|cell| !overlaps(&cell, entry.place.ty))
        });
        self.raw_cell_value_flows.clear_under_address(address);
    }

    pub(super) fn clear_raw_cells_under(&mut self, address: &Place) {
        self.cells
            .retain(|entry| raw_cell_suffix_after_address(&entry.place, address).is_none());
        self.raw_cell_value_flows.clear_under_address(address);
        self.clear_initialized_raw_byte_ranges_under(address);
    }

    pub(super) fn clear_raw_cells_overwritten_by_store(
        &mut self,
        address: &Place,
        value_ty: TypeId,
        types: &TypeCtx,
    ) {
        self.cells.retain(|entry| {
            !cell_overlaps_access(&entry.place, address, value_ty, types)
                .unwrap_or_else(|| raw_cell_suffix_after_address(&entry.place, address).is_some())
                || initialized_copy_cell_survives_store(entry, value_ty, types)
        });
    }

    pub(super) fn extend_entries(&mut self, entries: Vec<CellStateEntry>) {
        for entry in entries {
            self.set_state(&entry.place, entry.state);
        }
    }

    /// 再確保で切り捨てた領域の初期化状態は、再拡張しても復元しない。
    /// 解放義務を伴うセルは別途 collection slot の生存検査が扱う。
    pub(super) fn limit_initialized_raw_prefix(
        &mut self,
        owner: &Place,
        address: &Place,
        sizes: Option<(&Place, &Place)>,
        raw_aliases: &RawCellAddressAliases,
        types: &TypeCtx,
    ) {
        use super::cell_state_raw_copy::raw_cell_suffix_is_covered_by_byte_count;
        use super::cell_state_raw_range_copy::RetainedPrefix;

        // 生きたセルも初期化範囲もなければ、引数の整数条件を求めずに済む。
        let prefix = core::cell::OnceCell::new();
        let limit = || prefix.get_or_init(|| RetainedPrefix::new(sizes, raw_aliases));

        self.cells.retain(|entry| {
            if raw_cell_suffix_after_address(&entry.place, address).is_none() {
                return true;
            }
            if !types.is_copy(entry.place.ty) {
                return true;
            }
            let Some(suffix) = exact_raw_cell_suffix_after_address(&entry.place, address) else {
                return false;
            };
            limit().as_ref().is_some_and(|prefix| {
                raw_cell_suffix_is_covered_by_byte_count(
                    suffix, entry.place.ty, &prefix.known_bytes(), raw_aliases, types,
                )
            })
        });
        self.raw_cell_value_flows.clear_under_address(address);
        self.initialized_raw_byte_ranges.retain_mut(|range| {
            if raw_address_suffix_after_address(range.address(), address).is_none() {
                return true;
            }
            let Some(kept) = limit().as_ref().and_then(|prefix| {
                prefix.count(owner, address, range, raw_aliases)
            }) else {
                return false;
            };
            range.count = kept;
            true
        });
    }

    pub(super) fn rekey_raw_cells(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        let mut relocated = Vec::new();
        self.cells.retain(|entry| {
            let Some(suffix) = exact_raw_cell_suffix_after_address(&entry.place, source) else {
                return true;
            };
            relocated.push(TrackedCell::new(
                place_with_suffix(target, suffix, entry.place.ty),
                entry.state.clone(),
                entry.join,
            ));
            false
        });
        for cell in relocated {
            self.set_state_with_join(&cell.entry.place, cell.entry.state, cell.join);
        }
        rekey_raw_storage_roots(&mut self.owned_raw_storage_roots, source, target);
        rekey_raw_storage_roots(&mut self.external_raw_storage_roots, source, target);
        self.raw_cell_value_flows
            .rekey_under_address(source, target);
        rekey_initialized_raw_byte_ranges(&mut self.initialized_raw_byte_ranges, source, target);
    }

    pub(super) fn live_non_copy_raw_cells_under(
        &self,
        address: &Place,
        types: &TypeCtx,
    ) -> Vec<CellStateEntry> {
        self.live_non_copy_raw_cells_at(address, None, types)
    }

    pub(super) fn live_non_copy_raw_cells_at(
        &self,
        address: &Place,
        access_ty: Option<TypeId>,
        types: &TypeCtx,
    ) -> Vec<CellStateEntry> {
        self.cells
            .iter()
            .filter(|entry| {
                access_ty
                    .and_then(|ty| cell_overlaps_access(&entry.place, address, ty, types))
                    .unwrap_or_else(|| {
                        raw_cell_suffix_after_address(&entry.place, address).is_some()
                    })
                    && raw_cell_state_has_live_non_copy_obligation(entry, types)
            })
            .map(|cell| cell.entry.clone())
            .collect()
    }

    pub(super) fn relocate_collection_managed_non_copy_raw_cells(
        &self,
        source: &Place,
        destination: &Place,
        certified_cells: &[Place],
        types: &TypeCtx,
    ) -> Vec<CellStateEntry> {
        self.cells
            .iter()
            .filter_map(|entry| {
                if !certified_cells.iter().any(|cell| cell == &entry.place) {
                    return None;
                }
                let suffix = raw_cell_suffix_after_address(&entry.place, source)?;
                if !raw_cell_state_has_live_non_copy_obligation(entry, types) {
                    return None;
                }
                Some(CellStateEntry {
                    place: place_with_suffix(destination, &suffix, entry.place.ty),
                    state: entry.state.clone(),
                })
            })
            .collect()
    }

    pub(super) fn merge_paths(paths: &[CellTable]) -> Self {
        let path_refs = paths.iter().collect::<Vec<_>>();
        Self::merge_path_refs(&path_refs)
    }

    pub(super) fn merge_path_refs(paths: &[&CellTable]) -> Self {
        let mut out = Self::merge_cells(paths);
        out.initialized_raw_byte_ranges = merge_initialized_raw_byte_range_refs(paths);
        out
    }

    fn merge_cells(paths: &[&CellTable]) -> Self {
        let mut out = CellTable::default();
        let mut places = Vec::new();
        let mut seen_places = BTreeSet::new();
        for path in paths {
            for entry in &path.cells {
                if seen_places.insert(&entry.place) {
                    places.push(&entry.place);
                }
            }
            for root in &path.owned_raw_storage_roots {
                push_unique_place(&mut out.owned_raw_storage_roots, root);
            }
            for root in &path.external_raw_storage_roots {
                push_unique_place(&mut out.external_raw_storage_roots, root);
            }
        }
        out.raw_cell_value_flows = RawCellValueFlowFacts::merge_path_refs(paths);
        let indexes = paths
            .iter()
            .map(|path| CellMergeIndex::new(path))
            .collect::<Vec<_>>();
        out.cells.reserve(places.len());
        for place in places {
            let mut writes_only = true;
            let mut vacant = matches!(place.projections.last(), Some(PlaceProjection::Deref));
            let mut states = indexes.iter().map(|path| {
                let state = path.state_for_merge(place);
                // 一部のアドレスだけが重なる場合は、記録された値の生存を否定できない。
                // 外部から受け取った領域の未記録の要素は state_for_merge が初期化済みとする。
                if vacant {
                    vacant = path.exact_states.get(place).map_or_else(
                        || matches!(state, CellState::Uninit | CellState::Moved | CellState::Dropped)
                            && !path.table.missing_cell_is_external(place),
                        |entry| matches!(entry.state,
                            CellState::Uninit | CellState::Moved | CellState::Dropped
                        ) || entry.join == CellJoin::Vacant,
                    );
                }
                writes_only &= match state {
                    CellState::Uninit => true,
                    CellState::Initialized(ty) => ty == place.ty,
                    CellState::MaybeMoved => path.exact_states.get(place)
                        .is_some_and(|entry| entry.join == CellJoin::MissingWrite),
                    CellState::Moved | CellState::Dropped => false,
                };
                state
            });
            if let Some(mut merged) = states.next() {
                for state in states {
                    merged = merge_cell_states(merged, state);
                }
                let join = match merged {
                    CellState::MaybeMoved if vacant => CellJoin::Vacant,
                    CellState::MaybeMoved if writes_only => CellJoin::MissingWrite,
                    _ => CellJoin::General,
                };
                out.cells.push(TrackedCell::new(place.clone(), merged, join));
            }
        }
        out
    }

    pub(super) fn merge_path_refs_with_raw_aliases(
        paths: &[&CellTable],
        raw_alias_paths: &[&RawCellAddressAliases],
        merged_raw_aliases: &RawCellAddressAliases,
    ) -> Self {
        let mut out = Self::merge_cells(paths);
        out.initialized_raw_byte_ranges = merge_initialized_raw_byte_range_refs_with_raw_aliases(
            paths,
            raw_alias_paths,
            merged_raw_aliases,
        );
        out
    }

    fn has_raw_cell_entry_under(&self, address: &Place) -> bool {
        self.cells
            .iter()
            .any(|entry| raw_cell_suffix_after_address(&entry.place, address).is_some())
    }

    /// 呼び出し側で完全一致する行がないと確認した後、領域の帰属を調べる。
    fn missing_cell_is_external(&self, place: &Place) -> bool {
        self.owned_raw_storage_roots
            .iter()
            .all(|root| raw_cell_suffix_after_address(place, root).is_none())
            && self
                .external_raw_storage_roots
                .iter()
                .any(|root| external_raw_cell_suffix_after_storage_root(place, root).is_some())
    }
}

struct CellMergeIndex<'a> {
    table: &'a CellTable,
    exact_states: BTreeMap<&'a Place, &'a TrackedCell>,
    non_initialized: Vec<&'a CellStateEntry>,
    initialized: Vec<&'a CellStateEntry>,
}

impl<'a> CellMergeIndex<'a> {
    fn new(table: &'a CellTable) -> Self {
        let mut exact_states = BTreeMap::new();
        let mut non_initialized: Vec<&CellStateEntry> = Vec::new();
        let mut initialized: Vec<&CellStateEntry> = Vec::new();
        for entry in &table.cells {
            exact_states.insert(&entry.place, entry);
            if matches!(entry.state, CellState::Initialized(_)) {
                initialized.push(entry);
            } else {
                non_initialized.push(entry);
            }
        }
        // 継承と重なりの判定は同じ起点に限る。安定ソートで候補の優先順を維持する。
        for entries in [&mut non_initialized, &mut initialized] {
            entries.sort_by(|a, b| a.place.root.cmp(&b.place.root));
        }
        Self {
            table,
            exact_states,
            non_initialized,
            initialized,
        }
    }

    fn same_root<'b>(
        entries: &'b [&'a CellStateEntry],
        place: &Place,
    ) -> &'b [&'a CellStateEntry] {
        let start = entries.partition_point(|e| e.place.root < place.root);
        let rest = &entries[start..];
        &rest[..rest.partition_point(|e| e.place.root == place.root)]
    }

    /// 合流時は、移動したフィールドの状態をそのフィールドの行に保持する。
    /// 親の行に転記すると、次の参照で兄弟フィールドにも移動が伝播する。
    /// 親全体を使用する時点で availability_state_by が子の状態も照合する。
    fn state_for_merge(&self, place: &Place) -> CellState {
        let exact_state = self.exact_states.get(place).map(|entry| &entry.state);
        if let Some(state) = exact_state {
            if !matches!(state, CellState::Initialized(_)) {
                return state.clone();
            }
        }
        let mut raw_cell_state = None;
        for entry in Self::same_root(&self.non_initialized, place) {
            if entry.place == *place {
                continue;
            }
            if cell_descendant_state_flows(&entry.place, place) {
                return entry.state.clone();
            }
            if raw_cell_state.is_none() && raw_cell_state_flows_to_query(&entry.place, place, None)
            {
                raw_cell_state = Some(entry.state.clone());
            }
        }
        if let Some(state) = raw_cell_state {
            return state;
        }
        if let Some(state) = exact_state {
            return state.clone();
        }
        for entry in Self::same_root(&self.initialized, place) {
            let CellState::Initialized(ty) = entry.state else {
                continue;
            };
            if initialized_state_flows_to_by(&entry.place, place, ty, None, None, &|left, right| {
                left == right
            }) {
                return CellState::Initialized(place.ty);
            }
        }
        if self.table.missing_cell_is_external(place) {
            return CellState::Initialized(place.ty);
        }
        CellState::Uninit
    }
}

fn initialized_state_flows_to_by(
    prefix: &Place,
    place: &Place,
    initialized_ty: TypeId,
    types: Option<&TypeCtx>,
    borrow: Option<BorrowKind>,
    type_matches: &impl Fn(TypeId, TypeId) -> bool,
) -> bool {
    let direct = place.suffix_after(prefix);
    let Some(suffix) = direct.or_else(|| exact_address_suffix(place, prefix)) else {
        return false;
    };
    if suffix
        .iter()
        .any(|projection| matches!(projection, PlaceProjection::Deref))
    {
        return types.is_some_and(|types| {
            if direct.is_some() && shared_reference_source(types, prefix, place) {
                return types.same_type(prefix.ty, initialized_ty)
                    && shared_reference_projection(types, initialized_ty, place.ty, suffix, borrow);
            }
            // 可変参照の指示先から Copy 値を直接読み出す。
            if matches!(suffix, [PlaceProjection::Deref])
                && direct.is_some()
                && projection_result_type(types, initialized_ty, &PlaceProjection::Deref)
                    .is_some_and(|ty| types.same_type(ty, place.ty) && types.is_copy(ty))
            {
                return true;
            }
            initialized_storage_view_flows_to(types, initialized_ty, place.ty, suffix)
        });
    }
    if suffix.is_empty()
        && prefix
            .projections
            .iter()
            .any(|projection| matches!(projection, PlaceProjection::Deref))
    {
        return type_matches(initialized_ty, place.ty);
    }
    true
}

fn shared_reference_source(types: &TypeCtx, reference: &Place, place: &Place) -> bool {
    matches!(place.suffix_after(reference), Some([PlaceProjection::Deref, ..]))
        && matches!(
            types.get_ref(types.resolve_named_type_id(types.resolve_id(reference.ty))),
            TypeKind::Reference(_, false)
        )
}

/// 共有参照を関数の戻り値や列挙子の束縛から取得しても、その型が保証する
/// フィールドを借用できる。参照先から値を取り出すには Copy が必要である。
fn shared_reference_projection(
    types: &TypeCtx,
    reference_ty: TypeId,
    target_ty: TypeId,
    suffix: &[PlaceProjection],
    borrow: Option<BorrowKind>,
) -> bool {
    if matches!(borrow, Some(BorrowKind::Unique))
        || (borrow.is_none() && !types.is_copy(target_ty))
    {
        return false;
    }
    let [PlaceProjection::Deref, fields @ ..] = suffix else {
        return false;
    };
    let Some(mut ty) = projection_result_type(types, reference_ty, &PlaceProjection::Deref) else {
        return false;
    };
    for (step, field) in fields.iter().enumerate() {
        let (PlaceProjection::Field { index, .. } | PlaceProjection::TupleField { index, .. }) = field
        else {
            return false;
        };
        let next = if step + 1 == fields.len() {
            // 型引数を含むフィールドは、所有者の型引数を適用して実際の結果型と照合する。
            target_ty
        } else if let Some(next) = projection_result_type(types, ty, field) {
            next
        } else {
            return false;
        };
        if aggregate_field_projection_by_index(types, ty, *index, next).as_ref() != Some(field) {
            return false;
        }
        ty = next;
    }
    types.same_type(ty, target_ty)
}

fn initialized_storage_view_flows_to(
    types: &TypeCtx,
    initialized_ty: TypeId,
    query_ty: TypeId,
    suffix: &[PlaceProjection],
) -> bool {
    if !types.is_copy(query_ty) {
        return false;
    }
    let [PlaceProjection::StorageOffset(ResourceOffset::Known(offset_bytes)), PlaceProjection::Deref, rest @ ..] =
        suffix
    else {
        return false;
    };
    let Some(field) = aggregate_fields_with_offsets(types, initialized_ty)
        .into_iter()
        .find(|field| field.offset == *offset_bytes)
    else {
        return false;
    };
    let Some(projected_ty) = rest.iter().try_fold(field.ty, |ty, projection| {
        if matches!(
            projection,
            PlaceProjection::Deref | PlaceProjection::StorageOffset(_)
        ) {
            None
        } else {
            projection_result_type(types, ty, projection)
        }
    }) else {
        return false;
    };
    type_pattern_matches(types, projected_ty, query_ty)
}

fn cell_descendant_state_flows(prefix: &Place, place: &Place) -> bool {
    place.suffix_after(prefix).is_some_and(|suffix| {
        suffix.iter().all(|projection| {
            !matches!(
                projection,
                PlaceProjection::Deref | PlaceProjection::StorageOffset(_)
            )
        })
    })
}

fn raw_cell_state_flows_to_query(entry: &Place, query: &Place, types: Option<&TypeCtx>) -> bool {
    if entry.root != query.root {
        return false;
    }
    let Some(query_address) = raw_cell_address_prefix(query) else {
        return false;
    };
    if query.projections.len() == query_address.projections.len() + 1 {
        if let Some(overlap) =
            types.and_then(|ctx| cell_overlaps_access(entry, &query_address, query.ty, ctx))
        {
            return overlap;
        }
    }
    raw_cell_suffix_after_address(entry, &query_address).is_some()
}

pub(super) fn raw_cell_address_prefix(cell: &Place) -> Option<Place> {
    let deref_index = cell
        .projections
        .iter()
        .position(|projection| matches!(projection, PlaceProjection::Deref))?;
    Some(Place {
        root: cell.root.clone(),
        projections: cell.projections[..deref_index].to_vec(),
        ty: cell.ty,
    })
}

fn raw_cell_state_has_live_non_copy_obligation(entry: &TrackedCell, types: &TypeCtx) -> bool {
    match entry.state {
        CellState::Initialized(ty) => !types.is_copy(ty),
        CellState::MaybeMoved => entry.join != CellJoin::Vacant && !types.is_copy(entry.place.ty),
        CellState::Uninit | CellState::Moved | CellState::Dropped => false,
    }
}

fn initialized_copy_cell_survives_store(
    entry: &CellStateEntry,
    value_ty: TypeId,
    types: &TypeCtx,
) -> bool {
    let CellState::Initialized(entry_ty) = entry.state else {
        return false;
    };
    types.is_copy(entry_ty)
        && types.is_copy(value_ty)
        && type_pattern_matches(types, entry_ty, value_ty)
}

/// 同じアドレスの配下にあるセルの状態だけを伝播する。
pub(super) fn exact_raw_cell_suffix_after_address<'a>(
    cell: &'a Place,
    address: &Place,
) -> Option<&'a [PlaceProjection]> {
    exact_address_suffix(cell, address)
        .filter(|suffix| suffix.contains(&PlaceProjection::Deref))
}

/// 失効と競合の検査では、アドレスと重なる可能性のあるセルも含める。
pub(super) fn raw_cell_suffix_after_address(
    cell: &Place,
    address: &Place,
) -> Option<Vec<PlaceProjection>> {
    let suffix = place_suffix_after_address_prefix(cell, address)?;
    if suffix
        .iter()
        .any(|projection| matches!(projection, PlaceProjection::Deref))
    {
        Some(suffix)
    } else {
        None
    }
}

pub(super) fn raw_address_suffix_after_address(
    address: &Place,
    prefix: &Place,
) -> Option<Vec<PlaceProjection>> {
    let suffix = place_suffix_after_address_prefix(address, prefix)?;
    if suffix
        .iter()
        .any(|projection| matches!(projection, PlaceProjection::Deref))
    {
        None
    } else {
        Some(suffix)
    }
}

fn raw_cell_belongs_to_address_cell(cell: &Place, address: &Place) -> bool {
    matches!(
        address_suffix(cell, address).and_then(|suffix| suffix.first()),
        Some(PlaceProjection::Deref)
    )
}

fn raw_cell_entry_invalidated_by_raw_move(
    entry: &CellStateEntry,
    address: &Place,
    ty: TypeId,
    types: &TypeCtx,
) -> bool {
    if let Some(overlap) = cell_overlaps_access(&entry.place, address, ty, types) {
        return overlap;
    }
    raw_cell_belongs_to_address_cell(&entry.place, address)
        || (matches!(entry.state, CellState::Initialized(_))
            && raw_cell_address_prefix(&entry.place)
                .is_some_and(|entry_address| raw_addresses_overlap(&entry_address, address)))
}

pub(super) fn raw_addresses_overlap(left: &Place, right: &Place) -> bool {
    address_suffix(left, right).is_some() || address_suffix(right, left).is_some()
}

fn external_raw_storage_address_overlaps(root: &Place, address: &Place) -> bool {
    raw_addresses_overlap(root, address)
        || place_suffix_after_external_storage_root(address, root).is_some()
        || place_suffix_after_external_storage_root(root, address).is_some()
}

fn external_raw_cell_suffix_after_storage_root(
    cell: &Place,
    root: &Place,
) -> Option<Vec<PlaceProjection>> {
    if let Some(suffix) = raw_cell_suffix_after_address(cell, root) {
        return Some(suffix);
    }
    let address = raw_cell_address_prefix(cell)?;
    let mut suffix = place_suffix_after_external_storage_root(&address, root)?;
    suffix.extend(
        cell.projections[address.projections.len()..]
            .iter()
            .cloned(),
    );
    Some(suffix)
}

fn rekey_raw_storage_roots(roots: &mut Vec<Place>, source: &Place, target: &Place) {
    let mut relocated = Vec::new();
    roots.retain(|root| {
        if !raw_addresses_overlap(root, source) {
            return true;
        }
        if let Some(suffix) = place_suffix_after_address_prefix(root, source) {
            let place = place_with_suffix(target, &suffix, root.ty);
            push_unique_place(&mut relocated, &place);
            return false;
        }
        if raw_address_covers(root, source) {
            push_unique_place(&mut relocated, target);
            return true;
        }
        true
    });
    for place in relocated {
        push_unique_place(roots, &place);
    }
}

fn raw_address_covers(root: &Place, address: &Place) -> bool {
    address_suffix(address, root).is_some()
}

pub(super) fn place_suffix_after_address_prefix(
    place: &Place,
    prefix: &Place,
) -> Option<Vec<PlaceProjection>> {
    address_suffix(place, prefix).map(<[_]>::to_vec)
}

pub(super) fn address_suffix<'a>(place: &'a Place, prefix: &Place) -> Option<&'a [PlaceProjection]> {
    if place.root != prefix.root {
        return None;
    }
    let mut place_index = 0;
    for prefix_projection in &prefix.projections {
        if storage_offset_is_zero(prefix_projection) {
            continue;
        }
        while matches!(
            place.projections.get(place_index),
            Some(projection) if storage_offset_is_zero(projection)
        ) {
            place_index += 1;
        }
        if matches!(
            prefix_projection,
            PlaceProjection::StorageOffset(super::model::ResourceOffset::Unknown)
        ) {
            if matches!(
                place.projections.get(place_index),
                Some(PlaceProjection::StorageOffset(_))
            ) {
                place_index += 1;
            }
            continue;
        }
        if matches!(
            prefix_projection,
            PlaceProjection::StorageOffset(
                super::model::ResourceOffset::Symbolic { .. }
                    | super::model::ResourceOffset::ScaledSymbolic { .. }
            )
        ) && !matches!(
            place.projections.get(place_index),
            Some(PlaceProjection::StorageOffset(_))
        ) {
            continue;
        }
        let place_projection = place.projections.get(place_index)?;
        if !address_projection_matches(place_projection, prefix_projection) {
            return None;
        }
        place_index += 1;
    }
    while matches!(
        place.projections.get(place_index),
        Some(projection) if storage_offset_is_zero(projection)
    ) {
        place_index += 1;
    }
    Some(&place.projections[place_index..])
}

fn place_suffix_after_external_storage_root(
    place: &Place,
    root: &Place,
) -> Option<Vec<PlaceProjection>> {
    if place.root != root.root {
        return None;
    }
    let mut place_index = 0;
    for root_projection in &root.projections {
        if storage_offset_is_zero(root_projection) {
            continue;
        }
        while matches!(
            place.projections.get(place_index),
            Some(projection) if storage_offset_is_zero(projection)
        ) {
            place_index += 1;
        }
        if matches!(root_projection, PlaceProjection::Deref)
            && matches!(
                place.projections.get(place_index),
                Some(
                    PlaceProjection::Field { .. }
                        | PlaceProjection::TupleField { .. }
                        | PlaceProjection::EnumPayload { .. }
                        | PlaceProjection::StorageOffset(_)
                )
            )
        {
            continue;
        }
        let place_projection = place.projections.get(place_index)?;
        if !address_projection_matches(place_projection, root_projection) {
            return None;
        }
        place_index += 1;
    }
    while matches!(
        place.projections.get(place_index),
        Some(projection) if storage_offset_is_zero(projection)
    ) {
        place_index += 1;
    }
    Some(place.projections[place_index..].to_vec())
}

fn storage_offset_is_zero(projection: &PlaceProjection) -> bool {
    matches!(
        projection,
        PlaceProjection::StorageOffset(super::model::ResourceOffset::Known(0))
    )
}

fn address_projection_matches(place: &PlaceProjection, prefix: &PlaceProjection) -> bool {
    match (place, prefix) {
        (PlaceProjection::StorageOffset(left), PlaceProjection::StorageOffset(right)) => {
            resource_offsets_may_overlap(left, right)
        }
        _ => place == prefix,
    }
}

fn resource_offsets_may_overlap(
    left: &super::model::ResourceOffset,
    right: &super::model::ResourceOffset,
) -> bool {
    match (left, right) {
        (super::model::ResourceOffset::Known(left), super::model::ResourceOffset::Known(right)) => {
            left == right
        }
        (super::model::ResourceOffset::Unknown, _)
        | (_, super::model::ResourceOffset::Unknown)
        | (super::model::ResourceOffset::Symbolic { .. }, _)
        | (_, super::model::ResourceOffset::Symbolic { .. })
        | (super::model::ResourceOffset::ScaledSymbolic { .. }, _)
        | (_, super::model::ResourceOffset::ScaledSymbolic { .. })
        | (super::model::ResourceOffset::Offset { .. }, _)
        | (_, super::model::ResourceOffset::Offset { .. })
        | (super::model::ResourceOffset::ScaledOffset { .. }, _)
        | (_, super::model::ResourceOffset::ScaledOffset { .. }) => true,
    }
}

fn merge_cell_states(left: CellState, right: CellState) -> CellState {
    if left == right {
        return left;
    }
    match (left, right) {
        (CellState::Initialized(left_ty), CellState::Initialized(right_ty))
            if left_ty == right_ty =>
        {
            CellState::Initialized(left_ty)
        }
        (CellState::Uninit, CellState::Uninit) => CellState::Uninit,
        (CellState::Moved, CellState::Moved) => CellState::Moved,
        (CellState::Dropped, CellState::Dropped) => CellState::Dropped,
        _ => CellState::MaybeMoved,
    }
}
