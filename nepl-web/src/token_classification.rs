//! 構文の範囲、定義、参照をファイルごとの字句索引に対応付ける。
//! 参照の位置は編集中のファイルに限定できる。参照先の定義は全ファイル共通の ID を使う。

use super::{
    category_for_definition_kind, classification_priority, inferred_path_category_for_token,
    lexical_category_for_token, role_for_definition_kind, set_best_token_classification,
    token_is_path_namespace_segment, type_syntax_category_for_token, type_syntax_token_can_be_classified,
    NameRefTrace, NameResolutionTrace, SemanticTokenTrace, Span, SyntaxRangeTrace, Token,
    TokenClassificationTrace, TokenKind,
};
use nepl_core::semantic_trace::TokenIndex;

#[cfg(test)]
mod tests;

type Choices = [Option<(u8, TokenClassificationTrace)>];

// 同じ幅の候補が複数あるときは、構文解析または名前解決で先に記録した候補を保つ。
fn innermost<'a, T>(slot: &mut Option<&'a T>, next: &'a T, span: impl Fn(&T) -> Span) {
    if slot.is_none_or(|prev| span(next).len() < span(prev).len()) {
        *slot = Some(next);
    }
}

fn classify_types(
    tokens: &[Token],
    positions: &TokenIndex<'_>,
    ranges: &[SyntaxRangeTrace],
    best: &mut Choices,
) {
    let mut hits = vec![None::<&SyntaxRangeTrace>; tokens.len()];
    for range in ranges {
        // % は注釈全体、それ以外の字句は注釈内の型に属する。
        // 所属の判定に使う範囲が異なる場合も、優先順は注釈全体の幅で決まる。
        let inner = range.inner_span.unwrap_or(range.span);
        for i in positions.within(inner) {
            if inner == range.span || !matches!(tokens[i].kind, TokenKind::Percent) {
                innermost(&mut hits[i], range, |item| item.span);
            }
        }
        if inner != range.span {
            for i in positions.within(range.span) {
                if matches!(tokens[i].kind, TokenKind::Percent) {
                    innermost(&mut hits[i], range, |item| item.span);
                }
            }
        }
    }
    for (i, hit) in hits.into_iter().enumerate() {
        let Some(range) = hit else { continue };
        if let Some(category) = type_syntax_category_for_token(&tokens[i].kind, range.role) {
            set_best_token_classification(best, i, category, range.role, tokens[i].span, range.span);
        }
    }
}

fn classify_names(
    tokens: &[Token],
    positions: &TokenIndex<'_>,
    trace: &NameResolutionTrace,
    best: &mut Choices,
) {
    for def in &trace.defs {
        let Some(category) = category_for_definition_kind(def.kind) else { continue };
        for i in positions.within(def.span) {
            if matches!(tokens[i].kind, TokenKind::Ident(_)) {
                set_best_token_classification(
                    best, i, category, role_for_definition_kind(def.kind), tokens[i].span, def.span,
                );
            }
        }
    }
    let mut hits = vec![None::<&NameRefTrace>; tokens.len()];
    for reference in &trace.refs {
        for i in positions.within(reference.span) {
            if matches!(tokens[i].kind, TokenKind::Ident(_)) {
                innermost(&mut hits[i], reference, |item| item.span);
            }
        }
    }
    for (i, hit) in hits.into_iter().enumerate() {
        let Some(reference) = hit else { continue };
        if token_is_path_namespace_segment(tokens, i) {
            continue;
        }
        // 内側の参照が未解決の場合、外側の定義を代用しない。
        let Some(def) = reference.resolved_def_id.and_then(|id| trace.defs.get(id)) else { continue };
        if let Some(category) = category_for_definition_kind(def.kind) {
            set_best_token_classification(
                best, i, category, role_for_definition_kind(def.kind), tokens[i].span, reference.span,
            );
        }
    }
}

pub(super) fn build_token_classifications(
    tokens: &[Token],
    syntax_ranges: &[SyntaxRangeTrace],
    resolve_trace: &NameResolutionTrace,
) -> Vec<TokenClassificationTrace> {
    let mut best = vec![None; tokens.len()];
    for (i, token) in tokens.iter().enumerate() {
        if let Some((category, role)) = lexical_category_for_token(&token.kind) {
            set_best_token_classification(&mut best, i, category, role, token.span, token.span);
        }
        if let Some((category, role)) = inferred_path_category_for_token(tokens, i, token) {
            set_best_token_classification(&mut best, i, category, role, token.span, token.span);
        }
    }
    let names = !resolve_trace.defs.is_empty() || !resolve_trace.refs.is_empty();
    if names || !syntax_ranges.is_empty() {
        let positions = TokenIndex::matching(tokens, |token| type_syntax_token_can_be_classified(&token.kind));
        if !syntax_ranges.is_empty() {
            classify_types(tokens, &positions, syntax_ranges, &mut best);
        }
        if names {
            classify_names(tokens, &positions, resolve_trace, &mut best);
        }
    }
    best.into_iter().filter_map(|choice| choice.map(|(_, item)| item)).collect()
}

pub(super) fn add_typed_callee_token_classifications(
    tokens: &[Token],
    semantics: &[SemanticTokenTrace],
    resolve_trace: &NameResolutionTrace,
    out: &mut Vec<TokenClassificationTrace>,
) {
    // 既存の分類は字句の添字順である。新たな分類は末尾への追加順を維持する。
    let ordered = out.len();
    let mut cursor = 0;
    for (token_index, token) in tokens.iter().enumerate() {
        if !matches!(token.kind, TokenKind::Ident(_)) {
            continue;
        }
        let Some(def) = semantics[token_index].selected_resolved_def_id
            .and_then(|id| resolve_trace.defs.get(id))
        else { continue };
        let Some(category) = category_for_definition_kind(def.kind) else { continue };
        let role = role_for_definition_kind(def.kind);
        let item = TokenClassificationTrace {
            token_index,
            category,
            role,
            span: token.span,
            enclosing_span: token.span,
        };
        while cursor < ordered && out[cursor].token_index < token_index {
            cursor += 1;
        }
        if cursor == ordered || out[cursor].token_index != token_index {
            out.push(item);
        } else if classification_priority(category, role)
            >= classification_priority(out[cursor].category, out[cursor].role)
        {
            out[cursor] = item;
        }
    }
}
