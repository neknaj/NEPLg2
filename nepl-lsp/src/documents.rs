//! 全文同期の通知に合わせて、変更された文書とそれを読み込む文書を再検査する。

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use anyhow::{anyhow, Result};
use nepl_core::diagnostic::Severity;
use nepl_core::loader::LoaderError;
use nepl_language::{CheckedDocument, SemanticsAnalysis};
use serde_json::{json, Value};

use super::{
    default_stdlib_root, editor_diagnostic_to_lsp, find_repo_root, path_to_uri, text_range_to_lsp,
    uri_to_path, write_notification, ServerState,
};

pub(super) struct DocumentState {
    pub(super) uri: String,
    version: i32,
    checked: CheckedDocument,
    dependencies: BTreeSet<PathBuf>,
}

/// ローダーが渡すパスと同様に、既存ファイルの別名と未保存の相対パスを解決する。
pub(super) fn document_path(uri: &str) -> Result<PathBuf> {
    let path = uri_to_path(uri).ok_or_else(|| anyhow!("unsupported uri: {uri}"))?;
    let path = path.canonicalize().unwrap_or(path);
    #[cfg(windows)]
    let path = {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            PathBuf::from(format!(r"\\{rest}"))
        } else if let Some(rest) = text.strip_prefix(r"\\?\") {
            PathBuf::from(rest)
        } else {
            path
        }
    };
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    Ok(normalized)
}

pub(super) fn handle_document_notification(
    state: &mut ServerState,
    writer: &mut dyn Write,
    method: &str,
    params: &Value,
) -> Result<()> {
    let doc = &params["textDocument"];
    let uri = doc["uri"].as_str().ok_or_else(|| anyhow!("missing uri"))?;
    let path = document_path(uri)?;
    let current = state.open_documents.get(&path);
    let version = || {
        doc["version"]
            .as_i64()
            .and_then(|version| i32::try_from(version).ok())
            .ok_or_else(|| anyhow!("missing or invalid document version"))
    };
    let update = match (method, current) {
        ("textDocument/didOpen", None) => {
            let text = doc["text"]
                .as_str()
                .ok_or_else(|| anyhow!("missing text"))?;
            Some((version()?, text))
        }
        ("textDocument/didChange", Some(current)) => {
            let version = version()?;
            if version <= current.version {
                return Ok(());
            }
            let change = params["contentChanges"]
                .as_array()
                .and_then(|changes| changes.last())
                .filter(|change| change.get("range").is_none())
                .ok_or_else(|| anyhow!("expected a full document change"))?;
            let text = change["text"]
                .as_str()
                .ok_or_else(|| anyhow!("missing changed text"))?;
            Some((version, text))
        }
        ("textDocument/didSave", Some(current)) => {
            // 保存通知には版が付かないため、直近の変更通知で確定した本文を使う。
            Some((current.version, current.checked.source()))
        }
        ("textDocument/didClose", Some(_)) => None,
        _ => return Ok(()),
    };

    if let Some((version, text)) = update {
        let document = check_document(state, &path, uri, version, text)?;
        state.open_documents.insert(path.clone(), document);
        publish_diagnostics(state, writer, &state.open_documents[&path])?;
    } else if let Some(closed) = state.open_documents.remove(&path) {
        write_notification(
            writer,
            "textDocument/publishDiagnostics",
            json!({"uri": closed.uri, "version": closed.version, "diagnostics": []}),
        )?;
    }

    // 各文書の読み込み時に推移的な依存先も記録するので、循環や複数経路が
    // あっても一度の通知につき各依存元を一回だけ検査する。
    let dependents: Vec<_> = state
        .open_documents
        .iter()
        .filter(|(_, doc)| doc.dependencies.contains(&path))
        .map(|(key, _)| key.clone())
        .collect();
    for key in dependents {
        let doc = &state.open_documents[&key];
        let updated = check_document(state, &key, &doc.uri, doc.version, doc.checked.source())?;
        publish_diagnostics(state, writer, &updated)?;
        state.open_documents.insert(key, updated);
    }
    Ok(())
}

/// 閉じた文書への問い合わせはディスクの本文で処理し、開いた文書には加えない。
pub(super) fn with_document(
    state: &ServerState,
    params: &Value,
    query: impl FnOnce(&SemanticsAnalysis) -> Value,
) -> Result<Value> {
    let uri = params["textDocument"]["uri"]
        .as_str()
        .ok_or_else(|| anyhow!("missing uri"))?;
    let path = document_path(uri)?;
    if let Some(document) = state.open_documents.get(&path) {
        return Ok(query(document.checked.semantics()));
    }
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(Value::Null);
    };
    let (checked, _) = check_source(state, &path, text)?;
    Ok(query(checked.semantics()))
}

fn check_document(
    state: &ServerState,
    entry_path: &Path,
    uri: &str,
    version: i32,
    text: &str,
) -> Result<DocumentState> {
    let (checked, dependencies) = check_source(state, entry_path, text.to_owned())?;
    Ok(DocumentState {
        uri: uri.to_owned(),
        version,
        checked,
        dependencies,
    })
}

fn check_source(
    state: &ServerState,
    entry_path: &Path,
    text: String,
) -> Result<(CheckedDocument, BTreeSet<PathBuf>)> {
    let stdlib_root = state
        .stdlib_root
        .clone()
        .or_else(|| find_repo_root(entry_path).map(default_stdlib_root))
        .or_else(|| entry_path.parent().map(default_stdlib_root))
        .ok_or_else(|| anyhow!("failed to resolve stdlib root"))?;
    let mut dependencies = BTreeSet::new();
    let mut provider = |path: &PathBuf| {
        // 読み込みに失敗したファイルも、後で開いた時に依存元を再検査する。
        dependencies.insert(path.clone());
        if let Some(document) = state.open_documents.get(path) {
            return Ok(document.checked.source().to_owned());
        }
        fs::read_to_string(path)
            .map_err(|error| LoaderError::Io(format!("{}: {}", path.display(), error)))
    };
    let checked = CheckedDocument::check(stdlib_root, entry_path.to_owned(), text, &mut provider);
    Ok((checked, dependencies))
}

fn publish_diagnostics(
    state: &ServerState,
    writer: &mut dyn Write,
    document: &DocumentState,
) -> Result<()> {
    let mut diagnostics = Vec::new();
    for diagnostic in document.checked.diagnostics() {
        let mut item = editor_diagnostic_to_lsp(diagnostic);
        let mut related = Vec::new();
        if diagnostic.range.file_id != 0 {
            let Some(path) = &diagnostic.range.path else {
                continue;
            };
            if diagnostic.severity == Severity::Warning || state.open_documents.contains_key(path) {
                continue;
            }
            // ディスク上の依存先の位置は関連情報として示す。
            // 依存元の編集位置に別ファイルの行と列を適用しない。
            let start = json!({"line": 0, "character": 0});
            related.push(json!({
                "location": {"uri": path_to_uri(path), "range": item["range"]},
                "message": diagnostic.message,
            }));
            item["range"] = json!({"start": start, "end": start});
            item["message"] = json!(format!("{}: {}", path.display(), diagnostic.message));
        }
        if state.related_information {
            for label in &diagnostic.secondary {
                let Some(path) = &label.range.path else {
                    continue;
                };
                related.push(json!({
                    "location": {
                        "uri": state.uri_for_path(path),
                        "range": text_range_to_lsp(&label.range),
                    },
                    "message": label.message.as_deref().unwrap_or(diagnostic.code_message),
                }));
            }
            if !related.is_empty() {
                item["relatedInformation"] = Value::Array(related);
            }
        }
        diagnostics.push(item);
    }
    write_notification(
        writer,
        "textDocument/publishDiagnostics",
        json!({"uri": document.uri, "version": document.version, "diagnostics": diagnostics}),
    )
}
