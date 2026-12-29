extern crate alloc;

mod loop_storage;
mod merge;
pub(super) use merge::common_facts;

use alloc::vec::Vec;

use crate::types::TypeId;

use super::initialized_alias_difference::I32DifferenceFacts;
use super::initialized_alias_groups as address_groups;
use super::initialized_alias_host_size::HostSizeFacts;
use super::initialized_alias_offset::I32OffsetFacts;
use super::initialized_alias_origin::RawValueOrigins;
use super::initialized_alias_rank::{owner_alias_place_has_raw_projection, owner_cell_alias_rank};
use super::initialized_alias_relation::I32RelationFacts;
use super::initialized_alias_scalar::I32AliasFacts;
use super::initialized_alias_scalar_copy::ScalarFactCopies;
use super::initialized_alias_scale::I32ScaleFacts;
use super::initialized_alias_type_size::I32TypeSizeFacts;
use super::initialized_alias_utils::push_unique_projected_alias;
use super::model::{Place, PlaceProjection, PlaceRoot, ResourceOffset};
use super::owner_leaf_transfer::LeafTransfer;
use super::place_utils::{
    place_suffix_after_prefix, place_with_suffix, push_unique_place, replace_place_prefix,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProjectedRawCellAddressAlias {
    pub(super) left_projection: Vec<super::model::PlaceProjection>,
    pub(super) left_ty: TypeId,
    pub(super) right_projection: Vec<super::model::PlaceProjection>,
    pub(super) right_ty: TypeId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct RawCellAddressAliases {
    groups: Vec<Vec<Place>>,
    // 分岐によって参照先が異なる場合に、解放や無効化の対象を保持する。
    possible_groups: Option<Vec<Vec<Place>>>,
    marked: Vec<Place>,
    raw_view_origins: RawValueOrigins,
    nonzero_read_origins: RawValueOrigins,
    scalar_origins: RawValueOrigins,
    pub(super) i32_facts: I32AliasFacts,
    pub(super) i32_differences: I32DifferenceFacts,
    pub(super) i32_relations: I32RelationFacts,
    pub(super) i32_scales: I32ScaleFacts,
    pub(super) i32_offsets: I32OffsetFacts,
    pub(super) i32_type_sizes: I32TypeSizeFacts,
    pub(super) host_size_facts: HostSizeFacts,
}

impl RawCellAddressAliases {
    pub(super) fn mark(&mut self, place: &Place) {
        self.clear(place);
        push_unique_place(&mut self.marked, place);
        self.union_group(core::slice::from_ref(place));
    }

    pub(super) fn ensure_marked(&mut self, place: &Place) {
        push_unique_place(&mut self.marked, place);
        self.union_group(core::slice::from_ref(place));
    }

    /// Copies an existing raw-address alias group and scalar facts without treating ordinary
    /// i32 value copies as raw-address aliases.
    pub(super) fn copy_alias_if_tracked(&mut self, source: &Place, target: &Place) {
        self.copy_alias_if_tracked_with_mode(source, target, true);
    }

    /// 同じ値を別の場所へ移すとき、内部の各整数フィールドと供給元の対応も保持する。
    /// ポインタを介した参照先は値の一部に含めず、整数の由来から領域の別名を作らない。
    pub(super) fn copy_value_aliases(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        self.copy_alias_if_tracked(source, target);
        self.scalar_origins.copy_field_origins(source, target);
    }

    pub(super) fn copy_alias_if_tracked_preserving_target(
        &mut self,
        source: &Place,
        target: &Place,
    ) {
        self.copy_alias_if_tracked_with_mode(source, target, false);
    }

    /// Copies facts to a mutually exclusive enum payload without aliasing sibling payloads.
    pub(super) fn copy_exclusive_variant_facts(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        let source_has_owner_alias = self.contains_marked_alias(source);
        let (source_origin, fact_copies) = self.scalar_facts_for_copy(source, target);
        self.clear(target);
        if source_has_owner_alias {
            self.ensure_marked(target);
        }
        self.copy_scalar_facts_to_fresh_target(source, target, source_origin, fact_copies);
    }

    /// Copies stable scalar-value facts without creating a raw-address owner alias.
    pub(super) fn copy_scalar_facts_if_tracked(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        let (source_origin, fact_copies) = self.scalar_facts_for_copy(source, target);
        self.clear_scalar_metadata(target);
        self.copy_scalar_facts_to_fresh_target(source, target, source_origin, fact_copies);
    }

    /// Cleared target へ source の安定した scalar 事実を写す。
    ///
    /// 呼び出し側は target に残っている古い scalar metadata を事前に消しておく必要がある。
    /// i32 の 0-offset 代入のように、差分事実を追加した直後に同じ値の条件や定数も
    /// 併せて保持したい処理で、差分事実を消さずに scalar 事実だけを復元するために使う。
    pub(super) fn copy_scalar_facts_to_fresh_target(
        &mut self,
        source: &Place,
        target: &Place,
        source_origin: Place,
        fact_copies: ScalarFactCopies,
    ) {
        fact_copies.apply_to(self);
        self.scalar_origins.copy_stable_origin(source, target);
        self.scalar_origins
            .record_stable_origin(target, &source_origin);
    }

    pub(super) fn copy_scalar_origin_from_raw_view_if_stable(
        &mut self,
        source: &Place,
        target: &Place,
    ) {
        let origin = self.canonicalize_scalar(&self.raw_view_origins.origin_for(source));
        self.scalar_origins.record_stable_origin(target, &origin);
    }

    /// 代入元を順方向にたどる。合流後には各経路で一致した由来だけが残る。
    pub(super) fn stable_scalar_origin(&self, value: &Place) -> Place {
        self.scalar_origins.origin_for(value)
    }

    pub(super) fn preserve_scalar_result(&mut self, result: &Place, locals: &[Place]) {
        self.scalar_origins.preserve_scalar_result(result, locals);
    }

    /// 整数の由来だけを記録する。アドレスの別名集合や解放義務は生成しない。
    pub(super) fn record_scalar_projection(&mut self, value: &Place, origin: &Place) {
        self.scalar_origins.record_stable_origin(value, origin);
    }

    fn copy_alias_if_tracked_with_mode(
        &mut self,
        source: &Place,
        target: &Place,
        clear_target: bool,
    ) {
        if source == target {
            return;
        }
        let (source_origin, fact_copies) = self.scalar_facts_for_copy(source, target);
        self.copy_address_groups(source, target, clear_target);
        fact_copies.apply_to(self);
        self.scalar_origins.copy_stable_origin(source, target);
        self.scalar_origins
            .record_stable_origin(target, &source_origin);
    }

    fn copy_address_groups(&mut self, source: &Place, target: &Place, clear_target: bool) {
        let groups = address_groups::groups_with_replaced_prefix(&self.groups, source, target);
        let possible = self
            .possible_groups
            .as_ref()
            .map(|aliases| address_groups::groups_with_replaced_prefix(aliases, source, target));
        if clear_target {
            self.clear(target);
        }
        for group in groups {
            self.union_group(&group);
        }
        if let (Some(aliases), Some(groups)) = (&mut self.possible_groups, possible) {
            for group in groups {
                address_groups::union_group(aliases, &group);
            }
        }
        self.raw_view_origins.copy_stable_origin(source, target);
        self.raw_view_origins.copy_field_origins(source, target);
        self.nonzero_read_origins.copy_field_origins(source, target);
    }

    fn scalar_facts_for_copy(&self, source: &Place, target: &Place) -> (Place, ScalarFactCopies) {
        let aliases = self.scalar_aliases_for(source);
        let copies = self.scalar_fact_copies_for_aliases(source, target, &aliases);
        (Self::canonical_scalar(source, aliases), copies)
    }

    pub(super) fn scalar_fact_copies_for_aliases(
        &self,
        source: &Place,
        target: &Place,
        aliases: &[Place],
    ) -> ScalarFactCopies {
        let mut copies = ScalarFactCopies::default();
        copies.extend_from_aliases(self, source, target, aliases);
        copies
    }

    /// Records an explicit raw-address relation while preserving any already-tracked aliases and
    /// scalar facts reachable from the source.
    pub(super) fn copy_explicit_raw_address_alias(&mut self, source: &Place, target: &Place) {
        if source == target {
            self.mark(target);
            return;
        }
        self.copy_alias_if_tracked(source, target);
        self.link_raw_addresses(source, target);
    }

    pub(super) fn copy_explicit_raw_address_alias_preserving_target(
        &mut self,
        source: &Place,
        target: &Place,
    ) {
        if source == target {
            self.mark(target);
            return;
        }
        self.copy_alias_if_tracked_preserving_target(source, target);
        self.link_raw_addresses(source, target);
    }

    /// 加減算で得た整数にアドレスとしての由来を付与する。
    /// 変位の射影は別名の追跡に用い、整数の値と大小関係は演算の結果を維持する。
    pub(super) fn attach_offset_view(&mut self, source: &Place, target: &Place) {
        if source == target {
            self.ensure_marked(target);
            return;
        }
        self.clear_raw_address_metadata(target);
        if source
            .projections
            .contains(&PlaceProjection::StorageOffset(ResourceOffset::Unknown))
        {
            // 未知の変位は書き込みや解放の影響を受ける候補を示す。
            // 同じ基底からの異なる減算を、同じ整数や同じセルとは断定できない。
            let mut candidates = self.possible_aliases_for(source);
            let origin = self.raw_view_origins.origin_for(source);
            if origin != *source {
                for alias in self.possible_aliases_for(&origin) {
                    push_unique_place(&mut candidates, &alias);
                }
            }
            push_unique_place(&mut candidates, target);
            self.groups.push(Vec::from([target.clone()]));
            let possible = self.possible_groups.get_or_insert_with(|| self.groups.clone());
            address_groups::union_group(possible, &candidates);
            return;
        }
        self.copy_address_groups(source, target, false);
        self.link_raw_addresses(source, target);
    }

    fn link_raw_addresses(&mut self, source: &Place, target: &Place) {
        let mut group = Vec::new();
        push_unique_place(&mut group, source);
        push_unique_place(&mut group, target);
        push_unique_place(&mut group, &self.raw_view_origins.origin_for(source));
        push_unique_place(&mut group, &self.raw_view_origins.origin_for(target));
        self.union_group(&group);
    }
    pub(super) fn record_raw_address_view_origin(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        self.clear_raw_address_metadata(target);
        self.raw_view_origins.record_view_origin(source, target);
    }

    pub(super) fn move_owner_aliases(&mut self, source: &Place, target: &Place) {
        self.transfer_owner_aliases(source, target, None);
    }

    /// 呼び出し結果への移動では、戻り値の整数の由来も移動前の実引数を参照する。
    /// 領域の別名を直ちに失効させ、整数の事実だけを要約の適用後に消去する。
    pub(super) fn move_returned_owner_aliases(
        &mut self,
        source: &Place,
        target: &Place,
        retired: &mut Vec<Place>,
    ) {
        self.transfer_owner_aliases(source, target, Some(retired));
    }

    fn transfer_owner_aliases(
        &mut self,
        source: &Place,
        target: &Place,
        retired: Option<&mut Vec<Place>>,
    ) {
        if source == target {
            push_unique_place(&mut self.marked, target);
            self.union_group(core::slice::from_ref(target));
            return;
        }
        // 移動後も、内包する値の供給元を読み出しの事前条件に対応付ける。
        // 移動元を現在の格納先の別名として登録すると、所有権の失効を取り消してしまう。
        let owner_origin = self.scalar_origins.origin_for(source);
        let moved_marks = self
            .marked
            .iter()
            .filter(|marked| owner_alias_place_has_raw_projection(marked, source))
            .filter_map(|marked| {
                replace_place_prefix(marked, source, target).map(|moved| (moved, marked.clone()))
            })
            .collect::<Vec<_>>();
        let mut moved = ScalarFactCopies::default();
        moved.extend_from(self, source, target);
        let groups = address_groups::owner_groups(&self.groups, source, target, None);
        let possible = self.possible_groups.as_ref().map(|aliases| {
            address_groups::owner_groups(aliases, source, target, Some(&self.groups))
        });
        self.clear(target);
        for group in groups {
            self.union_group(&group);
        }
        if let (Some(aliases), Some(groups)) = (&mut self.possible_groups, possible) {
            for group in groups {
                address_groups::union_group(aliases, &group);
            }
        }
        if let Some(retired) = retired {
            self.clear_raw_address_metadata(source);
            retired.push(source.clone());
        } else {
            self.clear(source);
        }
        push_unique_place(&mut self.marked, target);
        self.union_group(core::slice::from_ref(target));
        for (moved, origin) in moved_marks {
            push_unique_place(&mut self.marked, &moved);
            self.union_group(core::slice::from_ref(&moved));
            self.raw_view_origins.record_stable_origin(&moved, &origin);
        }
        moved.apply_to(self);
        self.scalar_origins.record_stable_origin(target, &owner_origin);
    }

    pub(super) fn can_transfer_leaves(&self, batch: &LeafTransfer<'_>) -> bool {
        self.groups
            .iter()
            .chain(self.possible_groups.iter().flatten())
            .all(|group| batch.supports_group(group))
            && self.marked.iter().all(|mark| batch.supports_mark(mark))
    }

    pub(super) fn clear_transferred_leaves(&mut self, batch: &LeafTransfer<'_>) {
        let retain = |group: &Vec<Place>| !group.iter().any(|place| batch.covers(place));
        self.groups.retain(retain);
        if let Some(groups) = &mut self.possible_groups {
            groups.retain(retain);
        }
        self.marked.retain(|mark| !batch.covers(mark));
    }

    // 数値の関係は別の要素にも依存するので、削除と複製の順序を保持する。
    pub(super) fn transfer_cleared_leaf(&mut self, source: &Place, target: &Place) {
        let mut moved = ScalarFactCopies::default();
        moved.extend_from(self, source, target);
        for place in [target, source] {
            self.raw_view_origins.clear_prefix(place);
            self.clear_scalar_metadata(place);
        }
        self.marked.push(target.clone());
        self.groups.push(Vec::from([target.clone()]));
        if let Some(groups) = &mut self.possible_groups {
            groups.push(Vec::from([target.clone()]));
        }
        moved.apply_to(self);
    }

    pub(super) fn canonicalize(&self, place: &Place) -> Place {
        if let Some(canonical) = self.canonicalize_group_member(place) {
            return canonical;
        }
        let origin = self.raw_view_origins.origin_for(place);
        if origin != *place {
            if let Some(canonical) = self.canonicalize_group_member(&origin) {
                return canonical;
            }
            return origin;
        }
        place.clone()
    }

    pub(super) fn canonicalize_owner_cell_address(&self, place: &Place) -> Place {
        self.aliases_for(place)
            .into_iter()
            .min_by_key(owner_cell_alias_rank)
            .unwrap_or_else(|| place.clone())
    }

    pub(super) fn prefer_canonical(&mut self, place: &Place) {
        for group in &mut self.groups {
            let Some(index) = group.iter().position(|alias| alias == place) else {
                continue;
            };
            if index != 0 {
                let alias = group.remove(index);
                group.insert(0, alias);
            }
        }
    }

    pub(super) fn contains_exact(&self, place: &Place) -> bool {
        self.groups
            .iter()
            .any(|group| group.iter().any(|alias| alias == place))
    }

    /// 単独の集合は、自身の接尾辞を同じ位置に戻すだけである。
    /// 異なる位置を列挙し得る起点だけを集め、複数の照合に使う。
    pub(super) fn aliased_roots(&self) -> alloc::collections::BTreeSet<&PlaceRoot> {
        self.groups
            .iter()
            .filter(|group| group.len() > 1)
            .flatten()
            .map(|place| &place.root)
            .collect()
    }

    pub(super) fn has_alias_at_root(&self, place: &Place) -> bool {
        self.groups
            .iter()
            .any(|group| group.len() > 1 && group.iter().any(|alias| alias.root == place.root))
    }

    pub(super) fn has_nontrivial_raw_address_alias_group(&self) -> bool {
        self.groups.iter().any(|group| group.len() > 1)
    }

    pub(super) fn value_is_known_raw_address(&self, place: &Place) -> bool {
        self.known_raw_address(place, || self.cell_aliases_for(place))
    }

    /// 格納先の別名を列挙する処理では、格納値の判定にも同じ列を用いる。
    pub(super) fn cell_aliases_with_value_kind(&self, place: &Place) -> (Vec<Place>, bool) {
        let aliases = self.cell_aliases_for(place);
        let holds_raw_address = self.known_raw_address(place, || aliases.as_slice());
        (aliases, holds_raw_address)
    }

    fn known_raw_address<A: AsRef<[Place]>>(
        &self,
        place: &Place,
        cell_aliases: impl FnOnce() -> A,
    ) -> bool {
        if self.contains_exact(place) {
            return true;
        }
        if place
            .projections
            .contains(&super::model::PlaceProjection::Deref)
        {
            // 同じ格納先を指すポインタが複数あっても、そこに格納した値が
            // ポインタかどうかは、値自体の別名から判定する。
            return cell_aliases().as_ref().iter().any(|alias| self.contains_exact(alias));
        }
        self.aliases_for(place).len() > 1
    }

    pub(super) fn contains_marked_alias(&self, place: &Place) -> bool {
        self.aliases_for(place)
            .iter()
            .any(|alias| self.marked.iter().any(|marked| marked == alias))
    }

    pub(super) fn aliases_for(&self, place: &Place) -> Vec<Place> {
        address_groups::aliases_for(&self.groups, place)
    }

    /// 格納場所の別名は、最後の間接参照に使うアドレスから求める。
    /// 読み出した値が元の値と同じアドレスを表しても、移動元の初期化は保証されない。
    pub(super) fn cell_address_and_suffix(cell: &Place) -> Option<(Place, &[PlaceProjection])> {
        let index = cell.projections.iter().rposition(|p| {
            matches!(p, PlaceProjection::Deref)
        })?;
        let mut address = cell.clone();
        address.projections.truncate(index);
        Some((address, &cell.projections[index..]))
    }

    /// セルに格納した値の別名で置換すると、借用した構造体のフィールドまで
    /// 再初期化したと判定し、その要素ごとの初期化情報を失う。
    pub(super) fn canonicalize_cell(&self, cell: &Place) -> Place {
        let Some((address, suffix)) = Self::cell_address_and_suffix(cell) else {
            return cell.clone();
        };
        let base = self.canonicalize(&address);
        let cell = place_with_suffix(&base, suffix, cell.ty);
        super::cell_state_raw_access::normalize_cell_address(cell)
    }

    /// 0 を返す経路があり得るため、無条件の別名集合には追加しない。
    pub(super) fn remember_nonzero_read(&mut self, source: &Place, target: &Place) {
        let origin = self.canonicalize(source);
        self.nonzero_read_origins.record_stable_origin(target, &origin);
    }

    /// 変位を加算する前の基底が 0 でない経路で、借用元の同じ位置を照合する。
    pub(super) fn resolve_nonzero_read(&self, cell: Place) -> Place {
        for (base, source) in self.nonzero_read_origins.origin_pairs() {
            let Some(suffix) = cell.suffix_after(base) else {
                continue;
            };
            let [offsets @ .., PlaceProjection::Deref] = suffix else {
                continue;
            };
            // 正負いずれの比較結果も、基底が 0 であるという仮定を否定する。
            if offsets.iter().all(|p| matches!(p, PlaceProjection::StorageOffset(_)))
                && self.i32_condition_truth(base, super::model::I32ValueCondition::EqZero) == Some(false)
                && self.possible_aliases_for(base).contains(source)
            {
                return place_with_suffix(source, suffix, cell.ty);
            }
        }
        cell
    }

    pub(super) fn cell_aliases_for(&self, cell: &Place) -> Vec<Place> {
        let Some((address, suffix)) = Self::cell_address_and_suffix(cell) else {
            return Vec::new();
        };
        let mut aliases = self.aliases_for(&address);
        for alias in &mut aliases {
            alias.projections.extend_from_slice(suffix);
        }
        aliases
    }

    pub(super) fn possible_aliases_for(&self, place: &Place) -> Vec<Place> {
        address_groups::aliases_for(self.possible_groups.as_ref().unwrap_or(&self.groups), place)
    }

    /// 一部の経路だけで同じ格納先を指し得るアドレスを返す。
    pub(super) fn conditional_aliases_for(&self, place: &Place) -> Vec<Place> {
        let Some(groups) = &self.possible_groups else {
            return Vec::new();
        };
        let mut possible = address_groups::aliases_for(groups, place);
        let certain = self.aliases_for(place);
        possible.retain(|candidate| !certain.contains(candidate));
        possible
    }

    pub(super) fn raw_address_aliases_for_value(&self, place: &Place) -> Vec<Place> {
        let mut out = self.aliases_for(place);
        for origin in self.raw_view_origins.origins_for(place) {
            if origin == *place {
                continue;
            }
            push_unique_place(&mut out, &origin);
            address_groups::extend_aliases(&mut out, &self.groups, &origin);
        }
        out
    }

    pub(super) fn tracked_places(&self) -> Vec<Place> {
        let mut out = Vec::new();
        for group in &self.groups {
            for place in group {
                push_unique_place(&mut out, place);
            }
        }
        for place in &self.marked {
            push_unique_place(&mut out, place);
        }
        out
    }

    pub(super) fn prefix_aliases_for(&self, place: &Place) -> Vec<Place> {
        let mut out = Vec::new();
        for group in &self.groups {
            for group_place in group {
                let Some(suffix) = place.suffix_after(group_place) else {
                    continue;
                };
                for alias in group {
                    push_unique_place(&mut out, &place_with_suffix(alias, suffix, place.ty));
                }
            }
        }
        out
    }

    /// 呼び出しの結果が複数の引数に由来し得る場合、解放の影響を調べる候補だけを
    /// 記録する。ある一経路で得た値や初期化の証明は呼び出し元に伝えない。
    pub(super) fn copy_possible_return_aliases(&mut self, mappings: &[(&Place, &Place)]) {
        let groups = self.possible_groups.as_ref().unwrap_or(&self.groups);
        let mut candidates = Vec::new();
        for (source, target) in mappings {
            candidates.extend(address_groups::groups_with_replaced_prefix(
                groups, source, target,
            ));
        }
        for (_, target) in mappings {
            self.clear(target);
        }
        if !candidates.is_empty() {
            let possible = self
                .possible_groups
                .get_or_insert_with(|| self.groups.clone());
            for group in candidates {
                address_groups::union_group(possible, &group);
            }
        }
    }

    /// 各経路で成立する対応と、一部の経路でだけ成立する対応を区別する。
    pub(super) fn projected_return_aliases_between(
        &self,
        left_base: &Place,
        right_base: &Place,
    ) -> Vec<(ProjectedRawCellAddressAlias, bool)> {
        let definite = self.projected_aliases_between(left_base, right_base);
        let Some(groups) = &self.possible_groups else {
            return definite.into_iter().map(|alias| (alias, false)).collect();
        };
        Self::projections_in_groups(groups, left_base, right_base)
            .into_iter()
            .map(|alias| {
                let conditional = !definite.contains(&alias);
                (alias, conditional)
            })
            .collect()
    }

    pub(super) fn projected_aliases_between(
        &self,
        left_base: &Place,
        right_base: &Place,
    ) -> Vec<ProjectedRawCellAddressAlias> {
        Self::projections_in_groups(&self.groups, left_base, right_base)
    }

    fn projections_in_groups(
        groups: &[Vec<Place>],
        left_base: &Place,
        right_base: &Place,
    ) -> Vec<ProjectedRawCellAddressAlias> {
        let mut out = Vec::new();
        for group in groups {
            let left_places = group
                .iter()
                .filter_map(|place| {
                    place_suffix_after_prefix(place, left_base).map(|suffix| (suffix, place.ty))
                })
                .collect::<Vec<_>>();
            if left_places.is_empty() {
                continue;
            }
            let right_places = group
                .iter()
                .filter_map(|place| {
                    place_suffix_after_prefix(place, right_base).map(|suffix| (suffix, place.ty))
                })
                .collect::<Vec<_>>();
            for (left_projection, left_ty) in &left_places {
                for (right_projection, right_ty) in &right_places {
                    push_unique_projected_alias(
                        &mut out,
                        ProjectedRawCellAddressAlias {
                            left_projection: left_projection.clone(),
                            left_ty: *left_ty,
                            right_projection: right_projection.clone(),
                            right_ty: *right_ty,
                        },
                    );
                }
            }
        }
        out
    }

    pub(super) fn clear(&mut self, place: &Place) {
        self.clear_raw_address_metadata(place);
        self.clear_scalar_metadata(place);
    }

    /// 解放した領域に格納されていたアドレスは、以後の参照先の候補から外す。
    /// 同じ値を格納した別の領域と、元のアドレスを持つ変数は保持する。
    pub(super) fn forget_released_cells(&mut self, address: &Place) {
        use super::cell_state::address_suffix;

        let bases = self.aliases_for(address);
        let mut cells = Vec::new();
        for place in self.groups.iter().flatten()
            .chain(self.possible_groups.iter().flatten().flatten())
            .chain(&self.marked)
            .chain(self.raw_view_origins.origin_pairs().flat_map(|(place, origin)| [place, origin]))
        {
            if bases.iter().any(|base| {
                address_suffix(place, base).is_some_and(|suffix| {
                    suffix.iter().any(|p| matches!(p, PlaceProjection::Deref))
                })
            }) {
                push_unique_place(&mut cells, place);
            }
        }
        for cell in cells {
            self.clear(&cell);
        }
    }

    pub(super) fn clear_raw_address_facts(&mut self, place: &Place) {
        self.clear_raw_address_metadata(place);
    }

    pub(super) fn clear_scalar_facts(&mut self, place: &Place) {
        self.clear_scalar_metadata(place);
    }

    pub(super) fn can_prove_i32_value_condition(&self) -> bool {
        self.i32_facts.has_condition_sources()
            || self.i32_relations.has_facts()
            || self.i32_scales.has_facts()
            || self.i32_offsets.has_i32_constant_endpoint()
    }

    pub(super) fn i32_value_condition_candidate_places(&self) -> Vec<Place> {
        let mut out = Vec::new();
        for place in self.i32_facts.condition_candidate_places() {
            push_unique_place(&mut out, &place);
        }
        for place in self.i32_relations.condition_candidate_places() {
            push_unique_place(&mut out, &place);
        }
        for place in self.i32_offsets.condition_candidate_places() {
            push_unique_place(&mut out, &place);
        }
        for place in self.i32_scales.condition_candidate_places() {
            push_unique_place(&mut out, &place);
        }
        out
    }

    /// 相手側の経路が少なくとも一つ存在する別名集合から、照会側の射影を列挙する。
    /// 同じ射影は由来の対応にも現れ得るため、呼び出し側で複数の仮引数にわたり集約する。
    pub(super) fn scalar_alias_candidate_suffixes<'a>(
        &'a self,
        source_prefix: &'a Place,
        target_prefix: &'a Place,
    ) -> impl Iterator<Item = &'a [PlaceProjection]> + 'a {
        let aliases = self.groups.iter()
            .filter(move |group| group.iter().any(|place| place.suffix_after(target_prefix).is_some()))
            .flatten()
            .filter_map(move |place| place.suffix_after(source_prefix));
        let origins = self.scalar_origins.origin_pairs()
            .flat_map(|(place, origin)| [(place, origin), (origin, place)])
            .filter(move |(_, target)| target.suffix_after(target_prefix).is_some())
            .filter_map(move |(source, _)| source.suffix_after(source_prefix));
        aliases.chain(origins)
    }

    pub(super) fn can_prove_i32_value_condition_for_value_with_context(
        &self,
        place: &Place,
        context: &mut super::initialized_alias_i32_condition_context::I32ConditionQueryContext,
    ) -> bool {
        if matches!(place.root, super::model::PlaceRoot::I32Constant(_)) {
            return true;
        }
        let aliases = self.scalar_aliases_for_value_with_context(place, context);
        self.i32_facts.has_condition_sources_for_aliases(&aliases)
            || self.i32_relations.has_relation_touching_aliases(&aliases)
            || self.i32_scales.has_scaled_source_for_aliases(&aliases)
            || self.i32_offsets.has_offset_for_aliases(&aliases)
    }

    fn clear_scalar_metadata(&mut self, place: &Place) {
        self.scalar_origins.clear_prefix(place);
        self.i32_facts.clear_prefix(place);
        self.i32_differences.clear_prefix(place);
        self.i32_relations.clear_prefix(place);
        self.i32_scales.clear_prefix(place);
        self.i32_offsets.clear_prefix(place);
        self.i32_type_sizes.clear_prefix(place);
        self.host_size_facts.clear_prefix(place);
    }

    pub(super) fn clear_raw_address_metadata(&mut self, place: &Place) {
        address_groups::clear(&mut self.groups, place);
        if let Some(possible) = &mut self.possible_groups {
            address_groups::clear(possible, place);
        }
        self.marked
            .retain(|existing| existing.suffix_after(place).is_none());
        self.raw_view_origins.clear_prefix(place);
        self.nonzero_read_origins.clear_prefix(place);
    }

    /// 列挙型の値を返す経路では、同じバリアントを構築し得る経路に限って
    /// ペイロードの別名を照合する。タグが不明な経路は常に照合に含める。
    pub(super) fn merge_return_paths(
        paths: &[Self],
        output: &Place,
        variants: &[Option<&str>],
    ) -> Self {
        debug_assert_eq!(paths.len(), variants.len());
        let mut merged = Self::merge_initialized_paths(paths);
        if variants.iter().all(Option::is_none) {
            return merged;
        }
        let Some(possible) = &merged.possible_groups else {
            return merged;
        };
        for group in possible {
            for place in group {
                let Some(suffix) = place.suffix_after(output) else {
                    continue;
                };
                let Some(super::model::PlaceProjection::EnumPayload { variant }) = suffix.first()
                else {
                    continue;
                };
                let mut matching = paths.iter().zip(variants).filter_map(|(path, tag)| {
                    tag.is_none_or(|tag| super::variant_name::variant_names_match(tag, variant))
                        .then_some(path)
                });
                let Some(first) = matching.next() else {
                    continue;
                };
                // 射影が完全に一致する場合は各経路の元の型を維持する。
                // 通常の参照先検索は読み出し側の型に揃えるため、同型でも異なる
                // TypeId を持つ仮引数と戻り値の組を区別できなくなる。
                let members = |path: &Self| {
                    path.groups.iter().find(|g| g.contains(place)).cloned()
                        .unwrap_or_else(|| path.aliases_for(place))
                };
                let mut common = members(first);
                for path in matching {
                    let aliases = members(path);
                    common.retain(|candidate| aliases.contains(candidate));
                }
                if common.len() > 1 {
                    address_groups::union_group(&mut merged.groups, &common);
                }
            }
        }
        merged
    }

    pub(super) fn merge_initialized_paths(paths: &[Self]) -> Self {
        let path_refs = paths.iter().collect::<Vec<_>>();
        Self::merge_initialized_path_refs(&path_refs)
    }

    pub(super) fn merge_paths(paths: &[RawCellAddressAliases]) -> Self {
        let path_refs = paths.iter().collect::<Vec<_>>();
        Self::merge_path_refs(&path_refs)
    }

    pub(super) fn merge_path_refs(paths: &[&RawCellAddressAliases]) -> Self {
        let mut out = RawCellAddressAliases::default();
        if !out.merge_singletons(paths) {
            out.merge_address_groups(paths);
        }
        out.raw_view_origins =
            RawValueOrigins::merge_paths(paths.iter().map(|path| &path.raw_view_origins));
        out.nonzero_read_origins =
            RawValueOrigins::merge_paths(paths.iter().map(|path| &path.nonzero_read_origins));
        out.scalar_origins =
            RawValueOrigins::merge_paths(paths.iter().map(|path| &path.scalar_origins));
        out.i32_facts = I32AliasFacts::merge_paths(paths.iter().map(|path| &path.i32_facts));
        out.i32_differences =
            I32DifferenceFacts::merge_paths(paths.iter().map(|path| &path.i32_differences));
        out.i32_relations =
            I32RelationFacts::merge_paths(paths.iter().map(|path| &path.i32_relations));
        out.i32_scales = I32ScaleFacts::merge_paths(paths.iter().map(|path| &path.i32_scales));
        out.i32_offsets = I32OffsetFacts::merge_paths(paths.iter().map(|path| &path.i32_offsets));
        out.i32_type_sizes =
            I32TypeSizeFacts::merge_paths(paths.iter().map(|path| &path.i32_type_sizes));
        out.host_size_facts =
            HostSizeFacts::merge_paths(paths.iter().map(|path| &path.host_size_facts));
        out
    }

    /// 初期化の証明には全経路に共通する別名を使う。解放され得る引数の列挙には、
    /// 一つの経路だけで成立する別名や、生のアドレスから作った参照の由来も必要になる。
    pub(super) fn merge_initialized_path_refs(paths: &[&Self]) -> Self {
        let mut out = Self::merge_path_refs(paths);
        if paths.len() < 2 {
            return out;
        }
        let common = address_groups::common_groups(&out.groups, paths);
        if common != out.groups {
            if out.possible_groups.is_none() {
                out.possible_groups = Some(core::mem::take(&mut out.groups));
            }
            out.groups = common;
        }
        for path in paths {
            for (place, origin) in path.raw_view_origins.origin_pairs() {
                if out.raw_view_origins.origin_for(place) != *origin {
                    let possible = out
                        .possible_groups
                        .get_or_insert_with(|| out.groups.clone());
                    address_groups::union_group(possible, &[origin.clone(), place.clone()]);
                }
            }
        }
        out
    }

    /// 通常の分岐では、参照元も含めて各経路のアドレス情報を比較する。
    pub(super) fn raw_address_identity_equal(&self, other: &Self) -> bool {
        self.raw_address_groups_equal(other)
            && self.raw_view_origins == other.raw_view_origins
            && self.nonzero_read_origins == other.nonzero_read_origins
    }

    /// ループの出口では、別名の組と追跡対象が一致すれば参照元の共通部分を使える。
    pub(super) fn raw_address_groups_equal(&self, other: &Self) -> bool {
        self.groups == other.groups
            && self.marked == other.marked
            && self.possible_groups == other.possible_groups
    }

    fn canonicalize_group_member(&self, place: &Place) -> Option<Place> {
        // 構造体自身とフィールドが別々の組に属する場合は、最長の接頭辞を使う。
        // 例えば p とその複製の組が、p.raw と取り出した値の対応を隠すことを防ぐ。
        let mut best = None;
        let mut prefix_len = 0;
        for group in &self.groups {
            for alias in group {
                let len = alias.projections.len();
                if alias.root != place.root
                    || (best.is_some() && len <= prefix_len)
                    || !place.projections.starts_with(&alias.projections)
                {
                    continue;
                }
                if len == place.projections.len() {
                    return Some(place_with_suffix(&group[0], &[], place.ty));
                }
                best = Some(&group[0]);
                prefix_len = len;
            }
        }
        best.map(|base| place_with_suffix(base, &place.projections[prefix_len..], place.ty))
    }

    pub(super) fn scalar_aliases_for(&self, place: &Place) -> Vec<Place> {
        let origins = &self.scalar_origins;
        let sources = origins
            .origins_for(place)
            .into_iter()
            .filter(|origin| origin != place)
            .flat_map(|origin| {
                let reverse = origins.places_with_origin(&origin);
                core::iter::once(origin).chain(reverse)
            })
            .chain(origins.places_with_origin(place));
        address_groups::aliases_with_origins(&self.groups, place, sources)
    }

    fn union_group(&mut self, group: &[Place]) {
        address_groups::union_group(&mut self.groups, group);
        if let Some(possible) = &mut self.possible_groups {
            address_groups::union_group(possible, group);
        }
    }
}
