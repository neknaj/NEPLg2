//! Name and import resolution support.
//!
//! `ImportResolution` is used by the main typecheck pipeline to enforce
//! `#import` visibility on the current flat loader representation.  The
//! Source span based DefId is shared with HIR, while ModuleGraph/export table
//! APIs below remain host-side utilities for module-scope export resolution and
//! the NEPLg3 split pipeline.

extern crate alloc;

use alloc::collections::btree_map::Entry;
use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::string::ToString;
#[cfg(test)]
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{Directive, ImportClause};
use crate::source_map::SourceMap;

#[cfg(not(target_os = "none"))]
mod module_exports;
#[cfg(not(target_os = "none"))]
pub use module_exports::*;

type QualifiedImportVisibilityMap = BTreeMap<u32, UnqualifiedImportVisibility>;
pub type QualifiedImportTargets = BTreeMap<u32, BTreeMap<String, QualifiedImportVisibilityMap>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnqualifiedImportVisibility {
    Hidden,
    All,
    Selected(BTreeMap<String, String>),
}

pub(crate) type ImportedTypeNames = BTreeMap<u32, BTreeMap<String, Option<String>>>;

/// 複数のモジュールで同じ綴りを使う型だけ、定義元ごとに異なる名前で登録する。
#[derive(Default)]
pub(crate) struct LocalTypeNames(BTreeMap<String, Vec<(u32, String)>>);

impl LocalTypeNames {
    pub(crate) fn register(
        &mut self,
        name: String,
        files: impl IntoIterator<Item = u32>,
        imports: &ImportResolution,
    ) {
        let mut keys = Vec::<(u32, String)>::new();
        for file in files {
            if !keys.iter().any(|(other, _)| imports.same_module(*other, file)) {
                let key = alloc::format!("{name}$m{}", keys.len());
                keys.push((file, key));
            }
        }
        if keys.len() > 1 {
            self.0.insert(name, keys);
        }
    }

    pub(crate) fn get(&self, imports: &ImportResolution, file: u32, name: &str) -> Option<&String> {
        self.0.get(name)?.iter()
            .find(|(owner, _)| imports.same_module(*owner, file))
            .map(|(_, key)| key)
    }
}

pub type UnqualifiedImportVisibilityMap = BTreeMap<u32, BTreeMap<u32, UnqualifiedImportVisibility>>;

/// 参照元ファイルと記述された名前から、選択 import で異なる綴りを持つ宣言を引く。
type ImportAliases = BTreeMap<u32, BTreeMap<String, Vec<String>>>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportResolution {
    aliases: ImportAliases,
    qualified_targets: QualifiedImportTargets,
    unqualified_visibility: UnqualifiedImportVisibilityMap,
    merge_anchors: BTreeMap<u32, BTreeSet<u32>>,
}

impl ImportResolution {
    pub fn from_module(
        module: &crate::ast::Module,
        source_map: Option<&SourceMap>,
    ) -> ImportResolution {
        let Some(source_map) = source_map else {
            return Self::default();
        };
        let graph = ImportGraph::new(module, source_map);
        let (unqualified_visibility, merge_anchors) = unqualified_import_data(&graph);
        ImportResolution {
            aliases: unqualified_aliases(&unqualified_visibility),
            qualified_targets: qualified_import_targets(&graph),
            unqualified_visibility,
            merge_anchors,
        }
    }

    /// 同じ `@merge` の起点から到達できるファイルは宣言を共有する。
    /// 二つの起点が共通の部品を取り込んでも、起点同士の宣言は共有しない。
    pub fn same_module(&self, left: u32, right: u32) -> bool {
        left == right || matches!(
            (self.merge_anchors.get(&left), self.merge_anchors.get(&right)),
            (Some(a), Some(b)) if !a.is_disjoint(b)
        )
    }

    pub fn qualified_lookup_names(
        &self,
        source_file: u32,
        alias: &str,
        member: &str,
    ) -> Option<Vec<(u32, String)>> {
        let targets = self
            .qualified_targets
            .get(&source_file)
            .and_then(|aliases| aliases.get(alias))?;
        let mut out = Vec::new();
        for (target_file, visibility) in targets {
            match visibility {
                UnqualifiedImportVisibility::Hidden => {}
                UnqualifiedImportVisibility::All => {
                    out.push((*target_file, member.to_string()));
                }
                UnqualifiedImportVisibility::Selected(selected) => {
                    if let Some(target_name) = selected.get(member) {
                        out.push((*target_file, target_name.clone()));
                    }
                }
            }
        }
        Some(out)
    }

    /// 修飾名と選択 import の別名から、公開された型宣言の名前を引く。
    /// 宣言のないメンバーや非公開の型に同名の別モジュールの型を割り当てない。
    pub(crate) fn imported_type_names(
        &self,
        exported: &BTreeMap<u32, BTreeSet<&str>>,
        local_names: &LocalTypeNames,
    ) -> ImportedTypeNames {
        let key = |file: u32, name: &str| local_names.get(self, file, name).map(String::as_str);
        let mut by_file = ImportedTypeNames::new();
        let mut add = |file, alias: String, original: &str| {
            let names = by_file.entry(file).or_insert_with(BTreeMap::new);
            let previous = names.entry(alias).or_insert_with(|| Some(original.to_string()));
            if previous.as_deref() != Some(original) {
                *previous = None;
            }
        };
        for (&file, aliases) in &self.qualified_targets {
            for (namespace, targets) in aliases {
                for (target, visibility) in targets {
                    let Some(names) = exported.get(target) else {
                        continue;
                    };
                    match visibility {
                        UnqualifiedImportVisibility::Hidden => {}
                        UnqualifiedImportVisibility::All => {
                            for name in names {
                                add(file, alloc::format!("{namespace}::{name}"), key(*target, name).unwrap_or(name));
                            }
                        }
                        UnqualifiedImportVisibility::Selected(selected) => {
                            for (visible, original) in selected {
                                if names.contains(original.as_str()) {
                                    add(file, alloc::format!("{namespace}::{visible}"), key(*target, original).unwrap_or(original));
                                }
                            }
                        }
                    }
                }
            }
        }
        for (&file, targets) in &self.unqualified_visibility {
            for (target, visibility) in targets {
                if matches!(visibility, UnqualifiedImportVisibility::All) && !local_names.0.is_empty() {
                    if let Some(names) = exported.get(target) {
                        for name in names {
                            if let Some(canonical) = key(*target, name) {
                                add(file, name.to_string(), canonical);
                            }
                        }
                    }
                }
                let UnqualifiedImportVisibility::Selected(selected) = visibility else {
                    continue;
                };
                if let Some(names) = exported.get(target) {
                    for (visible, original) in selected {
                        if names.contains(original.as_str()) {
                            add(file, visible.clone(), key(*target, original).unwrap_or(original));
                        }
                    }
                }
            }
        }
        by_file
    }

    /// 名前を参照する前の候補の絞り込みに使う。選択 import や修飾名も対象に含める。
    /// インポート情報がない場合は個別の可視性検査に委ねる。
    pub(crate) fn may_import_from(&self, file: u32, owner: u32) -> bool {
        self.unqualified_visibility.get(&file).is_none_or(|targets| targets.contains_key(&owner))
            || self.qualified_targets.get(&file)
                .is_some_and(|aliases| aliases.values().any(|targets| targets.contains_key(&owner)))
    }

    pub fn has_qualified_targets(&self) -> bool {
        !self.qualified_targets.is_empty()
    }

    pub fn unqualified_lookup_names(&self, source_file: u32, name: &str) -> Vec<String> {
        self.iter_unqualified_lookup_names(source_file, name)
            .map(str::to_string)
            .collect()
    }

    /// 入力の名前を先頭に、参照元から見える別名の参照先をファイル番号順で返す。
    pub(crate) fn iter_unqualified_lookup_names<'a>(
        &'a self,
        source_file: u32,
        name: &'a str,
    ) -> impl Iterator<Item = &'a str> + Clone + 'a {
        let alternatives = self.aliases
            .get(&source_file)
            .and_then(|names| names.get(name))
            .map_or(&[][..], Vec::as_slice);
        core::iter::once(name).chain(alternatives.iter().map(String::as_str))
    }

    pub fn binding_is_visible_unqualified(
        &self,
        source_file: u32,
        name: &str,
        binding_file: u32,
        binding_name: &str,
    ) -> bool {
        if self.same_module(source_file, binding_file) {
            return binding_name == name;
        }
        let Some(imports) = self.unqualified_visibility.get(&source_file) else {
            return true;
        };
        let Some(visibility) = imports.get(&binding_file) else {
            return false;
        };
        match visibility {
            UnqualifiedImportVisibility::Hidden => false,
            UnqualifiedImportVisibility::All => binding_name == name,
            UnqualifiedImportVisibility::Selected(selected) => selected
                .get(name)
                .map(|source_name| source_name == binding_name)
                .unwrap_or(false),
        }
    }
}

fn normalized_label(label: &str) -> String {
    let label = label.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in label.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|&p| p != ".." && !p.ends_with(':')) => {
                parts.pop();
            }
            ".." if label.starts_with('/') || parts.first().is_some_and(|p| p.ends_with(':')) => {}
            other => parts.push(other),
        }
    }
    let mut result = parts.join("/");
    if label.starts_with('/') {
        result.insert(0, '/');
    }
    result
}

fn import_target_files(source_map: &SourceMap, source: u32, path: &str) -> BTreeSet<u32> {
    let source = crate::span::FileId(source);
    if let Some(targets) = source_map.resolved_import(source, path) {
        return targets.iter().map(|id| id.0).collect();
    }
    // ローダーを介さずに構築した SourceMap でも、相対パスは参照元の親から解決する。
    // 標準ライブラリのルートが不明な場合だけ、一意な末尾の一致を認める。
    let mut path = path.replace('\\', "/");
    let standard = !path.starts_with(['.', '/']);
    if path.starts_with('.') {
        let Some(base) = source_map.path(source) else {
            return BTreeSet::new();
        };
        let base = base.as_str().replace('\\', "/");
        if let Some((dir, _)) = base.rsplit_once('/') {
            path = alloc::format!("{dir}/{path}");
        }
    }
    let path = normalized_label(&path);
    let matches = |label: &str| {
        label == path
            || (standard && label.strip_suffix(&path).is_some_and(|dir| dir.ends_with('/')))
    };
    let mut candidates = source_map.iter_paths().filter_map(|(id, label)| {
        let normalized = normalized_label(label.as_str());
        let stem = normalized.strip_suffix(".nepl").or_else(|| normalized.strip_suffix(".n.md"));
        (matches(&normalized) || stem.is_some_and(matches)).then_some(id.0)
    });
    match (candidates.next(), candidates.next()) {
        (Some(id), None) => BTreeSet::from([id]),
        _ => BTreeSet::new(),
    }
}

fn import_clause_unqualified_visibility(clause: &ImportClause) -> UnqualifiedImportVisibility {
    match clause {
        ImportClause::DefaultAlias | ImportClause::Alias(_) => UnqualifiedImportVisibility::Hidden,
        ImportClause::Open | ImportClause::Merge => UnqualifiedImportVisibility::All,
        ImportClause::Selective(items) => {
            if items.iter().any(|item| item.glob) {
                return UnqualifiedImportVisibility::All;
            }
            let mut selected = BTreeMap::new();
            for item in items {
                selected.insert(
                    item.alias.clone().unwrap_or_else(|| item.name.clone()),
                    item.name.clone(),
                );
            }
            UnqualifiedImportVisibility::Selected(selected)
        }
    }
}

fn default_import_alias(path: &str) -> Option<String> {
    let file_name = path
        .rsplit(|ch| ch == '/' || ch == '\\')
        .next()
        .unwrap_or(path)
        .trim();
    if file_name.is_empty() {
        return None;
    }
    let stem = file_name
        .strip_suffix(".nepl")
        .or_else(|| file_name.strip_suffix(".n.md"))
        .unwrap_or(file_name);
    if stem.is_empty() {
        None
    } else {
        Some(stem.to_string())
    }
}

fn merge_import_visibility(
    current: &mut UnqualifiedImportVisibility,
    next: UnqualifiedImportVisibility,
) {
    use UnqualifiedImportVisibility::{All, Hidden, Selected};
    match (current, next) {
        (All, _) | (_, Hidden) => {}
        (Selected(current), Selected(next)) => current.extend(next),
        (slot, next) => *slot = next,
    }
}

fn insert_import_target(
    targets: &mut QualifiedImportVisibilityMap,
    target_file: u32,
    visibility: &UnqualifiedImportVisibility,
) {
    match targets.entry(target_file) {
        Entry::Occupied(mut entry) => merge_import_visibility(entry.get_mut(), visibility.clone()),
        Entry::Vacant(entry) => {
            entry.insert(visibility.clone());
        }
    }
}

fn insert_unqualified_import_visibility(
    out: &mut UnqualifiedImportVisibilityMap,
    source_file: u32,
    target_files: BTreeSet<u32>,
    visibility: UnqualifiedImportVisibility,
) {
    if target_files.is_empty() {
        return;
    }
    let source_visibility = out.entry(source_file).or_insert_with(BTreeMap::new);
    for target_file in target_files {
        insert_import_target(source_visibility, target_file, &visibility);
    }
}

fn compose_unqualified_import_visibility(
    outer: &UnqualifiedImportVisibility,
    inner: &UnqualifiedImportVisibility,
) -> UnqualifiedImportVisibility {
    match (outer, inner) {
        (UnqualifiedImportVisibility::Hidden, _) | (_, UnqualifiedImportVisibility::Hidden) => {
            UnqualifiedImportVisibility::Hidden
        }
        (UnqualifiedImportVisibility::All, next) => next.clone(),
        (UnqualifiedImportVisibility::Selected(selected), UnqualifiedImportVisibility::All) => {
            UnqualifiedImportVisibility::Selected(selected.clone())
        }
        (
            UnqualifiedImportVisibility::Selected(selected),
            UnqualifiedImportVisibility::Selected(inner_selected),
        ) => {
            let mut composed = BTreeMap::new();
            for (visible_name, middle_name) in selected {
                if let Some(target_name) = inner_selected.get(middle_name) {
                    composed.insert(visible_name.clone(), target_name.clone());
                }
            }
            if composed.is_empty() {
                UnqualifiedImportVisibility::Hidden
            } else {
                UnqualifiedImportVisibility::Selected(composed)
            }
        }
    }
}

/// 同じ段階の参照はすべて更新前の表から引く。公開範囲の計算では公開 import 同士を合成し、
/// 各ファイルの解決では確定した公開表だけを経由する。直接の非公開 import は他に伝播しない。
fn expand_unqualified_import_visibility(
    out: &mut UnqualifiedImportVisibilityMap,
    public_exports: Option<&UnqualifiedImportVisibilityMap>,
) {
    use UnqualifiedImportVisibility::{All, Hidden};

    let mut updates = Vec::new();
    loop {
        let exports = public_exports.unwrap_or(out);
        for (&source, targets) in out.iter() {
            let mut changes = BTreeMap::new();
            for (middle, outer) in targets {
                if *outer == Hidden {
                    continue;
                }
                let Some(reexports) = exports.get(middle) else {
                    continue;
                };
                for (&target, inner) in reexports {
                    if source == target || *inner == Hidden || targets.get(&target) == Some(&All) {
                        continue;
                    }
                    let composed = compose_unqualified_import_visibility(outer, inner);
                    if composed == Hidden {
                        continue;
                    }
                    // 同一の参照先に至る複数の別名は、経由するファイル番号順で統合する。
                    let current = changes
                        .entry(target)
                        .or_insert_with(|| targets.get(&target).cloned().unwrap_or(Hidden));
                    merge_import_visibility(current, composed);
                }
            }
            for (target, next) in changes {
                if targets.get(&target) != Some(&next) {
                    updates.push((source, target, next));
                }
            }
        }
        if updates.is_empty() {
            break;
        }
        for (source, target, next) in updates.drain(..) {
            out.entry(source).or_default().insert(target, next);
        }
    }
}

/// 修飾名と非修飾名の解決で、結合先と公開された再エクスポートの計算を共有する。
struct ImportGraph<'a> {
    source_map: &'a SourceMap,
    directives: Vec<&'a Directive>,
    merges: BTreeMap<u32, BTreeSet<u32>>,
    public_reexports: UnqualifiedImportVisibilityMap,
}

impl<'a> ImportGraph<'a> {
    fn new(module: &'a crate::ast::Module, source_map: &'a SourceMap) -> Self {
        let mut directives: Vec<&Directive> = module.directives.iter().collect();
        for item in &module.root.items {
            if let crate::ast::Stmt::Directive(d) = item {
                directives.push(d);
            }
        }
        let merges = build_merge_import_targets(&directives, source_map);
        let public_reexports = build_public_reexport_visibility(&directives, source_map, &merges);
        Self { source_map, directives, merges, public_reexports }
    }
}

fn unqualified_aliases(visibility: &UnqualifiedImportVisibilityMap) -> ImportAliases {
    let mut aliases = ImportAliases::new();
    for (&file, imports) in visibility {
        for target in imports.values() {
            let UnqualifiedImportVisibility::Selected(selected) = target else {
                continue;
            };
            for (name, original) in selected {
                if name != original {
                    let names = aliases.entry(file).or_default().entry(name.clone()).or_default();
                    if !names.contains(original) {
                        names.push(original.clone());
                    }
                }
            }
        }
    }
    aliases
}

pub fn build_unqualified_import_visibility(
    module: &crate::ast::Module,
    source_map: Option<&SourceMap>,
) -> UnqualifiedImportVisibilityMap {
    let Some(source_map) = source_map else {
        return BTreeMap::new();
    };
    unqualified_import_data(&ImportGraph::new(module, source_map)).0
}

fn unqualified_import_data(
    graph: &ImportGraph<'_>,
) -> (UnqualifiedImportVisibilityMap, BTreeMap<u32, BTreeSet<u32>>) {
    let source_map = graph.source_map;
    let mut out = BTreeMap::new();
    for (file_id, _) in source_map.iter_paths() {
        out.entry(file_id.0).or_insert_with(BTreeMap::new);
    }
    let root_file = source_map.iter_paths().next().map(|(file_id, _)| file_id.0);
    let mut root_has_no_prelude = false;
    let mut root_has_explicit_prelude = false;
    for &directive in &graph.directives {
        match directive {
            Directive::Import {
                path, clause, span, ..
            } => {
                insert_unqualified_import_visibility(
                    &mut out,
                    span.file_id.0,
                    expand_files_through_merge_imports(
                        import_target_files(source_map, span.file_id.0, path),
                        &graph.merges,
                    ),
                    import_clause_unqualified_visibility(clause),
                );
            }
            Directive::Include { path, span } => {
                insert_unqualified_import_visibility(
                    &mut out,
                    span.file_id.0,
                    expand_files_through_merge_imports(
                        import_target_files(source_map, span.file_id.0, path),
                        &graph.merges,
                    ),
                    UnqualifiedImportVisibility::All,
                );
            }
            Directive::Prelude { path, span } => {
                if Some(span.file_id.0) == root_file {
                    root_has_explicit_prelude = true;
                }
                insert_unqualified_import_visibility(
                    &mut out,
                    span.file_id.0,
                    expand_files_through_merge_imports(
                        import_target_files(source_map, span.file_id.0, path),
                        &graph.merges,
                    ),
                    UnqualifiedImportVisibility::All,
                );
            }
            Directive::NoPrelude { span } => {
                if Some(span.file_id.0) == root_file {
                    root_has_no_prelude = true;
                }
            }
            _ => {}
        }
    }
    if let Some(root_file) = root_file {
        if !root_has_no_prelude && !root_has_explicit_prelude {
            insert_unqualified_import_visibility(
                &mut out,
                root_file,
                expand_files_through_merge_imports(
                    import_target_files(source_map, root_file, "std/prelude_base"),
                    &graph.merges,
                ),
                UnqualifiedImportVisibility::All,
            );
        }
    }
    expand_unqualified_import_visibility(&mut out, Some(&graph.public_reexports));
    let mut anchors = BTreeMap::<u32, BTreeSet<u32>>::new();
    for &root in graph.merges.keys() {
        for file in expand_files_through_merge_imports(BTreeSet::from([root]), &graph.merges) {
            anchors.entry(file).or_default().insert(root);
        }
    }
    (out, anchors)
}

pub fn build_qualified_import_targets(
    module: &crate::ast::Module,
    source_map: Option<&SourceMap>,
) -> QualifiedImportTargets {
    let Some(source_map) = source_map else {
        return BTreeMap::new();
    };
    qualified_import_targets(&ImportGraph::new(module, source_map))
}

fn qualified_import_targets(graph: &ImportGraph<'_>) -> QualifiedImportTargets {
    let mut out: QualifiedImportTargets = BTreeMap::new();
    for &directive in &graph.directives {
        let Directive::Import {
            path, clause, span, ..
        } = directive
        else {
            continue;
        };
        let alias = match clause {
            ImportClause::DefaultAlias => default_import_alias(path),
            ImportClause::Alias(alias) => Some(alias.clone()),
            _ => None,
        };
        let Some(alias) = alias else {
            continue;
        };
        let target_files = expand_files_through_merge_imports(
            import_target_files(graph.source_map, span.file_id.0, path),
            &graph.merges,
        );
        if target_files.is_empty() {
            continue;
        }
        let aliases = out.entry(span.file_id.0).or_default();
        let targets = aliases.entry(alias).or_default();
        for target in target_files {
            insert_import_target(targets, target, &UnqualifiedImportVisibility::All);
            if let Some(reexports) = graph.public_reexports.get(&target) {
                for (&file, visibility) in reexports {
                    insert_import_target(targets, file, visibility);
                }
            }
        }
    }
    out
}

fn build_public_reexport_visibility(
    directives: &[&Directive],
    source_map: &SourceMap,
    merge_import_targets: &BTreeMap<u32, BTreeSet<u32>>,
) -> UnqualifiedImportVisibilityMap {
    let mut out = BTreeMap::new();
    for (file_id, _) in source_map.iter_paths() {
        out.entry(file_id.0).or_insert_with(BTreeMap::new);
    }
    for directive in directives {
        let Directive::Import {
            path,
            clause,
            span,
            vis,
            ..
        } = directive
        else {
            continue;
        };
        if *vis != crate::ast::Visibility::Pub {
            continue;
        }
        insert_unqualified_import_visibility(
            &mut out,
            span.file_id.0,
            expand_files_through_merge_imports(
                import_target_files(source_map, span.file_id.0, path),
                merge_import_targets,
            ),
            import_clause_unqualified_visibility(clause),
        );
    }
    expand_unqualified_import_visibility(&mut out, None);
    out
}

fn build_merge_import_targets(
    directives: &[&Directive],
    source_map: &SourceMap,
) -> BTreeMap<u32, BTreeSet<u32>> {
    let mut out: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for directive in directives {
        let Directive::Import {
            path, clause, span, ..
        } = directive
        else {
            continue;
        };
        if !matches!(clause, ImportClause::Merge) {
            continue;
        }
        let target_files = import_target_files(source_map, span.file_id.0, path);
        if target_files.is_empty() {
            continue;
        }
        out.entry(span.file_id.0).or_default().extend(target_files);
    }
    out
}

fn expand_files_through_merge_imports(
    target_files: BTreeSet<u32>,
    merge_import_targets: &BTreeMap<u32, BTreeSet<u32>>,
) -> BTreeSet<u32> {
    let mut expanded = target_files;
    let mut stack = expanded
        .iter()
        .filter_map(|id| merge_import_targets.get(id))
        .collect::<Vec<_>>();
    while let Some(merged_files) = stack.pop() {
        for &file in merged_files {
            if expanded.insert(file) {
                if let Some(children) = merge_import_targets.get(&file) {
                    stack.push(children);
                }
            }
        }
    }
    expanded
}

#[cfg(test)]
mod import_tests {
    use super::*;

    fn selected(names: &[(&str, &str)]) -> UnqualifiedImportVisibility {
        UnqualifiedImportVisibility::Selected(
            names
                .iter()
                .map(|&(visible, original)| (visible.into(), original.into()))
                .collect(),
        )
    }

    #[test]
    fn public_paths_compose_distinct_aliases_without_reexporting_private_imports() {
        use UnqualifiedImportVisibility::{All, Hidden};
        let mut public = BTreeMap::from([
            (1, BTreeMap::from([(2, All), (3, All)])),
            (2, BTreeMap::from([(4, selected(&[("left", "a")]))])),
            (3, BTreeMap::from([(4, selected(&[("right", "b")]))])),
            (4, BTreeMap::from([(5, selected(&[("a", "alpha"), ("b", "beta")]))])),
        ]);
        expand_unqualified_import_visibility(&mut public, None);
        assert_eq!(public[&1][&5], selected(&[("left", "alpha"), ("right", "beta")]));

        let mut visible = BTreeMap::from([
            (0, BTreeMap::from([(1, selected(&[("pick", "right")])), (4, Hidden)])),
            (1, BTreeMap::from([(6, All)])),
        ]);
        expand_unqualified_import_visibility(&mut visible, Some(&public));
        assert_eq!(visible[&0][&4], selected(&[("pick", "b")]));
        assert_eq!(visible[&0][&5], selected(&[("pick", "beta")]));
        assert!(!visible[&0].contains_key(&6));
        assert_eq!(visible[&1][&6], All);
    }

    #[test]
    fn import_cycles_preserve_open_visibility_and_distinct_merge_roots() {
        use UnqualifiedImportVisibility::{All, Hidden};
        let mut public = BTreeMap::from([
            (0, BTreeMap::from([(1, All), (2, All), (3, Hidden)])),
            (1, BTreeMap::from([(2, selected(&[("alias", "name")]))])),
            (2, BTreeMap::from([(0, All)])),
        ]);
        expand_unqualified_import_visibility(&mut public, None);
        assert_eq!(public[&0][&2], All);
        assert_eq!(public[&0][&3], Hidden);
        assert_eq!(public[&1][&0], selected(&[("alias", "name")]));
        assert!(!public[&1].contains_key(&3));
        for (file, row) in &public {
            assert!(!row.contains_key(file));
        }

        let merges = BTreeMap::from([
            (0, BTreeSet::from([1, 2])),
            (1, BTreeSet::from([2, 3])),
            (2, BTreeSet::from([0])),
            (4, BTreeSet::from([3])),
        ]);
        assert_eq!(
            expand_files_through_merge_imports(BTreeSet::from([0, 7]), &merges),
            BTreeSet::from([0, 1, 2, 3, 7])
        );
    }

    #[test]
    fn alias_lookup_preserves_target_order_visibility_and_qualification() {
        let mut sources = SourceMap::new();
        let main = sources.add(
            "main.nepl",
            String::from(concat!(
                "#no_prelude\n",
                "#import \"facade\" as f\n",
                "#import \"facade\" as *\n",
                "#import \"b\" as { beta as pick }\n",
                "#import \"c\" as { alpha as pick }\n",
            )),
        );
        let facade = sources.add(
            "facade.nepl",
            String::from(concat!(
                "#import pub \"a\" as { alpha as pick }\n",
                "#import \"internal\" as { hidden as pick }\n",
            )),
        );
        let a = sources.add("a.nepl", String::new());
        let b = sources.add("b.nepl", String::new());
        let c = sources.add("c.nepl", String::new());
        let internal = sources.add("internal.nepl", String::new());
        for (file, name) in [
            (main, "facade"), (main, "b"), (main, "c"),
            (facade, "a"), (facade, "internal"),
        ] {
            sources.record_import(file, name, alloc::format!("{name}.nepl"));
        }
        let parse = |file| {
            let lex = crate::lexer::lex(file, sources.get(file).unwrap());
            let parsed = crate::parser::parse_tokens(file, lex);
            assert!(parsed.diagnostics.is_empty());
            parsed.module.unwrap()
        };
        let mut module = parse(main);
        module.directives.extend(parse(facade).directives);
        let imports = ImportResolution::from_module(&module, Some(&sources));
        let names = imports.iter_unqualified_lookup_names(main.0, "pick");
        assert_eq!(names.clone().collect::<Vec<_>>(), ["pick", "alpha", "beta"]);
        assert_eq!(names.collect::<Vec<_>>(), ["pick", "alpha", "beta"]);
        assert_eq!(imports.unqualified_lookup_names(main.0, "other"), ["other"]);
        assert_eq!(
            imports.qualified_lookup_names(main.0, "f", "pick"),
            Some(vec![(facade.0, String::from("pick")), (a.0, String::from("alpha"))])
        );
        assert!(imports.binding_is_visible_unqualified(main.0, "pick", a.0, "alpha"));
        assert!(imports.binding_is_visible_unqualified(main.0, "pick", b.0, "beta"));
        assert!(imports.binding_is_visible_unqualified(main.0, "pick", c.0, "alpha"));
        assert!(!imports.binding_is_visible_unqualified(main.0, "pick", internal.0, "hidden"));
        assert!(imports.binding_is_visible_unqualified(facade.0, "pick", internal.0, "hidden"));
        assert_eq!(
            imports.unqualified_visibility,
            build_unqualified_import_visibility(&module, Some(&sources))
        );
        assert_eq!(
            imports.qualified_targets,
            build_qualified_import_targets(&module, Some(&sources))
        );
        assert_eq!(ImportResolution::from_module(&module, None), ImportResolution::default());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DefId {
    pub file_id: u32,
    pub start: u32,
    pub end: u32,
}

impl DefId {
    pub fn from_span(span: crate::span::Span) -> Option<Self> {
        if span == crate::span::Span::dummy() {
            return None;
        }
        Some(Self {
            file_id: span.file_id.0,
            start: span.start,
            end: span.end,
        })
    }

    #[cfg(not(target_os = "none"))]
    fn synthetic(index: u32) -> Self {
        Self {
            file_id: u32::MAX,
            start: index,
            end: index,
        }
    }
}
