//! Host-side module exports and visible declaration sets.
//!
//! An entry in a visible namespace can denote several callable declarations.
//! A declaration is identified by its module and DefId, independently of any
//! spelling introduced by a selective import or a re-export.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::DefId;
use crate::ast::{FnDef, ImportClause, ImportItem, Stmt, TypeExpr, Visibility};
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::{DiagnosticCode, ResolveDiagnosticCode};
use crate::module_graph::{ExportEntry, ExportTable, ModuleGraph, ModuleId};
use crate::span::{FileId, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefKind {
    Function,
    Struct,
    Enum,
}

/// Syntactic signature available before name and type resolution. Keep a
/// structural key so neither source positions nor a hash decide equality.
#[derive(Debug, Clone)]
struct Signature {
    ty: TypeExpr,
    bounds: Vec<Vec<(String, Vec<TypeExpr>)>>,
}

impl Signature {
    fn new(def: &FnDef) -> Self {
        let mut ty = def.signature.clone();
        Self::normalize(&mut ty, def);
        let bounds = def
            .type_params
            .iter()
            .map(|param| {
                param
                    .bounds
                    .iter()
                    .map(|bound| {
                        let mut args = bound.args.clone();
                        for arg in &mut args {
                            Self::normalize(arg, def);
                        }
                        (bound.name.name.clone(), args)
                    })
                    .collect()
            })
            .collect();
        Self { ty, bounds }
    }

    fn normalize(ty: &mut TypeExpr, def: &FnDef) {
        while let TypeExpr::Spanned(inner, _) = ty {
            *ty = core::mem::replace(inner.as_mut(), TypeExpr::Unit);
        }
        match ty {
            TypeExpr::Label(Some(name)) => {
                if let Some(index) = def.type_params.iter().position(|p| p.name.name == *name) {
                    // '$' cannot occur in a user-written type parameter name.
                    *name = format!("${index}");
                }
            }
            TypeExpr::Apply(base, args) => {
                Self::normalize(base, def);
                for arg in args {
                    Self::normalize(arg, def);
                }
            }
            TypeExpr::Boxed(inner) | TypeExpr::Reference(inner, _) => Self::normalize(inner, def),
            TypeExpr::Tuple(items) => {
                for item in items {
                    Self::normalize(item, def);
                }
            }
            TypeExpr::Function { params, result, .. } => {
                for param in params {
                    Self::normalize(param, def);
                }
                Self::normalize(result, def);
            }
            _ => {}
        }
    }

    fn equivalent(&self, other: &Self) -> bool {
        self.ty == other.ty
            && self.bounds.len() == other.bounds.len()
            && self.bounds.iter().zip(&other.bounds).all(|(left, right)| {
                left.len() == right.len()
                    && left.iter().all(|bound| right.contains(bound))
                    && right.iter().all(|bound| left.contains(bound))
            })
    }
}

#[derive(Debug, Clone)]
pub struct DefInfo {
    pub id: DefId,
    pub kind: DefKind,
    pub module: ModuleId,
    // A function alias can forward more than one local overload. An unresolved
    // alias has no known signature and cannot establish disjointness.
    signatures: Vec<Signature>,
}

impl DefInfo {
    fn span(&self) -> Span {
        Span::new(FileId(self.id.file_id), self.id.start, self.id.end)
    }

    fn same_origin(&self, other: &Self) -> bool {
        self.module == other.module && self.id == other.id
    }

    pub(crate) fn conflicts_with(&self, other: &Self) -> bool {
        self.kind != DefKind::Function
            || other.kind != DefKind::Function
            || self.signatures.is_empty()
            || other.signatures.is_empty()
            || self
                .signatures
                .iter()
                .any(|a| other.signatures.iter().any(|b| a.equivalent(b)))
    }
}

pub type Definitions = BTreeMap<String, Vec<DefInfo>>;
pub type ModuleDefinitions = BTreeMap<ModuleId, Definitions>;

#[derive(Debug, Clone, Default)]
pub struct DefTable {
    pub defs: ModuleDefinitions,
}

impl DefTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn origin(&self, entry: &ExportEntry) -> Option<&DefInfo> {
        self.defs
            .get(&entry.source)?
            .get(&entry.original_name)?
            .iter()
            .find(|def| def.id == entry.definition && def.kind == entry.kind)
    }
}

/// Preserve all declarations until the export builder can check the complete
/// overload set, including declarations reached through re-exports.
pub fn collect_defs(graph: &ModuleGraph) -> DefTable {
    let mut table = DefTable::new();
    let mut next_id = 0;
    for node in &graph.nodes {
        let map = table.defs.entry(node.id).or_default();
        let items = &node.module.root.items;
        for stmt in items {
            let (name, kind, signatures) = match stmt {
                Stmt::FnDef(f) if f.vis == Visibility::Pub => {
                    (&f.name, DefKind::Function, alloc::vec![Signature::new(f)])
                }
                Stmt::FnAlias(alias) if alias.vis == Visibility::Pub => {
                    let targets = items
                        .iter()
                        .filter_map(|item| match item {
                            Stmt::FnDef(f) if f.name.name == alias.target.name => {
                                Some(Signature::new(f))
                            }
                            _ => None,
                        })
                        .collect();
                    (&alias.name, DefKind::Function, targets)
                }
                Stmt::StructDef(s) if s.vis == Visibility::Pub => {
                    (&s.name, DefKind::Struct, Vec::new())
                }
                Stmt::EnumDef(e) if e.vis == Visibility::Pub => {
                    (&e.name, DefKind::Enum, Vec::new())
                }
                _ => continue,
            };
            let id = DefId::from_span(name.span).unwrap_or_else(|| {
                let id = DefId::synthetic(next_id);
                next_id += 1;
                id
            });
            map.entry(name.name.clone()).or_default().push(DefInfo {
                id,
                kind,
                module: node.id,
                signatures,
            });
        }
    }
    table
}

/// A selective re-export changes the public spelling only. Resolve its
/// definition through the original declaration name and identity.
pub fn compose_exports(defs: &DefTable, exports: &ExportTable) -> ModuleDefinitions {
    let mut out = ModuleDefinitions::new();
    for (mid, map) in &exports.map {
        let composed = out.entry(*mid).or_default();
        for (name, entries) in map {
            for entry in entries {
                if let Some(def) = defs.origin(entry) {
                    composed.entry(name.clone()).or_default().push(def.clone());
                }
            }
        }
    }
    out
}

/// Qualified, open and selective imports visible to this module.
#[derive(Debug, Clone)]
pub struct ImportScope {
    pub alias_map: BTreeMap<String, ModuleId>, // alias -> module
    pub open_modules: Vec<ModuleId>,           // as *
    pub selective: Definitions,
}

#[derive(Debug, Clone)]
pub struct ResolvedModule {
    pub id: ModuleId,
    pub exports: Definitions,
    pub imports: ImportScope,
}

#[derive(Debug, Clone)]
pub struct ResolvedGraph {
    pub modules: BTreeMap<ModuleId, ResolvedModule>,
}

/// Build per-module import scopes using ExportTable results.
pub fn resolve_imports(graph: &ModuleGraph, exports: &ModuleDefinitions) -> ResolvedGraph {
    let mut modules = BTreeMap::new();
    for node in &graph.nodes {
        let mut alias_map = BTreeMap::new();
        let mut open_modules = Vec::new();
        let mut selective = Definitions::new();
        for dep in &node.deps {
            let dep_exports = exports.get(&dep.id);
            let default_alias = last_segment(&dep.spec.module);
            match &dep.clause {
                ImportClause::DefaultAlias => {
                    alias_map.insert(default_alias.to_string(), dep.id);
                }
                ImportClause::Alias(a) => {
                    alias_map.insert(a.clone(), dep.id);
                }
                ImportClause::Open => {
                    open_modules.push(dep.id);
                }
                ImportClause::Selective(list) => {
                    if let Some(e) = dep_exports {
                        for ImportItem { name, alias, glob } in list {
                            if *glob {
                                // name::* : open that namespace
                                open_modules.push(dep.id);
                                continue;
                            }
                            if let Some(entries) = e.get(name) {
                                let visible = alias.as_ref().unwrap_or(name);
                                let selected = selective.entry(visible.clone()).or_default();
                                for entry in entries {
                                    if !selected.iter().any(|prev| prev.same_origin(entry)) {
                                        selected.push(entry.clone());
                                    }
                                }
                            }
                        }
                    }
                }
                ImportClause::Merge => {
                    // merge は open と同等に扱い、解決時に同一モジュール扱いにする
                    open_modules.push(dep.id);
                }
            }
        }
        let exports_map = exports.get(&node.id).cloned().unwrap_or_default();
        modules.insert(
            node.id,
            ResolvedModule {
                id: node.id,
                exports: exports_map,
                imports: ImportScope {
                    alias_map,
                    open_modules,
                    selective,
                },
            },
        );
    }
    ResolvedGraph { modules }
}

fn last_segment(path: &str) -> &str {
    path.rsplit(&['/', '\\'][..]).next().unwrap_or(path)
}

/// Add a single visibility level. More local declarations shadow equal
/// signatures only. Reaching the same declaration twice is unambiguous.
fn merge_level(visible: &mut Definitions, source: &Definitions, diagnostics: &mut Vec<Diagnostic>) {
    for (name, candidates) in source {
        let items = visible.entry(name.clone()).or_default();
        let higher = items.len();
        let mut reported = false;
        for incoming in candidates {
            if items.iter().any(|item| item.same_origin(incoming))
                || items[..higher]
                    .iter()
                    .any(|item| item.conflicts_with(incoming))
            {
                continue;
            }
            if !reported {
                if let Some(first) = items[higher..]
                    .iter()
                    .find(|item| item.conflicts_with(incoming))
                {
                    let message = if first.kind == DefKind::Function
                        && incoming.kind == DefKind::Function
                    {
                        format!("two imported functions named `{name}` have overlapping signatures")
                    } else {
                        format!("two imported declarations use the name `{name}`")
                    };
                    diagnostics.push(
                        Diagnostic::error_with_code(
                            DiagnosticCode::Resolve(ResolveDiagnosticCode::ImportAmbiguous),
                            message,
                            incoming.span(),
                        )
                        .with_secondary_label(first.span(), Some(format!("the other declaration of `{name}` is here")))
                        .with_help(format!("give one import an alias and use its qualified name, such as `lib::{name}`")),
                    );
                    reported = true;
                }
            }
            items.push(incoming.clone());
        }
    }
}

/// Local declarations, explicit imports, and open imports have decreasing
/// priority. Keep imported overloads whose signatures are still visible.
pub fn build_visible_map(
    defs: &DefTable,
    resolved: &ResolvedGraph,
) -> (ModuleDefinitions, Vec<Diagnostic>) {
    let mut out = ModuleDefinitions::new();
    let mut diagnostics = Vec::new();
    for (mid, module) in &resolved.modules {
        let mut visible = defs.defs.get(mid).cloned().unwrap_or_default();
        merge_level(&mut visible, &module.imports.selective, &mut diagnostics);
        let mut open = Definitions::new();
        for dep in &module.imports.open_modules {
            if let Some(source) = resolved.modules.get(dep) {
                for (name, entries) in &source.exports {
                    open.entry(name.clone())
                        .or_default()
                        .extend(entries.iter().cloned());
                }
            }
        }
        merge_level(&mut visible, &open, &mut diagnostics);
        out.insert(*mid, visible);
    }
    (out, diagnostics)
}
