//! Playground の 1 文書に対する解析結果。
//! 型検査は依存先も含めて行う。エディタには表示中のファイルの参照と、
//! 補完・定義ジャンプに使う宣言を渡す。候補の本体は定義 ID で共有する。

use super::{def_trace_to_js, span_to_js, FileId, NameResolutionTrace, SourcePositions};
use js_sys::{Array, Object, Reflect};
use std::collections::BTreeSet;
use wasm_bindgen::JsValue;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AnalysisOutput {
    Inspect,
    Prepare,
    Editor,
}

impl AnalysisOutput {
    pub(super) fn prepares_code(self) -> bool {
        matches!(self, Self::Prepare | Self::Editor)
    }
}

pub(super) fn names(
    positions: &SourcePositions<'_>,
    trace: &NameResolutionTrace,
    file_id: FileId,
) -> JsValue {
    let payload = Object::new();
    let definitions = Array::new();
    let references = Array::new();
    let mut visible = BTreeSet::new();
    for reference in trace.refs.iter().filter(|r| r.span.file_id == file_id) {
        visible.extend(reference.resolved_def_id);
        visible.extend(reference.candidate_def_ids.iter().copied());
        let item = Object::new();
        let _ = Reflect::set(
            &item,
            &JsValue::from_str("name"),
            &JsValue::from_str(&reference.name),
        );
        let _ = Reflect::set(
            &item,
            &JsValue::from_str("span"),
            &span_to_js(positions, reference.span),
        );
        let id = reference
            .resolved_def_id
            .map(|id| JsValue::from_f64(id as f64))
            .unwrap_or(JsValue::NULL);
        let _ = Reflect::set(&item, &JsValue::from_str("resolved_def_id"), &id);
        references.push(&item);
    }
    // 名前解決時の ID は保持する。依存先のローカル変数は現在の文書の補完候補に含めない。
    for definition in &trace.defs {
        if definition.scope_depth == 0
            || definition.span.file_id == file_id
            || visible.contains(&definition.id)
        {
            definitions.push(&def_trace_to_js(positions, definition));
        }
    }
    let _ = Reflect::set(&payload, &JsValue::from_str("definitions"), &definitions);
    let _ = Reflect::set(&payload, &JsValue::from_str("references"), &references);
    payload.into()
}
