//! エディタ拡張向けの共通解析ライブラリ。
//!
//! `nepl-web` の Web 向け API とは別に、Zed / VSCode / 将来の LSP 実装が
//! 共有できる Rust ネイティブな解析結果を提供します。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use nepl_core::ast::{
    Block, Directive, FnBody, FnDef, Module, PrefixExpr, PrefixItem, Stmt,
    TraitRef, TypeExpr, TypeParam,
};
use nepl_core::compiler::BuildProfile;
use nepl_core::diagnostic::{Diagnostic, Severity};
use nepl_core::diagnostic_codes::{DiagnosticCode, LoaderDiagnosticCode};
use nepl_core::hir::HirModule;
use nepl_core::lexer::{lex, Token, TokenKind};
use nepl_core::loader::{LoadResult, Loader, LoaderError, SourceMap};
use nepl_core::nm::Document as NmDocument;
use nepl_core::parser::parse_tokens;
use nepl_core::name_trace::{NameDefTrace, NameRefTrace, NameResolutionTrace, NameShadowTrace};
use nepl_core::semantic_trace::{
    build_token_semantics, collect_semantic_expr_from_line, token_is_path_namespace_segment,
    SemanticExprTrace, SemanticTokenTrace,
};
use nepl_core::span::{FileId, Span};
use nepl_core::typecheck::typecheck;
use nepl_core::types::TypeCtx;
use nepl_core::CompileTarget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPosition {
    pub byte: u32,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRange {
    pub file_id: u32,
    pub path: Option<PathBuf>,
    pub start: TextPosition,
    pub end: TextPosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorDiagnostic {
    pub severity: Severity,
    pub code: &'static str,
    pub code_message: &'static str,
    pub message: String,
    pub notes: Vec<String>,
    pub helps: Vec<String>,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenInfo {
    pub kind: String,
    pub value: Option<String>,
    pub debug: String,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexAnalysis {
    pub ok: bool,
    pub indent_width: usize,
    pub tokens: Vec<TokenInfo>,
    pub diagnostics: Vec<EditorDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameResolutionOptions {
    pub warn_shadow: bool,
}

impl Default for NameResolutionOptions {
    fn default() -> Self {
        Self { warn_shadow: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameDefinitionInfo {
    pub id: usize,
    pub name: String,
    pub kind: &'static str,
    pub range: TextRange,
    pub scope_depth: usize,
    pub doc: Option<String>,
    pub doc_ast: Option<NmDocument>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameReferenceInfo {
    pub name: String,
    pub range: TextRange,
    pub scope_depth: usize,
    pub resolved_def_id: Option<usize>,
    pub candidate_def_ids: Vec<usize>,
    pub resolved_definition: Option<NameDefinitionInfo>,
    pub candidate_definitions: Vec<NameDefinitionInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameShadowInfo {
    pub name: String,
    pub event_kind: &'static str,
    pub range: TextRange,
    pub scope_depth: usize,
    pub selected_def_id: Option<usize>,
    pub shadowed_def_ids: Vec<usize>,
    pub severity: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameIndexEntry {
    pub definitions: Vec<usize>,
    pub references: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameResolutionPolicy {
    pub selection: &'static str,
    pub hoist: &'static str,
    pub warn_shadow: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameResolutionAnalysis {
    pub ok: bool,
    pub diagnostics: Vec<EditorDiagnostic>,
    pub definitions: Vec<NameDefinitionInfo>,
    pub references: Vec<NameReferenceInfo>,
    pub shadows: Vec<NameShadowInfo>,
    pub shadow_diagnostics: Vec<NameShadowInfo>,
    pub by_name: BTreeMap<String, NameIndexEntry>,
    pub policy: NameResolutionPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticExpressionInfo {
    pub id: usize,
    pub function_name: String,
    pub kind: &'static str,
    pub range: TextRange,
    pub inferred_type: String,
    pub parent_id: Option<usize>,
    pub argument_ranges: Vec<TextRange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticTokenInfo {
    pub token_index: usize,
    pub inferred_expr_id: Option<usize>,
    pub inferred_type: Option<String>,
    pub expression_range: Option<TextRange>,
    pub expr_span: Option<TextRange>,
    pub expr_range: Option<TextRange>,
    pub arg_index: Option<usize>,
    pub arg_span: Option<TextRange>,
    pub arg_range: Option<TextRange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxRangeInfo {
    pub kind: &'static str,
    pub role: &'static str,
    pub range: TextRange,
    pub inner_range: Option<TextRange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenClassificationInfo {
    pub token_index: usize,
    pub category: &'static str,
    pub role: &'static str,
    pub range: TextRange,
    pub enclosing_range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticFunctionInfo {
    pub name: String,
    pub range: TextRange,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenHintInfo {
    pub token_index: usize,
    pub inferred_expr_id: Option<usize>,
    pub inferred_type: Option<String>,
    pub expression_range: Option<TextRange>,
    pub arg_index: Option<usize>,
    pub arg_range: Option<TextRange>,
    pub name: Option<String>,
    pub ref_range: Option<TextRange>,
    pub resolved_def_id: Option<usize>,
    pub candidate_def_ids: Vec<usize>,
    pub resolved_definition: Option<NameDefinitionInfo>,
    pub candidate_definitions: Vec<NameDefinitionInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticsAnalysis {
    pub ok: bool,
    pub tokens: Vec<TokenInfo>,
    pub diagnostics: Vec<EditorDiagnostic>,
    pub expressions: Vec<SemanticExpressionInfo>,
    pub token_semantics: Vec<SemanticTokenInfo>,
    pub token_hints: Vec<TokenHintInfo>,
    pub syntax_ranges: Vec<SyntaxRangeInfo>,
    pub token_classifications: Vec<TokenClassificationInfo>,
    pub functions: Vec<SemanticFunctionInfo>,
    pub name_resolution: Option<NameResolutionAnalysis>,
    pub token_resolution: Vec<NameReferenceInfo>,
}

#[derive(Clone)]
struct SyntaxRangeTrace {
    kind: &'static str,
    role: &'static str,
    span: Span,
    inner_span: Option<Span>,
}

#[derive(Clone)]
struct TokenClassificationTrace {
    token_index: usize,
    category: &'static str,
    role: &'static str,
    span: Span,
    enclosing_span: Span,
}

pub fn load_module_from_fs(
    stdlib_root: impl Into<PathBuf>,
    entry_path: impl Into<PathBuf>,
) -> Result<LoadResult, LoaderError> {
    let mut loader = Loader::new(stdlib_root.into());
    loader.load(&entry_path.into())
}

pub fn load_inline_module(
    stdlib_root: impl Into<PathBuf>,
    entry_path: impl Into<PathBuf>,
    source: impl Into<String>,
) -> Result<LoadResult, LoaderError> {
    let mut loader = Loader::new(stdlib_root.into());
    loader.load_inline(entry_path.into(), source.into())
}

pub fn load_inline_module_with_provider(
    stdlib_root: impl Into<PathBuf>,
    entry_path: impl Into<PathBuf>,
    source: impl Into<String>,
    provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
) -> Result<LoadResult, LoaderError> {
    let mut loader = Loader::new(stdlib_root.into());
    loader.load_inline_with_provider(entry_path.into(), source.into(), provider)
}

pub fn analyze_lex(source: &str) -> LexAnalysis {
    let file_id = FileId(0);
    let lex_result = lex(file_id, source);
    let diagnostics = diagnostics_to_editor(source, None, &lex_result.diagnostics);
    let ok = !lex_result
        .diagnostics
        .iter()
        .any(|d| matches!(d.severity, Severity::Error));
    LexAnalysis {
        ok,
        indent_width: lex_result.indent_width,
        tokens: tokens_to_editor(source, None, &lex_result.tokens),
        diagnostics,
    }
}

pub fn analyze_name_resolution(
    source: &str,
    options: NameResolutionOptions,
) -> NameResolutionAnalysis {
    let file_id = FileId(0);
    let lex_result = lex(file_id, source);
    let parse_result = parse_tokens(file_id, lex_result);
    match parse_result.module {
        Some(module) => {
            let trace = NameResolutionTrace::analyze(&module, None, options.warn_shadow);
            name_resolution_to_editor(
                source,
                None,
                !parse_result
                    .diagnostics
                    .iter()
                    .any(|d| matches!(d.severity, Severity::Error)),
                &parse_result.diagnostics,
                &trace,
            )
        }
        None => empty_name_resolution(
            source,
            None,
            false,
            &parse_result.diagnostics,
            options.warn_shadow,
        ),
    }
}

pub fn analyze_loaded_name_resolution(
    source: &str,
    loaded: &LoadResult,
    options: NameResolutionOptions,
) -> NameResolutionAnalysis {
    let trace = NameResolutionTrace::analyze(&loaded.module, Some(&loaded.source_map), options.warn_shadow);
    name_resolution_to_editor(source, Some(&loaded.source_map), true, &[], &trace)
}

pub fn analyze_semantics(source: &str) -> SemanticsAnalysis {
    let file_id = FileId(0);
    let lex_result = lex(file_id, source);
    let tokens = lex_result.tokens.clone();
    let token_infos = tokens_to_editor(source, None, &tokens);
    let parse_result = parse_tokens(file_id, lex_result);
    analyze_semantics_from_parts(
        source,
        None,
        tokens,
        token_infos,
        parse_result.module,
        parse_result.diagnostics,
    )
}

pub fn analyze_loaded_semantics(source: &str, loaded: &LoadResult) -> SemanticsAnalysis {
    let file_id = FileId(0);
    let lex_result = lex(file_id, source);
    let tokens = lex_result.tokens.clone();
    let token_infos = tokens_to_editor(source, Some(&loaded.source_map), &tokens);
    analyze_semantics_from_loaded(
        source,
        Some(&loaded.source_map),
        tokens,
        token_infos,
        &loaded.module,
        lex_result.diagnostics,
    )
}

fn analyze_semantics_from_parts(
    source: &str,
    source_map: Option<&SourceMap>,
    tokens: Vec<Token>,
    token_infos: Vec<TokenInfo>,
    module: Option<Module>,
    diagnostics: Vec<Diagnostic>,
) -> SemanticsAnalysis {
    let mut all_diags = diagnostics;
    let mut has_error = all_diags
        .iter()
        .any(|d| matches!(d.severity, Severity::Error));

    let Some(module) = module else {
        let token_classifications = build_lexical_token_classifications(&tokens)
            .iter()
            .map(|classification| {
                token_classification_to_editor(source, source_map, classification)
            })
            .collect::<Vec<_>>();
        return SemanticsAnalysis {
            ok: false,
            tokens: token_infos,
            diagnostics: diagnostics_to_editor(source, source_map, &all_diags),
            expressions: Vec::new(),
            token_semantics: Vec::new(),
            token_hints: Vec::new(),
            syntax_ranges: Vec::new(),
            token_classifications,
            functions: Vec::new(),
            name_resolution: None,
            token_resolution: Vec::new(),
        };
    };

    let resolve_trace = NameResolutionTrace::analyze(&module, source_map, true);
    let name_resolution = name_resolution_to_editor(source, source_map, true, &[], &resolve_trace);
    let syntax_ranges = collect_syntax_ranges(&module);
    let token_classifications =
        build_token_classifications(&tokens, &syntax_ranges, &resolve_trace);

    let (target, mut target_diags) = resolve_target_for_analysis(&module);
    has_error |= target_diags
        .iter()
        .any(|d| matches!(d.severity, Severity::Error));
    all_diags.append(&mut target_diags);

    let tc = typecheck(&module, target, BuildProfile::Debug, source_map);
    has_error |= tc
        .diagnostics
        .iter()
        .any(|d| matches!(d.severity, Severity::Error));
    all_diags.extend(tc.diagnostics.clone());

    build_semantics_output(
        source,
        source_map,
        token_infos,
        &tokens,
        &resolve_trace,
        name_resolution,
        tc.module.as_ref(),
        &tc.types,
        diagnostics_to_editor(source, source_map, &all_diags),
        !has_error,
        syntax_ranges,
        token_classifications,
    )
}

fn analyze_semantics_from_loaded(
    source: &str,
    source_map: Option<&SourceMap>,
    tokens: Vec<Token>,
    token_infos: Vec<TokenInfo>,
    module: &Module,
    diagnostics: Vec<Diagnostic>,
) -> SemanticsAnalysis {
    let mut all_diags = diagnostics;
    let mut has_error = all_diags
        .iter()
        .any(|d| matches!(d.severity, Severity::Error));

    let resolve_trace = NameResolutionTrace::analyze(module, source_map, true);
    let name_resolution = name_resolution_to_editor(source, source_map, true, &[], &resolve_trace);
    let syntax_ranges = collect_syntax_ranges(module);
    let token_classifications =
        build_token_classifications(&tokens, &syntax_ranges, &resolve_trace);

    let (target, mut target_diags) = resolve_target_for_analysis(module);
    has_error |= target_diags
        .iter()
        .any(|d| matches!(d.severity, Severity::Error));
    all_diags.append(&mut target_diags);

    let tc = typecheck(module, target, BuildProfile::Debug, source_map);
    has_error |= tc
        .diagnostics
        .iter()
        .any(|d| matches!(d.severity, Severity::Error));
    all_diags.extend(tc.diagnostics.clone());

    build_semantics_output(
        source,
        source_map,
        token_infos,
        &tokens,
        &resolve_trace,
        name_resolution,
        tc.module.as_ref(),
        &tc.types,
        diagnostics_to_editor(source, source_map, &all_diags),
        !has_error,
        syntax_ranges,
        token_classifications,
    )
}

fn build_semantics_output(
    source: &str,
    source_map: Option<&SourceMap>,
    token_infos: Vec<TokenInfo>,
    tokens: &[Token],
    resolve_trace: &NameResolutionTrace,
    name_resolution: NameResolutionAnalysis,
    hir_module: Option<&HirModule>,
    types: &TypeCtx,
    diagnostics: Vec<EditorDiagnostic>,
    ok: bool,
    syntax_ranges: Vec<SyntaxRangeTrace>,
    mut token_classifications: Vec<TokenClassificationTrace>,
) -> SemanticsAnalysis {
    let syntax_range_infos = syntax_ranges
        .iter()
        .map(|range| syntax_range_to_editor(source, source_map, range))
        .collect::<Vec<_>>();

    let Some(hir_module) = hir_module else {
        let token_classification_infos = token_classifications
            .iter()
            .map(|classification| {
                token_classification_to_editor(source, source_map, classification)
            })
            .collect::<Vec<_>>();
        return SemanticsAnalysis {
            ok: false,
            tokens: token_infos,
            diagnostics,
            expressions: Vec::new(),
            token_semantics: Vec::new(),
            token_hints: Vec::new(),
            syntax_ranges: syntax_range_infos,
            token_classifications: token_classification_infos,
            functions: Vec::new(),
            name_resolution: Some(name_resolution),
            token_resolution: Vec::new(),
        };
    };

    let mut exprs = Vec::<SemanticExprTrace>::new();
    let mut functions = Vec::new();
    for function in &hir_module.functions {
        functions.push(SemanticFunctionInfo {
            name: function.name.clone(),
            range: range_from_span(source, source_map, function.span),
            signature: types.type_to_string(function.func_ty),
        });
        if let nepl_core::hir::HirBody::Block(body) = &function.body {
            for line in &body.lines {
                collect_semantic_expr_from_line(line, &function.name, types, &mut exprs);
            }
        }
    }

    let expressions = exprs
        .iter()
        .map(|expr| SemanticExpressionInfo {
            id: expr.id,
            function_name: expr.function_name.clone(),
            kind: expr.kind,
            range: range_from_span(source, source_map, expr.span),
            inferred_type: expr.ty.clone(),
            parent_id: expr.parent_id,
            argument_ranges: expr
                .arg_spans
                .iter()
                .map(|span| range_from_span(source, source_map, *span))
                .collect(),
        })
        .collect::<Vec<_>>();

    let token_semantics_trace = build_token_semantics(tokens, &exprs, resolve_trace);
    add_typed_callee_token_classifications(
        tokens,
        resolve_trace,
        &token_semantics_trace,
        &mut token_classifications,
    );
    let token_classification_infos = token_classifications
        .iter()
        .map(|classification| token_classification_to_editor(source, source_map, classification))
        .collect::<Vec<_>>();
    let token_semantics = token_semantics_trace
        .iter()
        .map(|item| semantic_token_to_editor(source, source_map, item))
        .collect::<Vec<_>>();
    let (token_resolution, token_hints) = build_token_metadata(
        source,
        source_map,
        &token_semantics_trace,
        resolve_trace,
    );

    SemanticsAnalysis {
        ok,
        tokens: token_infos,
        diagnostics,
        expressions,
        token_semantics,
        token_hints,
        syntax_ranges: syntax_range_infos,
        token_classifications: token_classification_infos,
        functions,
        name_resolution: Some(name_resolution),
        token_resolution,
    }
}

fn build_token_metadata(
    source: &str,
    source_map: Option<&SourceMap>,
    tokens: &[SemanticTokenTrace],
    trace: &NameResolutionTrace,
) -> (Vec<NameReferenceInfo>, Vec<TokenHintInfo>) {
    let mut references = Vec::new();
    let mut hints = Vec::with_capacity(tokens.len());
    for token in tokens {
        let reference = token.reference(trace).map(|name| {
            ref_trace_to_editor(
                source,
                source_map,
                name,
                &trace.defs,
                token.selected_resolved_def_id,
            )
        });
        hints.push(TokenHintInfo {
            token_index: token.token_index,
            inferred_expr_id: token.inferred_expr_id,
            inferred_type: token.inferred_type.clone(),
            expression_range: token.expr_span.map(|span| range_from_span(source, source_map, span)),
            arg_index: token.arg_index,
            arg_range: token.arg_span.map(|span| range_from_span(source, source_map, span)),
            name: reference.as_ref().map(|r| r.name.clone()),
            ref_range: reference.as_ref().map(|r| r.range.clone()),
            resolved_def_id: reference.as_ref().and_then(|r| r.resolved_def_id),
            candidate_def_ids: reference.as_ref().map(|r| r.candidate_def_ids.clone()).unwrap_or_default(),
            resolved_definition: reference.as_ref().and_then(|r| r.resolved_definition.clone()),
            candidate_definitions: reference.as_ref().map(|r| r.candidate_definitions.clone()).unwrap_or_default(),
        });
        if let Some(reference) = reference {
            references.push(reference);
        }
    }
    (references, hints)
}

fn tokens_to_editor(
    source: &str,
    source_map: Option<&SourceMap>,
    tokens: &[Token],
) -> Vec<TokenInfo> {
    tokens
        .iter()
        .map(|token| TokenInfo {
            kind: token_kind_name(&token.kind).to_string(),
            value: token_value(&token.kind),
            debug: format!("{:?}", token.kind),
            range: range_from_span(source, source_map, token.span),
        })
        .collect()
}

fn diagnostics_to_editor(
    source: &str,
    source_map: Option<&SourceMap>,
    diagnostics: &[Diagnostic],
) -> Vec<EditorDiagnostic> {
    diagnostics
        .iter()
        .map(|diagnostic| EditorDiagnostic {
            severity: diagnostic.severity,
            code: diagnostic.code.as_str(),
            code_message: diagnostic.code.message(),
            message: diagnostic.message.clone(),
            notes: diagnostic.notes.clone(),
            helps: diagnostic.helps.clone(),
            range: range_from_span(source, source_map, diagnostic.primary.span),
        })
        .collect()
}

fn empty_name_resolution(
    source: &str,
    source_map: Option<&SourceMap>,
    ok: bool,
    diagnostics: &[Diagnostic],
    warn_shadow: bool,
) -> NameResolutionAnalysis {
    NameResolutionAnalysis {
        ok,
        diagnostics: diagnostics_to_editor(source, source_map, diagnostics),
        definitions: Vec::new(),
        references: Vec::new(),
        shadows: Vec::new(),
        shadow_diagnostics: Vec::new(),
        by_name: BTreeMap::new(),
        policy: NameResolutionPolicy {
            selection: "nearest_scope_first",
            hoist: "fn and non-mut let",
            warn_shadow,
        },
    }
}

fn name_resolution_to_editor(
    source: &str,
    source_map: Option<&SourceMap>,
    ok: bool,
    diagnostics: &[Diagnostic],
    trace: &NameResolutionTrace,
) -> NameResolutionAnalysis {
    let definitions = trace
        .defs
        .iter()
        .map(|definition| def_trace_to_editor(source, source_map, definition))
        .collect::<Vec<_>>();
    let references = trace
        .refs
        .iter()
        .map(|reference| ref_trace_to_editor(source, source_map, reference, &trace.defs, None))
        .collect::<Vec<_>>();
    let shadows = trace
        .shadows
        .iter()
        .map(|shadow| shadow_trace_to_editor(source, source_map, shadow))
        .collect::<Vec<_>>();
    let shadow_diagnostics = trace
        .shadows
        .iter()
        .filter(|shadow| matches!(shadow.severity, "warning" | "info"))
        .map(|shadow| shadow_trace_to_editor(source, source_map, shadow))
        .collect::<Vec<_>>();

    let mut by_name = BTreeMap::<String, NameIndexEntry>::new();
    for definition in &trace.defs {
        by_name
            .entry(definition.name.clone())
            .or_insert_with(|| NameIndexEntry {
                definitions: Vec::new(),
                references: Vec::new(),
            })
            .definitions
            .push(definition.id);
    }
    for (reference_index, reference) in trace.refs.iter().enumerate() {
        by_name
            .entry(reference.name.clone())
            .or_insert_with(|| NameIndexEntry {
                definitions: Vec::new(),
                references: Vec::new(),
            })
            .references
            .push(reference_index);
    }

    NameResolutionAnalysis {
        ok,
        diagnostics: diagnostics_to_editor(source, source_map, diagnostics),
        definitions,
        references,
        shadows,
        shadow_diagnostics,
        by_name,
        policy: NameResolutionPolicy {
            selection: "nearest_scope_first",
            hoist: "fn and non-mut let",
            warn_shadow: trace.warn_shadow,
        },
    }
}

fn def_trace_to_editor(
    source: &str,
    source_map: Option<&SourceMap>,
    definition: &NameDefTrace,
) -> NameDefinitionInfo {
    NameDefinitionInfo {
        id: definition.id,
        name: definition.name.clone(),
        kind: definition.kind,
        range: range_from_span(source, source_map, definition.span),
        scope_depth: definition.scope_depth,
        doc: definition.doc.clone(),
        doc_ast: definition
            .doc
            .as_ref()
            .map(|doc| nepl_core::nm::parse_document(doc)),
    }
}

fn ref_trace_to_editor(
    source: &str,
    source_map: Option<&SourceMap>,
    reference: &NameRefTrace,
    definitions: &[NameDefTrace],
    selected: Option<usize>,
) -> NameReferenceInfo {
    let resolved_def_id = selected.or(reference.resolved_def_id);
    NameReferenceInfo {
        name: reference.name.clone(),
        range: range_from_span(source, source_map, reference.span),
        scope_depth: reference.scope_depth,
        resolved_def_id,
        candidate_def_ids: reference.candidate_def_ids.clone(),
        resolved_definition: resolved_def_id
            .and_then(|id| definitions.get(id))
            .map(|definition| def_trace_to_editor(source, source_map, definition)),
        candidate_definitions: reference
            .candidate_def_ids
            .iter()
            .filter_map(|id| definitions.get(*id))
            .map(|definition| def_trace_to_editor(source, source_map, definition))
            .collect(),
    }
}

fn shadow_trace_to_editor(
    source: &str,
    source_map: Option<&SourceMap>,
    shadow: &NameShadowTrace,
) -> NameShadowInfo {
    NameShadowInfo {
        name: shadow.name.clone(),
        event_kind: shadow.event_kind,
        range: range_from_span(source, source_map, shadow.span),
        scope_depth: shadow.scope_depth,
        selected_def_id: shadow.selected_def_id,
        shadowed_def_ids: shadow.shadowed_def_ids.clone(),
        severity: shadow.severity,
        message: shadow.message.clone(),
    }
}

fn semantic_token_to_editor(
    source: &str,
    source_map: Option<&SourceMap>,
    item: &SemanticTokenTrace,
) -> SemanticTokenInfo {
    let expression_range = item
        .expr_span
        .map(|span| range_from_span(source, source_map, span));
    SemanticTokenInfo {
        token_index: item.token_index,
        inferred_expr_id: item.inferred_expr_id,
        inferred_type: item.inferred_type.clone(),
        expression_range: expression_range.clone(),
        expr_span: expression_range.clone(),
        expr_range: expression_range,
        arg_index: item.arg_index,
        arg_span: item
            .arg_span
            .map(|span| range_from_span(source, source_map, span)),
        arg_range: item
            .arg_span
            .map(|span| range_from_span(source, source_map, span)),
    }
}

fn syntax_range_to_editor(
    source: &str,
    source_map: Option<&SourceMap>,
    item: &SyntaxRangeTrace,
) -> SyntaxRangeInfo {
    SyntaxRangeInfo {
        kind: item.kind,
        role: item.role,
        range: range_from_span(source, source_map, item.span),
        inner_range: item
            .inner_span
            .map(|span| range_from_span(source, source_map, span)),
    }
}

fn token_classification_to_editor(
    source: &str,
    source_map: Option<&SourceMap>,
    item: &TokenClassificationTrace,
) -> TokenClassificationInfo {
    TokenClassificationInfo {
        token_index: item.token_index,
        category: item.category,
        role: item.role,
        range: range_from_span(source, source_map, item.span),
        enclosing_range: range_from_span(source, source_map, item.enclosing_span),
    }
}

fn range_from_span(source: &str, source_map: Option<&SourceMap>, span: Span) -> TextRange {
    let file_id = span.file_id.0;
    let path = source_map.and_then(|map| {
        map.path(span.file_id)
            .map(|path| PathBuf::from(path.as_str()))
    });
    let text = source_map
        .and_then(|map| map.get(span.file_id))
        .unwrap_or(source);

    let start = line_col_in_text(text, span.start);
    let end = line_col_in_text(text, span.end);

    TextRange {
        file_id,
        path,
        start: TextPosition {
            byte: span.start,
            line: start.0,
            column: start.1,
        },
        end: TextPosition {
            byte: span.end,
            line: end.0,
            column: end.1,
        },
    }
}

fn line_col_in_text(source: &str, byte: u32) -> (usize, usize) {
    let mut line = 0usize;
    let mut column = 0usize;
    let mut offset = 0u32;
    for ch in source.bytes() {
        if offset == byte {
            return (line, column);
        }
        offset += 1;
        if ch == b'\n' {
            line += 1;
            column = 0;
        } else {
            column += 1;
        }
    }
    (line, column)
}

fn token_kind_name(kind: &TokenKind) -> &'static str {
    match kind {
        TokenKind::Indent => "Indent",
        TokenKind::Dedent => "Dedent",
        TokenKind::Newline => "Newline",
        TokenKind::Eof => "Eof",
        TokenKind::Colon => "Colon",
        TokenKind::Semicolon => "Semicolon",
        TokenKind::Pipe => "Pipe",
        TokenKind::LParen => "LParen",
        TokenKind::RParen => "RParen",
        TokenKind::Comma => "Comma",
        TokenKind::LAngle => "LAngle",
        TokenKind::RAngle => "RAngle",
        TokenKind::Percent => "Percent",
        TokenKind::Backslash => "Backslash",
        TokenKind::Arrow(_) => "Arrow",
        TokenKind::PathSep => "PathSep",
        TokenKind::At => "At",
        TokenKind::Dot => "Dot",
        TokenKind::Ampersand => "Ampersand",
        TokenKind::Star => "Star",
        TokenKind::Minus => "Minus",
        TokenKind::Equals => "Equals",
        TokenKind::Ident(_) => "Ident",
        TokenKind::IntLiteral(_) => "IntLiteral",
        TokenKind::FloatLiteral(_) => "FloatLiteral",
        TokenKind::BoolLiteral(_) => "BoolLiteral",
        TokenKind::CharLiteral(_) => "CharLiteral",
        TokenKind::StringLiteral(_) => "StringLiteral",
        TokenKind::UnitLiteral => "UnitLiteral",
        TokenKind::VoidMarker => "VoidMarker",
        TokenKind::KwFn => "KwFn",
        TokenKind::KwLet => "KwLet",
        TokenKind::KwMut => "KwMut",
        TokenKind::KwNoShadow => "KwNoShadow",
        TokenKind::KwSet => "KwSet",
        TokenKind::KwIf => "KwIf",
        TokenKind::KwWhile => "KwWhile",
        TokenKind::KwCond => "KwCond",
        TokenKind::KwThen => "KwThen",
        TokenKind::KwElse => "KwElse",
        TokenKind::KwDo => "KwDo",
        TokenKind::KwStruct => "KwStruct",
        TokenKind::KwEnum => "KwEnum",
        TokenKind::KwMatch => "KwMatch",
        TokenKind::KwTrait => "KwTrait",
        TokenKind::KwImpl => "KwImpl",
        TokenKind::KwFor => "KwFor",
        TokenKind::KwPub => "KwPub",
        TokenKind::KwBlock => "KwBlock",
        TokenKind::KwTuple => "KwTuple",
        TokenKind::KwMlstr => "KwMlstr",
        TokenKind::DirEntry(_) => "DirEntry",
        TokenKind::DirTarget(_) => "DirTarget",
        TokenKind::DirImport(_) => "DirImport",
        TokenKind::DirUse(_) => "DirUse",
        TokenKind::DirTest => "DirTest",
        TokenKind::DirIfTarget(_) => "DirIfTarget",
        TokenKind::DirIfProfile(_) => "DirIfProfile",
        TokenKind::DirCapability(_) => "DirCapability",
        TokenKind::DirWasm => "DirWasm",
        TokenKind::DirLlvmIr => "DirLlvmIr",
        TokenKind::DirIndentWidth(_) => "DirIndentWidth",
        TokenKind::DirInclude(_) => "DirInclude",
        TokenKind::DirExtern { .. } => "DirExtern",
        TokenKind::DirIntrinsic => "DirIntrinsic",
        TokenKind::DirPrelude(_) => "DirPrelude",
        TokenKind::DirNoPrelude => "DirNoPrelude",
        TokenKind::WasmText(_) => "WasmText",
        TokenKind::LlvmIrText(_) => "LlvmIrText",
        TokenKind::MlstrLine(_) => "MlstrLine",
        TokenKind::DocComment(_) => "DocComment",
    }
}

fn token_value(kind: &TokenKind) -> Option<String> {
    match kind {
        TokenKind::Ident(value)
        | TokenKind::IntLiteral(value)
        | TokenKind::FloatLiteral(value)
        | TokenKind::StringLiteral(value)
        | TokenKind::DirEntry(value)
        | TokenKind::DirTarget(value)
        | TokenKind::DirImport(value)
        | TokenKind::DirUse(value)
        | TokenKind::DirIfTarget(value)
        | TokenKind::DirIfProfile(value)
        | TokenKind::DirCapability(value)
        | TokenKind::DirInclude(value)
        | TokenKind::DirPrelude(value)
        | TokenKind::WasmText(value)
        | TokenKind::LlvmIrText(value)
        | TokenKind::MlstrLine(value)
        | TokenKind::DocComment(value) => Some(value.clone()),
        TokenKind::BoolLiteral(value) => Some(value.to_string()),
        TokenKind::CharLiteral(value) => Some(value.to_string()),
        TokenKind::Arrow(effect) => Some(format!("{:?}", effect)),
        TokenKind::DirIndentWidth(value) => Some(value.to_string()),
        TokenKind::DirExtern {
            vis,
            module,
            name,
            func,
            signature,
        } => Some(format!(
            "vis={vis:?}, module={module}, name={name}, func={func}, signature={signature}"
        )),
        _ => None,
    }
}

fn best_ref_for_token<'a>(
    trace: &'a NameResolutionTrace,
    token_span: Span,
) -> Option<&'a NameRefTrace> {
    let mut best: Option<&NameRefTrace> = None;
    for reference in &trace.refs {
        if span_contains(reference.span, token_span) {
            if let Some(prev) = best {
                if span_width(reference.span) < span_width(prev.span) {
                    best = Some(reference);
                }
            } else {
                best = Some(reference);
            }
        }
    }
    best
}

fn span_contains(outer: Span, inner: Span) -> bool {
    outer.file_id == inner.file_id && outer.start <= inner.start && inner.end <= outer.end
}

fn span_width(span: Span) -> usize {
    span.end.saturating_sub(span.start) as usize
}

fn is_precise_span(span: Span) -> bool {
    span != Span::dummy() && span.end >= span.start
}

fn push_type_syntax_range(
    output: &mut Vec<SyntaxRangeTrace>,
    role: &'static str,
    span: Span,
    inner_span: Option<Span>,
) {
    if !is_precise_span(span) {
        return;
    }
    output.push(SyntaxRangeTrace {
        kind: "type_expression",
        role,
        span,
        inner_span,
    });
}

fn collect_type_expr_syntax(output: &mut Vec<SyntaxRangeTrace>, ty: &TypeExpr, role: &'static str) {
    let span = ty.span();
    if is_precise_span(span) {
        push_type_syntax_range(output, role, span, Some(span));
    }
    match ty.as_unspanned() {
        TypeExpr::Apply(base, args) => {
            collect_type_expr_syntax(output, base, "type_constructor");
            for arg in args {
                collect_type_expr_syntax(output, arg, "type_argument");
            }
        }
        TypeExpr::Boxed(inner) => {
            collect_type_expr_syntax(output, inner, "boxed_type_inner");
        }
        TypeExpr::Reference(inner, _) => {
            collect_type_expr_syntax(output, inner, "reference_type_inner");
        }
        TypeExpr::Tuple(items) => {
            for item in items {
                collect_type_expr_syntax(output, item, "tuple_type_item");
            }
        }
        TypeExpr::Function { params, result, .. } => {
            for param in params {
                collect_type_expr_syntax(output, param, "function_type_parameter");
            }
            collect_type_expr_syntax(output, result, "function_type_result");
        }
        TypeExpr::Unit
        | TypeExpr::I32
        | TypeExpr::U8
        | TypeExpr::F32
        | TypeExpr::Bool
        | TypeExpr::Char
        | TypeExpr::Never
        | TypeExpr::Str
        | TypeExpr::Label(_)
        | TypeExpr::Named(_) => {}
        TypeExpr::Spanned(_, _) => unreachable!("as_unspanned removes Spanned wrappers"),
    }
}

fn collect_type_params_syntax(output: &mut Vec<SyntaxRangeTrace>, params: &[TypeParam]) {
    for param in params {
        for bound in &param.bounds {
            collect_trait_ref_syntax(output, bound);
        }
    }
}

fn collect_trait_ref_syntax(output: &mut Vec<SyntaxRangeTrace>, trait_ref: &TraitRef) {
    for arg in &trait_ref.args {
        collect_type_expr_syntax(output, arg, "trait_bound_type_argument");
    }
}

fn collect_fn_syntax_ranges(output: &mut Vec<SyntaxRangeTrace>, definition: &FnDef) {
    collect_type_params_syntax(output, &definition.type_params);
    collect_type_expr_syntax(output, &definition.signature, "function_signature");
    if let FnBody::Parsed(body) = &definition.body {
        collect_block_syntax_ranges(output, body);
    }
}

fn collect_prefix_expr_syntax_ranges(output: &mut Vec<SyntaxRangeTrace>, expr: &PrefixExpr) {
    for item in &expr.items {
        match item {
            PrefixItem::TypeAnnotation(ty, span) => {
                let inner = ty.span();
                output.push(SyntaxRangeTrace {
                    kind: "type_annotation",
                    role: "prefix_type_annotation",
                    span: *span,
                    inner_span: if is_precise_span(inner) {
                        Some(inner)
                    } else {
                        None
                    },
                });
                collect_type_expr_syntax(output, ty, "prefix_type_annotation_inner");
            }
            PrefixItem::Block(block, _) => {
                collect_block_syntax_ranges(output, block);
            }
            PrefixItem::Match(match_expr, _) => {
                collect_prefix_expr_syntax_ranges(output, &match_expr.scrutinee);
                for arm in &match_expr.arms {
                    collect_block_syntax_ranges(output, &arm.body);
                }
            }
            PrefixItem::Tuple(items, _) => {
                for item in items {
                    collect_prefix_expr_syntax_ranges(output, item);
                }
            }
            PrefixItem::Group(inner, _) => {
                collect_prefix_expr_syntax_ranges(output, inner);
            }
            PrefixItem::Intrinsic(intrinsic, _) => {
                for ty in &intrinsic.type_args {
                    collect_type_expr_syntax(output, ty, "intrinsic_type_argument");
                }
                for arg in &intrinsic.args {
                    collect_prefix_expr_syntax_ranges(output, arg);
                }
            }
            PrefixItem::Symbol(_) | PrefixItem::Literal(_, _) | PrefixItem::Pipe(_) => {}
        }
    }
}

fn collect_directive_syntax_ranges(output: &mut Vec<SyntaxRangeTrace>, directive: &Directive) {
    if let Directive::Extern { signature, .. } = directive {
        collect_type_expr_syntax(output, signature, "extern_signature");
    }
}

fn collect_stmt_syntax_ranges(output: &mut Vec<SyntaxRangeTrace>, stmt: &Stmt) {
    match stmt {
        Stmt::Directive(directive) => collect_directive_syntax_ranges(output, directive),
        Stmt::FnDef(definition) => collect_fn_syntax_ranges(output, definition),
        Stmt::StructDef(definition) => {
            collect_type_params_syntax(output, &definition.type_params);
            for (_, ty) in &definition.fields {
                collect_type_expr_syntax(output, ty, "struct_field_type");
            }
        }
        Stmt::EnumDef(definition) => {
            collect_type_params_syntax(output, &definition.type_params);
            for variant in &definition.variants {
                if let Some(payload) = &variant.payload {
                    collect_type_expr_syntax(output, payload, "enum_payload_type");
                }
            }
        }
        Stmt::Trait(definition) => {
            collect_type_params_syntax(output, &definition.type_params);
            for method in &definition.methods {
                collect_fn_syntax_ranges(output, method);
            }
        }
        Stmt::Impl(definition) => {
            collect_type_params_syntax(output, &definition.type_params);
            if let Some(trait_ref) = &definition.trait_ref {
                collect_trait_ref_syntax(output, trait_ref);
            }
            collect_type_expr_syntax(output, &definition.target_ty, "impl_target_type");
            for method in &definition.methods {
                collect_fn_syntax_ranges(output, method);
            }
        }
        Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) => {
            collect_prefix_expr_syntax_ranges(output, expr);
        }
        Stmt::FnAlias(_) | Stmt::Wasm(_) | Stmt::LlvmIr(_) => {}
    }
}

fn collect_block_syntax_ranges(output: &mut Vec<SyntaxRangeTrace>, block: &Block) {
    for stmt in &block.items {
        collect_stmt_syntax_ranges(output, stmt);
    }
}

fn collect_syntax_ranges(module: &Module) -> Vec<SyntaxRangeTrace> {
    let mut output = Vec::new();
    for directive in &module.directives {
        collect_directive_syntax_ranges(&mut output, directive);
    }
    collect_block_syntax_ranges(&mut output, &module.root);
    output
}

fn type_syntax_token_can_be_classified(kind: &TokenKind) -> bool {
    match kind {
        TokenKind::KwFn
        | TokenKind::KwMut
        | TokenKind::Ident(_)
        | TokenKind::UnitLiteral
        | TokenKind::VoidMarker
        | TokenKind::Percent
        | TokenKind::Ampersand
        | TokenKind::Star
        | TokenKind::PathSep
        | TokenKind::Arrow(_)
        | TokenKind::LAngle
        | TokenKind::RAngle
        | TokenKind::LParen
        | TokenKind::RParen
        | TokenKind::Comma
        | TokenKind::Dot => true,
        _ => false,
    }
}

fn type_syntax_category_for_token(kind: &TokenKind, role: &str) -> Option<&'static str> {
    match kind {
        TokenKind::KwFn => Some("type-constructor"),
        TokenKind::KwMut => Some("keyword"),
        TokenKind::Ident(value) if value == "impure" => Some("type-constructor"),
        TokenKind::Ident(_) if role == "type_constructor" => Some("type-constructor"),
        TokenKind::Ident(_) => Some("type"),
        TokenKind::UnitLiteral => Some("literal-unit"),
        TokenKind::VoidMarker => Some("literal-void"),
        TokenKind::Percent
        | TokenKind::Ampersand
        | TokenKind::Star
        | TokenKind::PathSep
        | TokenKind::Arrow(_) => Some("operator"),
        TokenKind::LAngle
        | TokenKind::RAngle
        | TokenKind::LParen
        | TokenKind::RParen
        | TokenKind::Comma
        | TokenKind::Dot => Some("punctuation"),
        _ => None,
    }
}

fn lexical_category_for_token(kind: &TokenKind) -> Option<(&'static str, &'static str)> {
    match kind {
        TokenKind::KwFn
        | TokenKind::KwLet
        | TokenKind::KwMut
        | TokenKind::KwNoShadow
        | TokenKind::KwSet
        | TokenKind::KwIf
        | TokenKind::KwWhile
        | TokenKind::KwCond
        | TokenKind::KwThen
        | TokenKind::KwElse
        | TokenKind::KwDo
        | TokenKind::KwStruct
        | TokenKind::KwEnum
        | TokenKind::KwMatch
        | TokenKind::KwTrait
        | TokenKind::KwImpl
        | TokenKind::KwFor
        | TokenKind::KwPub
        | TokenKind::KwBlock
        | TokenKind::KwTuple
        | TokenKind::KwMlstr
        | TokenKind::At => Some(("keyword", "keyword")),
        TokenKind::Ident(value) if value == "impure" || value == "as" => {
            Some(("keyword", "keyword"))
        }
        TokenKind::StringLiteral(_) | TokenKind::MlstrLine(_) => {
            Some(("literal-string", "string_literal"))
        }
        TokenKind::CharLiteral(_) => Some(("literal-char", "char_literal")),
        TokenKind::IntLiteral(_) | TokenKind::FloatLiteral(_) => {
            Some(("literal-number", "number_literal"))
        }
        TokenKind::BoolLiteral(_) => Some(("literal-bool", "bool_literal")),
        TokenKind::UnitLiteral => Some(("literal-unit", "unit_literal")),
        TokenKind::VoidMarker => Some(("literal-void", "zero_arg_void_marker")),
        TokenKind::Percent
        | TokenKind::Backslash
        | TokenKind::Ampersand
        | TokenKind::Star
        | TokenKind::Minus
        | TokenKind::Equals
        | TokenKind::Pipe
        | TokenKind::PathSep
        | TokenKind::Arrow(_) => Some(("operator", "operator")),
        TokenKind::Colon
        | TokenKind::Semicolon
        | TokenKind::Comma
        | TokenKind::LAngle
        | TokenKind::RAngle
        | TokenKind::LParen
        | TokenKind::RParen
        | TokenKind::Dot => Some(("punctuation", "punctuation")),
        TokenKind::DocComment(_) => Some(("comment", "doc_comment")),
        _ => None,
    }
}

fn category_for_definition_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "fn" | "fn_alias" => Some("function"),
        "struct" | "enum" | "trait" => Some("type"),
        "let_hoisted" => Some("constant"),
        "let_mut" | "param" | "match_bind" => Some("variable"),
        _ => None,
    }
}

fn role_for_definition_kind(kind: &str) -> &'static str {
    match kind {
        "fn" => "function_name",
        "fn_alias" => "function_alias_name",
        "struct" => "struct_name",
        "enum" => "enum_name",
        "trait" => "trait_name",
        "let_hoisted" => "constant_name",
        "let_mut" => "mutable_variable_name",
        "param" => "parameter_name",
        "match_bind" => "match_binding_name",
        _ => "name",
    }
}

fn significant_token_before(tokens: &[Token], index: usize) -> Option<&Token> {
    tokens[..index].iter().rev().find(|token| {
        !matches!(
            token.kind,
            TokenKind::Indent | TokenKind::Dedent | TokenKind::Newline | TokenKind::Eof
        )
    })
}

fn is_uppercase_identifier(value: &str) -> bool {
    value
        .chars()
        .next()
        .map(|ch| ch.is_ascii_uppercase())
        .unwrap_or(false)
}

fn inferred_path_category_for_token(
    tokens: &[Token],
    token_index: usize,
    token: &Token,
) -> Option<(&'static str, &'static str)> {
    let TokenKind::Ident(value) = &token.kind else {
        return None;
    };
    let prev_is_path_sep = significant_token_before(tokens, token_index)
        .map(|prev| matches!(prev.kind, TokenKind::PathSep))
        .unwrap_or(false);
    if token_is_path_namespace_segment(tokens, token_index) {
        return Some(("namespace", "path_namespace_name"));
    }
    if prev_is_path_sep {
        return Some(("constant", "path_member_name"));
    }
    if is_uppercase_identifier(value) {
        return Some(("type", "uppercase_type_name"));
    }
    None
}

fn classification_priority(category: &str, role: &str) -> u8 {
    match category {
        "function" | "variable" | "constant" if role != "path_member_name" => 90,
        "namespace" => 85,
        "type-constructor" => 80,
        "type" if role != "uppercase_type_name" && role != "path_namespace_name" => 80,
        "keyword" => 70,
        "operator" => 60,
        "punctuation" => 50,
        "literal-unit" if role != "unit_literal" => 45,
        "literal-void" => 45,
        "literal-unit" | "literal-string" | "literal-char" | "literal-number" | "literal-bool" => {
            40
        }
        "type" | "constant" => 35,
        _ => 20,
    }
}

fn set_best_token_classification(
    best: &mut [Option<(u8, TokenClassificationTrace)>],
    token_index: usize,
    category: &'static str,
    role: &'static str,
    span: Span,
    enclosing_span: Span,
) {
    let priority = classification_priority(category, role);
    let next = TokenClassificationTrace {
        token_index,
        category,
        role,
        span,
        enclosing_span,
    };
    match &best[token_index] {
        Some((prev_priority, _)) if *prev_priority >= priority => {}
        _ => best[token_index] = Some((priority, next)),
    }
}

fn build_token_classifications(
    tokens: &[Token],
    syntax_ranges: &[SyntaxRangeTrace],
    resolve_trace: &NameResolutionTrace,
) -> Vec<TokenClassificationTrace> {
    let mut best: Vec<Option<(u8, TokenClassificationTrace)>> = vec![None; tokens.len()];

    for (token_index, token) in tokens.iter().enumerate() {
        if let Some((category, role)) = lexical_category_for_token(&token.kind) {
            set_best_token_classification(
                &mut best,
                token_index,
                category,
                role,
                token.span,
                token.span,
            );
        }
        if let Some((category, role)) = inferred_path_category_for_token(tokens, token_index, token)
        {
            set_best_token_classification(
                &mut best,
                token_index,
                category,
                role,
                token.span,
                token.span,
            );
        }

        if !type_syntax_token_can_be_classified(&token.kind) {
            continue;
        }
        let mut best_range: Option<&SyntaxRangeTrace> = None;
        for range in syntax_ranges {
            let classification_span = match token.kind {
                TokenKind::Percent => range.span,
                _ => range.inner_span.unwrap_or(range.span),
            };
            let contains = span_contains(classification_span, token.span);
            if !contains {
                continue;
            }
            if let Some(prev) = best_range {
                if span_width(range.span) < span_width(prev.span) {
                    best_range = Some(range);
                }
            } else {
                best_range = Some(range);
            }
        }
        if let Some(range) = best_range {
            let Some(category) = type_syntax_category_for_token(&token.kind, range.role) else {
                continue;
            };
            set_best_token_classification(
                &mut best,
                token_index,
                category,
                range.role,
                token.span,
                range.span,
            );
        }
    }

    for (token_index, token) in tokens.iter().enumerate() {
        if !matches!(token.kind, TokenKind::Ident(_)) {
            continue;
        }
        for definition in &resolve_trace.defs {
            if span_contains(definition.span, token.span) {
                if let Some(category) = category_for_definition_kind(definition.kind) {
                    set_best_token_classification(
                        &mut best,
                        token_index,
                        category,
                        role_for_definition_kind(definition.kind),
                        token.span,
                        definition.span,
                    );
                }
            }
        }
        if token_is_path_namespace_segment(tokens, token_index) {
            continue;
        }
        if let Some(reference) = best_ref_for_token(resolve_trace, token.span) {
            if let Some(definition) = reference
                .resolved_def_id
                .and_then(|id| resolve_trace.defs.get(id))
            {
                if let Some(category) = category_for_definition_kind(definition.kind) {
                    set_best_token_classification(
                        &mut best,
                        token_index,
                        category,
                        role_for_definition_kind(definition.kind),
                        token.span,
                        reference.span,
                    );
                }
            }
        }
    }

    best.into_iter()
        .filter_map(|entry| entry.map(|(_, classification)| classification))
        .collect()
}

fn build_lexical_token_classifications(tokens: &[Token]) -> Vec<TokenClassificationTrace> {
    let resolve_trace = NameResolutionTrace::default();
    build_token_classifications(tokens, &[], &resolve_trace)
}

fn upsert_token_classification(
    output: &mut Vec<TokenClassificationTrace>,
    classification: TokenClassificationTrace,
) {
    let next_priority = classification_priority(classification.category, classification.role);
    if let Some(existing) = output
        .iter_mut()
        .find(|item| item.token_index == classification.token_index)
    {
        let existing_priority = classification_priority(existing.category, existing.role);
        if next_priority >= existing_priority {
            *existing = classification;
        }
        return;
    }
    output.push(classification);
}

fn add_typed_callee_token_classifications(
    tokens: &[Token],
    resolve_trace: &NameResolutionTrace,
    semantics: &[SemanticTokenTrace],
    output: &mut Vec<TokenClassificationTrace>,
) {
    for (token_index, token) in tokens.iter().enumerate() {
        if !matches!(token.kind, TokenKind::Ident(_)) {
            continue;
        }
        let Some(definition) =
            semantics[token_index].selected_resolved_def_id
                .and_then(|id| resolve_trace.defs.get(id))
        else {
            continue;
        };
        let Some(category) = category_for_definition_kind(definition.kind) else {
            continue;
        };
        upsert_token_classification(
            output,
            TokenClassificationTrace {
                token_index,
                category,
                role: role_for_definition_kind(definition.kind),
                span: token.span,
                enclosing_span: token.span,
            },
        );
    }
}

fn resolve_target_for_analysis(module: &Module) -> (CompileTarget, Vec<Diagnostic>) {
    let mut found: Option<(CompileTarget, Span)> = None;
    let mut saw_target_directive = false;
    let mut diagnostics = Vec::new();

    for directive in &module.directives {
        if let Directive::Target { target, span } = directive {
            saw_target_directive = true;
            let parsed = parse_target_name(target);
            if let Some(target) = parsed {
                if let Some((_, prev_span)) = found {
                    diagnostics.push(
                        loader_error(
                            LoaderDiagnosticCode::TargetMultipleDirective,
                            "multiple #target directives are not allowed",
                            *span,
                        )
                        .with_secondary_label(prev_span, Some("previous #target here".into())),
                    );
                } else {
                    found = Some((target, *span));
                }
            } else {
                diagnostics.push(loader_error(
                    LoaderDiagnosticCode::TargetUnknown,
                    "unknown target in #target",
                    *span,
                ));
            }
        }
    }

    if !saw_target_directive {
        for item in &module.root.items {
            if let Stmt::Directive(Directive::Target { target, span }) = item {
                let parsed = parse_target_name(target);
                if let Some(target) = parsed {
                    if let Some((_, prev_span)) = found {
                        diagnostics.push(
                            loader_error(
                                LoaderDiagnosticCode::TargetMultipleDirective,
                                "multiple #target directives are not allowed",
                                *span,
                            )
                            .with_secondary_label(prev_span, Some("previous #target here".into())),
                        );
                    } else {
                        found = Some((target, *span));
                    }
                } else {
                    diagnostics.push(loader_error(
                        LoaderDiagnosticCode::TargetUnknown,
                        "unknown target in #target",
                        *span,
                    ));
                }
            }
        }
    }

    (
        found
            .map(|(target, _)| target)
            .unwrap_or(CompileTarget::Wasm),
        diagnostics,
    )
}

fn loader_error(code: LoaderDiagnosticCode, message: impl Into<String>, span: Span) -> Diagnostic {
    Diagnostic::error_with_code(DiagnosticCode::Loader(code), message, span)
}

fn parse_target_name(target: &str) -> Option<CompileTarget> {
    match target {
        "wasm" | "core" => Some(CompileTarget::Wasm),
        "wasi" | "std" => Some(CompileTarget::Wasi),
        "llvm" => Some(CompileTarget::Llvm),
        _ => None,
    }
}

pub fn default_stdlib_root(repo_root: impl AsRef<Path>) -> PathBuf {
    repo_root.as_ref().join("stdlib")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lex_analysis_reports_doc_comment_token() {
        let source = "//: adds numbers\nfn add <(i32,i32)->i32> (a,b):\n    add a b;\n";
        let analysis = analyze_lex(source);
        assert!(analysis.ok);
        assert!(analysis
            .tokens
            .iter()
            .any(|token| token.kind == "DocComment"));
    }

    #[test]
    fn semantics_analysis_reports_hover_doc_and_type() {
        let source = r#"#no_prelude
//: adds one
fn inc <(i32)->i32> (x):
    x

fn main <()->i32> ():
    inc 41
"#;
        let analysis = analyze_semantics(source);
        assert!(analysis.ok, "{:?}", analysis.diagnostics);
        let resolved = analysis
            .token_hints
            .iter()
            .find(|hint| hint.name.as_deref() == Some("inc") && hint.resolved_definition.is_some())
            .and_then(|hint| hint.resolved_definition.clone())
            .expect("resolved definition for inc");
        assert_eq!(resolved.doc.as_deref(), Some("adds one"));
        assert!(resolved.doc_ast.is_some());
        assert!(analysis
            .token_semantics
            .iter()
            .any(|item| item.inferred_type.as_deref() == Some("i32")));
    }

    #[test]
    fn token_hints_and_definition_jump_follow_the_typechecked_overload() {
        let source = r#"#no_prelude
//: integer
fn pick %fn i32 i32 \x:
    x
//: boolean
fn pick %fn bool bool \x:
    x
fn run %fn fn i32 i32 i32 \f:
    f 7
fn main %fn void i32 \void:
    let _ pick true
    let _ pick 1
    let _ 2 |> pick
    run @pick
"#;
        let analysis = analyze_semantics(source);
        assert!(analysis.ok, "{:?}", analysis.diagnostics);
        let expected = ["boolean", "integer", "integer", "integer"];
        let refs: Vec<_> = analysis.token_resolution.iter().filter(|r| r.name == "pick").collect();
        let hints: Vec<_> = analysis.token_hints.iter().filter(|h| h.name.as_deref() == Some("pick")).collect();
        assert_eq!(refs.len(), expected.len());
        assert_eq!(hints.len(), expected.len());
        for ((reference, hint), doc) in refs.iter().zip(&hints).zip(expected) {
            let def = reference.resolved_definition.as_ref().unwrap();
            assert_eq!(def.doc.as_deref(), Some(doc));
            assert_eq!(reference.resolved_def_id, hint.resolved_def_id);
            assert_eq!(hint.resolved_definition.as_ref(), Some(def));
            assert_eq!(reference.candidate_definitions.len(), 2);
            assert_eq!(reference.candidate_def_ids, hint.candidate_def_ids);
        }
    }

    #[test]
    fn loaded_name_resolution_keeps_cross_file_path() {
        let entry_path = PathBuf::from("/workspace/main.nepl");
        let source = r#"#no_prelude
#import "dep" as *

fn main <()->i32> ():
    dep_value
"#;
        let mut provider = |path: &PathBuf| -> Result<String, LoaderError> {
            if path.ends_with("dep.nepl") {
                Ok("#no_prelude\n//: from dep\npub fn dep_value %fn void i32 \\void:\n    7\n".to_string())
            } else {
                Err(LoaderError::Io(format!(
                    "missing source: {}",
                    path.display()
                )))
            }
        };
        let loaded = load_inline_module_with_provider("/stdlib", entry_path, source, &mut provider)
            .expect("load module with provider");
        let analysis =
            analyze_loaded_name_resolution(source, &loaded, NameResolutionOptions::default());
        let reference = analysis
            .references
            .iter()
            .find(|reference| {
                reference.name == "dep_value" && reference.resolved_definition.is_some()
            })
            .expect("resolved dep_value");
        let resolved = reference
            .resolved_definition
            .clone()
            .expect("resolved definition");
        assert_eq!(resolved.doc.as_deref(), Some("from dep"));
        assert!(resolved.range.path.is_some());
    }

    #[test]
    fn target_directive_diagnostics_keep_loader_codes() {
        let unknown =
            analyze_semantics("#target nope\n#no_prelude\nfn main <()->i32> ():\n    0\n");
        assert!(
            unknown
                .diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic.code == "loader.target.unknown"
                        && diagnostic.code_message == "unknown target in #target"
                })
                .count()
                == 1,
            "{:?}",
            unknown.diagnostics
        );

        let duplicate = analyze_semantics(
            "#target wasm\n#target wasi\n#no_prelude\nfn main <()->i32> ():\n    0\n",
        );
        assert!(
            duplicate.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == "loader.target.multiple_directive"
                    && diagnostic.code_message == "multiple #target directives are not allowed"
            }),
            "{:?}",
            duplicate.diagnostics
        );
    }
}
