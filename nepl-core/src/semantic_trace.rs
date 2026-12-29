//! 型検査で選択した定義と HIR の式を、エディタと Web 版の各トークンに対応付ける。

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::hir::{FuncRef, HirBlock, HirExpr, HirExprKind, HirLine};
use crate::lexer::{Token, TokenKind};
use crate::name_trace::{NameRefTrace, NameResolutionTrace};
use crate::resolve::DefId;
use crate::span::Span;
use crate::types::TypeCtx;

#[derive(Clone)]
pub struct SemanticExprTrace {
    pub id: usize,
    pub function_name: String,
    pub kind: &'static str,
    pub span: Span,
    pub ty: String,
    pub parent_id: Option<usize>,
    pub arg_spans: Vec<Span>,
    callee_def_id: Option<DefId>,
}

#[derive(Clone)]
pub struct SemanticTokenTrace {
    pub token_index: usize,
    pub inferred_expr_id: Option<usize>,
    pub inferred_type: Option<String>,
    pub expr_span: Option<Span>,
    pub arg_index: Option<usize>,
    pub arg_span: Option<Span>,
    reference_index: Option<usize>,
    pub selected_resolved_def_id: Option<usize>,
}

impl SemanticTokenTrace {
    pub fn reference<'a>(&self, trace: &'a NameResolutionTrace) -> Option<&'a NameRefTrace> {
        trace.refs.get(self.reference_index?)
    }
}

/// ファイルごとに字句の開始位置と元の添字を保持する。同じ開始位置の字句も区別する。
pub struct TokenIndex<'a> {
    tokens: &'a [Token],
    positions: BTreeMap<u32, Vec<(u32, usize)>>,
}

impl<'a> TokenIndex<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        // 改行やインデントが直前の識別子の終端と一致しても、その識別子に含めない。
        Self::matching(tokens, |token| token.span.start < token.span.end)
    }

    /// 対象の字句だけを登録する。除外した字句の分だけ添字を詰める操作は行わない。
    pub fn matching(tokens: &'a [Token], include: impl Fn(&Token) -> bool) -> Self {
        let mut positions = BTreeMap::<u32, Vec<(u32, usize)>>::new();
        for (i, token) in tokens.iter().enumerate() {
            if include(token) {
                positions
                    .entry(token.span.file_id.0)
                    .or_default()
                    .push((token.span.start, i));
            }
        }
        for entries in positions.values_mut() {
            entries.sort_unstable();
        }
        Self { tokens, positions }
    }

    /// 指定された範囲に完全に含まれる字句を開始位置と添字の順に列挙する。
    /// 空の字句を登録した場合は、終端にある空の字句も範囲に含める。
    pub fn within(&self, span: Span) -> impl Iterator<Item = usize> + '_ {
        let items = self
            .positions
            .get(&span.file_id.0)
            .map_or(&[][..], Vec::as_slice);
        let first = items.partition_point(|&(start, _)| start < span.start);
        items[first..]
            .iter()
            .take_while(move |&&(start, _)| start <= span.end)
            .filter_map(move |&(_, i)| (self.tokens[i].span.end <= span.end).then_some(i))
    }
}

#[derive(Clone, Default)]
struct TokenMatch {
    reference: Option<(Span, usize)>,
    expr: Option<(Span, usize)>,
    arg: Option<(Span, usize)>,
    callee: Option<(Span, usize)>,
}

fn keep_innermost(slot: &mut Option<(Span, usize)>, span: Span, id: usize) {
    if slot.is_none_or(|(previous, _)| span_width(span) < span_width(previous)) {
        *slot = Some((span, id));
    }
}

pub fn build_token_semantics(
    tokens: &[Token],
    exprs: &[SemanticExprTrace],
    trace: &NameResolutionTrace,
) -> Vec<SemanticTokenTrace> {
    let positions = TokenIndex::new(tokens);
    let mut hits = vec![TokenMatch::default(); tokens.len()];
    for (id, reference) in trace.refs.iter().enumerate() {
        for i in positions.within(reference.span) {
            if matches!(tokens[i].kind, TokenKind::Ident(_))
                && !token_is_path_namespace_segment(tokens, i)
            {
                keep_innermost(&mut hits[i].reference, reference.span, id);
            }
        }
    }

    let ids: BTreeMap<_, _> = trace
        .defs
        .iter()
        .filter_map(|d| Some((d.def_id?, d.id)))
        .collect();
    for expr in exprs {
        let callee = expr.callee_def_id.and_then(|id| ids.get(&id).copied());
        for i in positions.within(expr.span) {
            keep_innermost(&mut hits[i].expr, expr.span, expr.id);
            if let (Some(def), Some((_, reference))) = (callee, hits[i].reference) {
                // パイプの左辺と入れ子の呼び出しの引数には、外側の呼び出し先を割り当てない。
                if trace.refs[reference].candidate_def_ids.contains(&def)
                    && !expr
                        .arg_spans
                        .iter()
                        .any(|span| span_contains(*span, tokens[i].span))
                {
                    keep_innermost(&mut hits[i].callee, expr.span, def);
                }
            }
        }
        for (arg_index, &span) in expr.arg_spans.iter().enumerate() {
            for i in positions.within(span) {
                keep_innermost(&mut hits[i].arg, span, arg_index);
            }
        }
    }
    hits.into_iter()
        .enumerate()
        .map(|(token_index, hit)| SemanticTokenTrace {
            token_index,
            inferred_expr_id: hit.expr.map(|(_, id)| id),
            inferred_type: hit.expr.map(|(_, id)| exprs[id].ty.clone()),
            expr_span: hit.expr.map(|(span, _)| span),
            arg_index: hit.arg.map(|(_, index)| index),
            arg_span: hit.arg.map(|(span, _)| span),
            reference_index: hit.reference.map(|(_, id)| id),
            selected_resolved_def_id: hit.callee.map(|(_, id)| id),
        })
        .collect()
}

fn span_contains(outer: Span, inner: Span) -> bool {
    outer.file_id == inner.file_id && outer.start <= inner.start && inner.end <= outer.end
}

fn span_width(span: Span) -> usize {
    span.end.saturating_sub(span.start) as usize
}

fn significant_token_after(tokens: &[Token], index: usize) -> Option<&Token> {
    tokens[index.saturating_add(1)..].iter().find(|token| {
        !matches!(
            token.kind,
            TokenKind::Indent | TokenKind::Dedent | TokenKind::Newline | TokenKind::Eof
        )
    })
}

/// 修飾名の末尾の識別子だけを、呼び出す関数の名前として扱う。
pub fn token_is_path_namespace_segment(tokens: &[Token], token_index: usize) -> bool {
    significant_token_after(tokens, token_index)
        .map(|next| matches!(next.kind, TokenKind::PathSep))
        .unwrap_or(false)
}

fn callee_def_id(callee: &FuncRef) -> Option<DefId> {
    match callee {
        FuncRef::User(_, _, def_id) => *def_id,
        FuncRef::Builtin(_) | FuncRef::Trait { .. } => None,
    }
}

fn hir_kind_name(kind: &HirExprKind) -> &'static str {
    match kind {
        HirExprKind::LiteralI32(_) => "LiteralI32",
        HirExprKind::LiteralI64(_) => "LiteralI64",
        HirExprKind::LiteralF32(_) => "LiteralF32",
        HirExprKind::LiteralBool(_) => "LiteralBool",
        HirExprKind::LiteralStr(_) => "LiteralStr",
        HirExprKind::Unit => "Unit",
        HirExprKind::Var(_) => "Var",
        HirExprKind::FnValue(_) => "FnValue",
        HirExprKind::MemoizedFunctionValue(_) => "MemoizedFunctionValue",
        HirExprKind::Call { .. } => "Call",
        HirExprKind::CallIndirect { .. } => "CallIndirect",
        HirExprKind::If { .. } => "If",
        HirExprKind::While { .. } => "While",
        HirExprKind::Match { .. } => "Match",
        HirExprKind::EnumConstruct { .. } => "EnumConstruct",
        HirExprKind::StructConstruct { .. } => "StructConstruct",
        HirExprKind::TupleConstruct { .. } => "TupleConstruct",
        HirExprKind::Block(_) => "Block",
        HirExprKind::Let { .. } => "Let",
        HirExprKind::Set { .. } => "Set",
        HirExprKind::Intrinsic { .. } => "Intrinsic",
        HirExprKind::AddrOf(_) => "AddrOf",
        HirExprKind::Deref(_) => "Deref",
        HirExprKind::Drop { .. } => "Drop",
    }
}

pub fn collect_semantic_expr_from_line(
    line: &HirLine,
    function_name: &str,
    types: &TypeCtx,
    out: &mut Vec<SemanticExprTrace>,
) {
    collect_semantic_expr(&line.expr, function_name, types, None, out);
}

fn collect_semantic_expr_from_block(
    block: &HirBlock,
    function_name: &str,
    types: &TypeCtx,
    parent_id: Option<usize>,
    out: &mut Vec<SemanticExprTrace>,
) {
    for line in &block.lines {
        collect_semantic_expr(&line.expr, function_name, types, parent_id, out);
    }
}

fn collect_semantic_expr(
    expr: &HirExpr,
    function_name: &str,
    types: &TypeCtx,
    parent_id: Option<usize>,
    out: &mut Vec<SemanticExprTrace>,
) -> usize {
    let id = out.len();
    let expr_callee_def_id = match &expr.kind {
        HirExprKind::Call { callee, .. } => callee_def_id(callee),
        HirExprKind::FnValue(identity) | HirExprKind::MemoizedFunctionValue(identity) => {
            identity.def_id
        }
        _ => None,
    };
    out.push(SemanticExprTrace {
        id,
        function_name: function_name.to_string(),
        kind: hir_kind_name(&expr.kind),
        span: expr.span,
        ty: types.type_to_string(expr.ty),
        parent_id,
        arg_spans: Vec::new(),
        callee_def_id: expr_callee_def_id,
    });

    let mut arg_spans = Vec::new();
    match &expr.kind {
        HirExprKind::Call { args, .. } => {
            for arg in args {
                arg_spans.push(arg.span);
                collect_semantic_expr(arg, function_name, types, Some(id), out);
            }
        }
        HirExprKind::FnValue(_) | HirExprKind::MemoizedFunctionValue(_) => {}
        HirExprKind::CallIndirect { callee, args, .. } => {
            collect_semantic_expr(callee, function_name, types, Some(id), out);
            for arg in args {
                arg_spans.push(arg.span);
                collect_semantic_expr(arg, function_name, types, Some(id), out);
            }
        }
        HirExprKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            arg_spans.push(cond.span);
            arg_spans.push(then_branch.span);
            arg_spans.push(else_branch.span);
            collect_semantic_expr(cond, function_name, types, Some(id), out);
            collect_semantic_expr(then_branch, function_name, types, Some(id), out);
            collect_semantic_expr(else_branch, function_name, types, Some(id), out);
        }
        HirExprKind::While { cond, body } => {
            arg_spans.push(cond.span);
            arg_spans.push(body.span);
            collect_semantic_expr(cond, function_name, types, Some(id), out);
            collect_semantic_expr(body, function_name, types, Some(id), out);
        }
        HirExprKind::Match { scrutinee, arms } => {
            arg_spans.push(scrutinee.span);
            collect_semantic_expr(scrutinee, function_name, types, Some(id), out);
            for arm in arms {
                arg_spans.push(arm.body.span);
                collect_semantic_expr(&arm.body, function_name, types, Some(id), out);
            }
        }
        HirExprKind::EnumConstruct { payload, .. } => {
            if let Some(payload) = payload {
                arg_spans.push(payload.span);
                collect_semantic_expr(payload, function_name, types, Some(id), out);
            }
        }
        HirExprKind::StructConstruct { fields, .. } => {
            for field in fields {
                arg_spans.push(field.span);
                collect_semantic_expr(field, function_name, types, Some(id), out);
            }
        }
        HirExprKind::TupleConstruct { items } => {
            for item in items {
                arg_spans.push(item.span);
                collect_semantic_expr(item, function_name, types, Some(id), out);
            }
        }
        HirExprKind::Block(block) => {
            collect_semantic_expr_from_block(block, function_name, types, Some(id), out);
        }
        HirExprKind::Let { value, .. } | HirExprKind::Set { value, .. } => {
            arg_spans.push(value.span);
            collect_semantic_expr(value, function_name, types, Some(id), out);
        }
        HirExprKind::Intrinsic { args, .. } => {
            for arg in args {
                arg_spans.push(arg.span);
                collect_semantic_expr(arg, function_name, types, Some(id), out);
            }
        }
        HirExprKind::AddrOf(inner) | HirExprKind::Deref(inner) => {
            arg_spans.push(inner.span);
            collect_semantic_expr(inner, function_name, types, Some(id), out);
        }
        HirExprKind::LiteralI32(_)
        | HirExprKind::LiteralI64(_)
        | HirExprKind::LiteralF32(_)
        | HirExprKind::LiteralBool(_)
        | HirExprKind::LiteralStr(_)
        | HirExprKind::Unit
        | HirExprKind::Var(_)
        | HirExprKind::Drop { .. } => {}
    }

    out[id].arg_spans = arg_spans;
    id
}
