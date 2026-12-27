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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportResolution {
    qualified_targets: QualifiedImportTargets,
    unqualified_visibility: UnqualifiedImportVisibilityMap,
    merge_anchors: BTreeMap<u32, BTreeSet<u32>>,
}

impl ImportResolution {
    pub fn from_module(
        module: &crate::ast::Module,
        source_map: Option<&SourceMap>,
    ) -> ImportResolution {
        let (unqualified_visibility, merge_anchors) =
            unqualified_import_data(module, source_map);
        ImportResolution {
            qualified_targets: build_qualified_import_targets(module, source_map),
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

    pub fn has_qualified_targets(&self) -> bool {
        !self.qualified_targets.is_empty()
    }

    pub fn unqualified_lookup_names(&self, source_file: u32, name: &str) -> Vec<String> {
        let mut names = Vec::new();
        names.push(name.to_string());
        if let Some(imports) = self.unqualified_visibility.get(&source_file) {
            for visibility in imports.values() {
                if let UnqualifiedImportVisibility::Selected(selected) = visibility {
                    if let Some(source_name) = selected.get(name) {
                        if !names.iter().any(|existing| existing == source_name) {
                            names.push(source_name.clone());
                        }
                    }
                }
            }
        }
        names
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

fn merge_unqualified_import_visibility(
    current: &mut UnqualifiedImportVisibility,
    next: UnqualifiedImportVisibility,
) -> bool {
    let before = current.clone();
    match next {
        UnqualifiedImportVisibility::Hidden => {}
        UnqualifiedImportVisibility::All => {
            if !matches!(&*current, UnqualifiedImportVisibility::All) {
                *current = UnqualifiedImportVisibility::All;
            }
        }
        UnqualifiedImportVisibility::Selected(next) => match current {
            UnqualifiedImportVisibility::Hidden => {
                *current = UnqualifiedImportVisibility::Selected(next);
            }
            UnqualifiedImportVisibility::Selected(current) => {
                current.extend(next);
            }
            UnqualifiedImportVisibility::All => {}
        },
    }
    *current != before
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
        source_visibility
            .entry(target_file)
            .and_modify(|current| {
                let _ = merge_unqualified_import_visibility(current, visibility.clone());
            })
            .or_insert_with(|| visibility.clone());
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

fn expand_unqualified_import_visibility(out: &mut UnqualifiedImportVisibilityMap) {
    loop {
        let snapshot = out.clone();
        let mut changed_any = false;
        for (source_file, targets) in &snapshot {
            for (middle_file, outer_visibility) in targets {
                if *outer_visibility == UnqualifiedImportVisibility::Hidden {
                    continue;
                }
                let Some(middle_targets) = snapshot.get(middle_file) else {
                    continue;
                };
                for (target_file, inner_visibility) in middle_targets {
                    if source_file == target_file {
                        continue;
                    }
                    let composed =
                        compose_unqualified_import_visibility(outer_visibility, inner_visibility);
                    if composed == UnqualifiedImportVisibility::Hidden {
                        continue;
                    }
                    let source_visibility = out.entry(*source_file).or_insert_with(BTreeMap::new);
                    let changed = match source_visibility.entry(*target_file) {
                        Entry::Occupied(mut entry) => {
                            merge_unqualified_import_visibility(entry.get_mut(), composed)
                        }
                        Entry::Vacant(entry) => {
                            entry.insert(composed);
                            true
                        }
                    };
                    changed_any = changed_any || changed;
                }
            }
        }
        if !changed_any {
            break;
        }
    }
}

fn expand_unqualified_import_visibility_through_public_exports(
    out: &mut UnqualifiedImportVisibilityMap,
    public_exports: &UnqualifiedImportVisibilityMap,
) {
    loop {
        let snapshot = out.clone();
        let mut changed_any = false;
        for (source_file, targets) in &snapshot {
            for (middle_file, outer_visibility) in targets {
                if *outer_visibility == UnqualifiedImportVisibility::Hidden {
                    continue;
                }
                let Some(middle_targets) = public_exports.get(middle_file) else {
                    continue;
                };
                for (target_file, inner_visibility) in middle_targets {
                    if source_file == target_file {
                        continue;
                    }
                    let composed =
                        compose_unqualified_import_visibility(outer_visibility, inner_visibility);
                    if composed == UnqualifiedImportVisibility::Hidden {
                        continue;
                    }
                    let source_visibility = out.entry(*source_file).or_insert_with(BTreeMap::new);
                    let changed = match source_visibility.entry(*target_file) {
                        Entry::Occupied(mut entry) => {
                            merge_unqualified_import_visibility(entry.get_mut(), composed)
                        }
                        Entry::Vacant(entry) => {
                            entry.insert(composed);
                            true
                        }
                    };
                    changed_any = changed_any || changed;
                }
            }
        }
        if !changed_any {
            break;
        }
    }
}

pub fn build_unqualified_import_visibility(
    module: &crate::ast::Module,
    source_map: Option<&SourceMap>,
) -> UnqualifiedImportVisibilityMap {
    unqualified_import_data(module, source_map).0
}

fn unqualified_import_data(
    module: &crate::ast::Module,
    source_map: Option<&SourceMap>,
) -> (UnqualifiedImportVisibilityMap, BTreeMap<u32, BTreeSet<u32>>) {
    let Some(source_map) = source_map else {
        return (BTreeMap::new(), BTreeMap::new());
    };
    let mut directives: Vec<&Directive> = module.directives.iter().collect();
    for item in &module.root.items {
        if let crate::ast::Stmt::Directive(d) = item {
            directives.push(d);
        }
    }
    let merge_import_targets = build_merge_import_targets(&directives, source_map);
    let public_reexports =
        build_public_reexport_visibility(&directives, source_map, &merge_import_targets);
    let mut out = BTreeMap::new();
    for (file_id, _) in source_map.iter_paths() {
        out.entry(file_id.0).or_insert_with(BTreeMap::new);
    }
    let root_file = source_map.iter_paths().next().map(|(file_id, _)| file_id.0);
    let mut root_has_no_prelude = false;
    let mut root_has_explicit_prelude = false;
    for directive in directives {
        match directive {
            Directive::Import {
                path, clause, span, ..
            } => {
                insert_unqualified_import_visibility(
                    &mut out,
                    span.file_id.0,
                    expand_files_through_merge_imports(
                        import_target_files(source_map, span.file_id.0, path),
                        &merge_import_targets,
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
                        &merge_import_targets,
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
                        &merge_import_targets,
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
                    &merge_import_targets,
                ),
                UnqualifiedImportVisibility::All,
            );
        }
    }
    expand_unqualified_import_visibility_through_public_exports(&mut out, &public_reexports);
    let mut anchors = BTreeMap::<u32, BTreeSet<u32>>::new();
    for &root in merge_import_targets.keys() {
        for file in expand_files_through_merge_imports(BTreeSet::from([root]), &merge_import_targets) {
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
    let mut directives: Vec<&Directive> = module.directives.iter().collect();
    for item in &module.root.items {
        if let crate::ast::Stmt::Directive(d) = item {
            directives.push(d);
        }
    }
    let merge_import_targets = build_merge_import_targets(&directives, source_map);
    let public_reexports =
        build_public_reexport_visibility(&directives, source_map, &merge_import_targets);
    let mut out: QualifiedImportTargets = BTreeMap::new();
    for directive in directives {
        let Directive::Import {
            path, clause, span, ..
        } = directive
        else {
            continue;
        };
        let aliases: Vec<String> = match clause {
            ImportClause::DefaultAlias => default_import_alias(path)
                .map(|alias| vec![alias])
                .unwrap_or_default(),
            ImportClause::Alias(alias) => vec![alias.clone()],
            _ => Vec::new(),
        };
        if aliases.is_empty() {
            continue;
        }
        let target_files = expand_files_through_merge_imports(
            import_target_files(source_map, span.file_id.0, path),
            &merge_import_targets,
        );
        if target_files.is_empty() {
            continue;
        }
        let file_aliases = out.entry(span.file_id.0).or_default();
        for alias in aliases {
            let alias_targets = file_aliases.entry(alias).or_default();
            for target_file in &target_files {
                merge_qualified_import_visibility(
                    alias_targets,
                    *target_file,
                    UnqualifiedImportVisibility::All,
                );
                if let Some(reexports) = public_reexports.get(target_file) {
                    for (reexport_file, visibility) in reexports {
                        merge_qualified_import_visibility(
                            alias_targets,
                            *reexport_file,
                            visibility.clone(),
                        );
                    }
                }
            }
        }
    }
    out
}

fn merge_qualified_import_visibility(
    targets: &mut QualifiedImportVisibilityMap,
    target_file: u32,
    visibility: UnqualifiedImportVisibility,
) {
    targets
        .entry(target_file)
        .and_modify(|current| {
            let _ = merge_unqualified_import_visibility(current, visibility.clone());
        })
        .or_insert(visibility);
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
    expand_unqualified_import_visibility(&mut out);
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
    let mut stack = expanded.iter().copied().collect::<Vec<_>>();
    while let Some(file_id) = stack.pop() {
        let Some(merged_files) = merge_import_targets.get(&file_id) else {
            continue;
        };
        for merged_file in merged_files {
            if expanded.insert(*merged_file) {
                stack.push(*merged_file);
            }
        }
    }
    expanded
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
