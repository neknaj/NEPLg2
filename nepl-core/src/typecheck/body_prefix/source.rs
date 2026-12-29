//! ルート内の再検査する本体と、再利用の条件となる宣言・依存先を区別する。

use crate::ast::{Block, FnBody, FnDef, Module, Stmt};
use crate::source_map::SourceMap;
use crate::span::{FileId, Span};

use super::Input;

fn editable_span(f: &FnDef, root: FileId) -> Option<Span> {
    let FnBody::Parsed(body) = &f.body else { return None };
    // AST を直接渡す呼び出しでも、宣言に重なる範囲を編集可能な本体として扱わない。
    // 署名の推論時には明示的な型の位置が存在しない。
    let before_body = |span: Span| {
        span.file_id == root && span.start < span.end && span.end <= body.span.start
    };
    let signature = f.signature.span();
    (body.span.file_id == root && body.span.start < body.span.end
        && before_body(f.name.span)
        && (signature == Span::dummy() || before_body(signature))
        && f.type_params.iter().all(|p| before_body(p.name.span))
        && f.params.iter().all(|p| before_body(p.span)))
        .then_some(body.span)
}

pub(super) fn boundary(module: &Module, sources: &SourceMap) -> Option<(usize, Span)> {
    let root = module.root.span.file_id;
    let mut has_dependency = false;
    for (index, item) in module.root.items.iter().enumerate() {
        let Stmt::FnDef(f) = item else { continue };
        if f.name.span.file_id == root {
            return has_dependency.then_some((index, editable_span(f, root)?));
        }
        // 依存先の全文照合が及ぶのは、SourceMap に登録されたファイルだけである。
        let name = f.name.span;
        let source = sources.get(name.file_id)?;
        let body = match &f.body {
            FnBody::Parsed(block) => block.span,
            FnBody::Wasm(block) => block.span,
            FnBody::LlvmIr(block) => block.span,
        };
        if body.file_id != name.file_id || name.end > body.start
            || source.get(name.start as usize..name.end as usize)?.is_empty()
            || source.get(body.start as usize..body.end as usize)?.is_empty()
        {
            return None;
        }
        has_dependency = true;
    }
    None
}

fn same_declaration(current: &FnDef, prior: &FnDef) -> bool {
    let FnDef { is_lambda, doc, vis, name, no_shadow, type_params, signature, params, body: _ } = current;
    *is_lambda == prior.is_lambda && doc == &prior.doc && *vis == prior.vis
        && name == &prior.name && *no_shadow == prior.no_shadow
        && type_params == &prior.type_params && signature == &prior.signature && params == &prior.params
}

impl Input {
    /// 依存先と宣言は構文木とソースの両方を照合する。毎回検査するルートの
    /// 関数本体だけを除外し、本文の間の空白、コメント、末尾のテキストも比較する。
    pub(super) fn matches_source(&self, current: &Module, text: &str, first: usize) -> bool {
        let Module { doc, indent_width, directives, root: Block { items, span } } = current;
        let previous = &self.module;
        let old = &previous.root.items;
        if doc != &previous.doc || *indent_width != previous.indent_width
            || directives != &previous.directives || span != &previous.root.span
            || items.len() != old.len()
        {
            return false;
        }
        let mut offset = 0;
        let mut prior_offset = 0;
        for (i, (a, b)) in items.iter().zip(old).enumerate().skip(first) {
            let Stmt::FnDef(f) = a else {
                if a != b { return false; }
                continue;
            };
            let Some(body) = editable_span(f, span.file_id) else {
                if a != b { return false; }
                continue;
            };
            let Stmt::FnDef(g) = b else { return false };
            let Some(prior) = editable_span(g, span.file_id) else { return false };
            // 後続の宣言がある場合は位置も固定する。本文から決まるフィールド操作の
            // 種類や、高階関数の返却境界はその後の宣言表、型表の照合でも確認する。
            if !same_declaration(f, g)
                || body.start != prior.start || body.end != prior.end && i + 1 != items.len()
                || (f.name.span.start as usize) < offset
            {
                return false;
            }
            let Some(before) = text.get(offset..body.start as usize) else { return false };
            if self.root_text.get(prior_offset..prior.start as usize) != Some(before) {
                return false;
            }
            offset = body.end as usize;
            prior_offset = prior.end as usize;
        }
        let Some(after) = text.get(offset..) else { return false };
        self.root_text.get(prior_offset..) == Some(after) && items[..first] == old[..first]
    }
}
