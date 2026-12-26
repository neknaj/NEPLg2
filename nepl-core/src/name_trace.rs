//! エディタと Web 版の名前解決に共通する宣言、参照、シャドーイングの記録。
//! 型検査前の候補を列挙する。オーバーロードの選択は型検査器が行う。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{
    Block, FnBody, MatchArm, MatchPattern, Module, PrefixExpr, PrefixItem, Stmt, Symbol, Visibility,
};
use crate::resolve::{DefId, ImportResolution};
use crate::source_map::SourceMap;
use crate::span::Span;

#[derive(Clone)]
pub struct NameDefTrace {
    pub id: usize,
    pub name: String,
    pub kind: &'static str,
    pub span: Span,
    pub def_id: Option<DefId>,
    pub scope_depth: usize,
    pub doc: Option<String>,
    visibility: Visibility,
}

#[derive(Clone)]
pub struct NameRefTrace {
    pub name: String,
    pub span: Span,
    pub scope_depth: usize,
    pub resolved_def_id: Option<usize>,
    pub candidate_def_ids: Vec<usize>,
}

#[derive(Clone)]
pub struct NameShadowTrace {
    pub name: String,
    pub event_kind: &'static str,
    pub span: Span,
    pub scope_depth: usize,
    pub selected_def_id: Option<usize>,
    pub shadowed_def_ids: Vec<usize>,
    pub severity: &'static str,
    pub message: String,
}

#[derive(Default)]
pub struct NameResolutionTrace {
    pub defs: Vec<NameDefTrace>,
    pub refs: Vec<NameRefTrace>,
    pub shadows: Vec<NameShadowTrace>,
    pub warn_shadow: bool,
}

impl NameResolutionTrace {
    pub fn analyze(module: &Module, source_map: Option<&SourceMap>, warn_shadow: bool) -> Self {
        let mut builder = TraceBuilder {
            trace: Self {
                warn_shadow,
                ..Self::default()
            },
            imports: ImportResolution::from_module(module, source_map),
            scopes: vec![BTreeMap::new()],
            initializing: Vec::new(),
        };
        trace_block(&mut builder, &module.root);
        builder.trace
    }
}

struct TraceBuilder {
    trace: NameResolutionTrace,
    imports: ImportResolution,
    scopes: Vec<BTreeMap<String, Vec<usize>>>,
    initializing: Vec<usize>,
}

impl TraceBuilder {
    fn current_depth(&self) -> usize {
        self.scopes.len().saturating_sub(1)
    }

    fn push_scope(&mut self) {
        self.scopes.push(BTreeMap::new());
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn define(
        &mut self,
        name: String,
        kind: &'static str,
        span: Span,
        doc: Option<String>,
        visibility: Visibility,
    ) {
        if name == "_" {
            return;
        }
        let existing_candidates = self.lookup_candidates(&name, span);
        let id = self.trace.defs.len();
        let depth = self.current_depth();
        self.trace.defs.push(NameDefTrace {
            id,
            name: name.clone(),
            kind,
            span,
            def_id: DefId::from_span(span),
            scope_depth: depth,
            doc,
            visibility,
        });

        if !existing_candidates.is_empty() {
            let has_outer_definition = existing_candidates.iter().copied().any(|candidate_id| {
                self.trace
                    .defs
                    .get(candidate_id)
                    .map_or(false, |definition| definition.scope_depth < depth)
            });
            let severity =
                if self.trace.warn_shadow && has_outer_definition && is_variable_def_kind(kind) {
                    "warning"
                } else {
                    "info"
                };
            let message = if severity == "warning" {
                format!("this binding of `{name}` shadows an outer definition")
            } else if has_outer_definition {
                format!("'{}' shadows an outer definition", name)
            } else {
                format!(
                    "'{}' redefines an existing definition in the same scope",
                    name
                )
            };
            self.trace.shadows.push(NameShadowTrace {
                name: name.clone(),
                event_kind: "definition_shadow",
                span,
                scope_depth: depth,
                selected_def_id: Some(id),
                shadowed_def_ids: existing_candidates,
                severity,
                message,
            });
        }

        if let Some(scope) = self.scopes.last_mut() {
            scope.entry(name).or_default().push(id);
        }
    }

    fn lookup_candidates(&self, name: &str, span: Span) -> Vec<usize> {
        if name == "_" {
            return Vec::new();
        }
        let source = span.file_id.0;
        let mut candidates = Vec::new();
        if let Some((alias, member)) = crate::qualified_name::split_leading_qualifier(name) {
            if let Some(targets) = self.imports.qualified_lookup_names(source, alias, member) {
                for (file, target) in targets {
                    if let Some(ids) = self.scopes[0].get(&target) {
                        candidates.extend(ids.iter().rev().copied().filter(|&id| {
                            let def = &self.trace.defs[id];
                            def.visibility == Visibility::Pub && def.span.file_id.0 == file
                        }));
                    }
                }
                return candidates;
            }
        }
        let names = self.imports.unqualified_lookup_names(source, name);
        for scope in self.scopes.iter().rev() {
            let mut imported = Vec::new();
            for lookup in &names {
                let Some(ids) = scope.get(lookup) else {
                    continue;
                };
                for &id in ids.iter().rev() {
                    if self.initializing.contains(&id) {
                        continue;
                    }
                    let def = &self.trace.defs[id];
                    if self.imports.same_module(source, def.span.file_id.0) {
                        if def.name == name {
                            candidates.push(id);
                        }
                    } else if def.visibility == Visibility::Pub
                        && self.imports.binding_is_visible_unqualified(
                            source,
                            name,
                            def.span.file_id.0,
                            &def.name,
                        )
                    {
                        imported.push(id);
                    }
                }
            }
            candidates.extend(imported);
        }
        candidates
    }

    fn reference(&mut self, name: String, span: Span) {
        if name == "_" {
            return;
        }
        let candidates = self.lookup_candidates(&name, span);
        let resolved = candidates.first().copied();
        if candidates.len() > 1 {
            self.trace.shadows.push(NameShadowTrace {
                name: name.clone(),
                event_kind: "reference_shadow",
                span,
                scope_depth: self.current_depth(),
                selected_def_id: resolved,
                shadowed_def_ids: candidates[1..].to_vec(),
                severity: "info",
                message: format!(
                    "'{}' resolved to nearest definition with {} shadowed candidate(s)",
                    name,
                    candidates.len().saturating_sub(1)
                ),
            });
        }
        self.trace.refs.push(NameRefTrace {
            name,
            span,
            scope_depth: self.current_depth(),
            resolved_def_id: resolved,
            candidate_def_ids: candidates,
        });
    }
}

fn is_layout_marker(name: &str) -> bool {
    matches!(name, "cond" | "then" | "else" | "do" | "block")
}

fn is_variable_def_kind(kind: &str) -> bool {
    matches!(
        kind,
        "let" | "let_hoisted" | "let_mut" | "param" | "match_bind"
    )
}

fn hoist_block_defs(trace: &mut TraceBuilder, block: &Block) {
    let mut declared = BTreeSet::new();
    for stmt in &block.items {
        match stmt {
            Stmt::FnDef(definition) => {
                trace.define(
                    definition.name.name.clone(),
                    "fn",
                    definition.name.span,
                    definition.doc.clone(),
                    definition.vis,
                );
            }
            Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) => {
                if let Some(PrefixItem::Symbol(Symbol::Let { name, mutable, .. })) =
                    expr.items.first()
                {
                    if declared.insert((name.span.file_id.0, &name.name)) && !*mutable {
                        trace.define(
                            name.name.clone(),
                            "let_hoisted",
                            name.span,
                            None,
                            Visibility::Private,
                        );
                    }
                }
            }
            Stmt::StructDef(definition) => {
                trace.define(
                    definition.name.name.clone(),
                    "struct",
                    definition.name.span,
                    definition.doc.clone(),
                    definition.vis,
                );
            }
            Stmt::EnumDef(definition) => {
                trace.define(
                    definition.name.name.clone(),
                    "enum",
                    definition.name.span,
                    definition.doc.clone(),
                    definition.vis,
                );
            }
            Stmt::Trait(definition) => {
                trace.define(
                    definition.name.name.clone(),
                    "trait",
                    definition.name.span,
                    definition.doc.clone(),
                    definition.vis,
                );
            }
            _ => {}
        }
    }
}

fn trace_match_arm(trace: &mut TraceBuilder, arm: &MatchArm) {
    trace.push_scope();
    if let MatchPattern::Variant {
        bind: Some(bind), ..
    } = &arm.pattern
    {
        trace.define(
            bind.name.clone(),
            "match_bind",
            bind.span,
            None,
            Visibility::Private,
        );
    }
    trace_block(trace, &arm.body);
    trace.pop_scope();
}

fn trace_prefix_expr(trace: &mut TraceBuilder, expr: &PrefixExpr) {
    // 最初の let は前方参照のために登録済みである。初期化式では直前の束縛を参照する。
    let binding = match expr.items.first() {
        Some(PrefixItem::Symbol(Symbol::Let { name, mutable, .. })) if name.name != "_" => {
            let declared = trace
                .scopes
                .last()
                .and_then(|scope| scope.get(&name.name))
                .and_then(|ids| ids.last())
                .copied()
                .filter(|&id| trace.trace.defs[id].span == name.span);
            if let Some(id) = declared {
                trace.initializing.push(id);
            }
            Some((name, *mutable, declared.is_some()))
        }
        _ => None,
    };
    for item in &expr.items {
        match item {
            PrefixItem::Symbol(Symbol::Let { .. }) => {}
            PrefixItem::Symbol(Symbol::Set { name }) => {
                trace.reference(name.name.clone(), name.span);
            }
            PrefixItem::Symbol(Symbol::Ident(identifier, _, _)) => {
                if !is_layout_marker(&identifier.name) {
                    trace.reference(identifier.name.clone(), identifier.span);
                }
            }
            PrefixItem::Block(block, _) => {
                trace.push_scope();
                trace_block(trace, block);
                trace.pop_scope();
            }
            PrefixItem::Match(match_expr, _) => {
                trace_prefix_expr(trace, &match_expr.scrutinee);
                for arm in &match_expr.arms {
                    trace_match_arm(trace, arm);
                }
            }
            PrefixItem::Tuple(items, _) => {
                for item in items {
                    trace_prefix_expr(trace, item);
                }
            }
            PrefixItem::Group(inner, _) => {
                trace_prefix_expr(trace, inner);
            }
            PrefixItem::Intrinsic(intrinsic, _) => {
                for arg in &intrinsic.args {
                    trace_prefix_expr(trace, arg);
                }
            }
            PrefixItem::Literal(_, _)
            | PrefixItem::TypeAnnotation(_, _)
            | PrefixItem::Pipe(_)
            | PrefixItem::Symbol(Symbol::If(_))
            | PrefixItem::Symbol(Symbol::While(_))
            | PrefixItem::Symbol(Symbol::AddrOf { .. })
            | PrefixItem::Symbol(Symbol::Deref(_)) => {}
        }
    }
    if let Some((name, mutable, declared)) = binding {
        if declared {
            trace.initializing.pop();
        } else {
            let kind = if mutable { "let_mut" } else { "let" };
            trace.define(
                name.name.clone(),
                kind,
                name.span,
                None,
                Visibility::Private,
            );
        }
    }
}

fn trace_stmt(trace: &mut TraceBuilder, stmt: &Stmt) {
    match stmt {
        Stmt::FnDef(definition) => match &definition.body {
            FnBody::Parsed(body) => {
                trace.push_scope();
                for param in &definition.params {
                    trace.define(
                        param.name.clone(),
                        "param",
                        param.span,
                        None,
                        Visibility::Private,
                    );
                }
                trace_block(trace, body);
                trace.pop_scope();
            }
            FnBody::Wasm(_) | FnBody::LlvmIr(_) => {}
        },
        Stmt::FnAlias(alias) => {
            trace.reference(alias.target.name.clone(), alias.target.span);
            trace.define(
                alias.name.name.clone(),
                "fn_alias",
                alias.name.span,
                alias.doc.clone(),
                alias.vis,
            );
        }
        Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) => {
            trace_prefix_expr(trace, expr);
        }
        _ => {}
    }
}

fn trace_block(trace: &mut TraceBuilder, block: &Block) {
    hoist_block_defs(trace, block);
    for stmt in &block.items {
        trace_stmt(trace, stmt);
    }
}
