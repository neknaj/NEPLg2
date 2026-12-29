//! エディタの一版分のソースと、それを読み込んだ時点の依存先をまとめて検査する。

use std::cell::{Cell, OnceCell};
use std::collections::BTreeMap;
use std::path::PathBuf;

use nepl_core::compiler::{prepare_module_for_codegen_with_source_map, BuildProfile};
use nepl_core::diagnostic::{Diagnostic, Severity};
use nepl_core::diagnostic_codes::LoaderDiagnosticCode;
use nepl_core::lexer::lex;
use nepl_core::loader::{LoadResult, Loader, LoaderError};
use nepl_core::source_map::{ColumnUnit, SourcePositions};
use nepl_core::span::{FileId, Span};
use nepl_core::CoreError;

use crate::{
    analyze_loaded_in_scope, analyze_semantics_from_parts, diagnostics_to_editor, loader_error,
    resolve_target_for_analysis, tokens_to_editor, AnalysisScope, EditorDiagnostic,
    SemanticsAnalysis,
};

/// 診断にはコンパイラと共通の型検査と所有権検査を使う。
/// 定義位置や型ヒントには単相化前の式が必要となるため、最初の要求時に限り、
/// 同じ構文木とソースマップから情報を作る。依存先は再読込しない。
pub struct CheckedDocument {
    source: String,
    loaded: Cell<Option<LoadResult>>,
    diagnostics: Vec<EditorDiagnostic>,
    semantics: OnceCell<SemanticsAnalysis>,
}

impl CheckedDocument {
    pub fn check(
        stdlib_root: PathBuf,
        entry_path: PathBuf,
        source: String,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
    ) -> Self {
        let mut loader = Loader::new(stdlib_root);
        let (loaded, diagnostics) = match load_document(&mut loader, entry_path, &source, provider)
        {
            Ok(loaded) => {
                let diagnostics = check_loaded(&loaded);
                (Some(loaded), diagnostics)
            }
            Err(LoaderError::Core(error)) => (None, core_diagnostics(error)),
            Err(LoaderError::Io(message)) => (None, source_failure(message)),
        };
        let positions = SourcePositions::new(&source, ColumnUnit::Utf16)
            .with_source_map(loader.source_map());
        Self {
            diagnostics: diagnostics_to_editor(&positions, &diagnostics),
            source,
            loaded: Cell::new(loaded),
            semantics: OnceCell::new(),
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn diagnostics(&self) -> &[EditorDiagnostic] {
        &self.diagnostics
    }

    /// この文書の式、トークン、参照先を返す。全モジュールの名前索引は含めない。
    /// 表示に必要な情報が揃い次第、読み込みに使った構文木とソースマップを解放する。
    pub fn semantics(&self) -> &SemanticsAnalysis {
        self.semantics.get_or_init(|| {
            let mut analysis = if let Some(loaded) = self.loaded.take() {
                analyze_loaded_in_scope(&self.source, &loaded, AnalysisScope::Entry)
            } else {
                // 読み込みが途中で止まった版でも、その版の字句情報を提供する。
                let tokens = lex(FileId(0), &self.source).tokens;
                let positions = SourcePositions::new(&self.source, ColumnUnit::Utf16);
                let infos = tokens_to_editor(&positions, &tokens);
                analyze_semantics_from_parts(&positions, tokens, infos, None, Vec::new())
            };
            analysis.diagnostics.clone_from(&self.diagnostics);
            analysis.ok = !self
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Error);
            analysis
        })
    }
}

/// 型引数の個数を調べる時と構文木を作る時に同じファイルを要求されても、
/// 一度の検査では最初に読んだ本文を使う。次の版の検査には持ち越さない。
fn load_document(
    loader: &mut Loader,
    entry_path: PathBuf,
    source: &str,
    provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
) -> Result<LoadResult, LoaderError> {
    let mut sources = BTreeMap::<PathBuf, String>::new();
    loader.load_inline_with_provider(entry_path.clone(), source.to_owned(), &mut |path| {
        if path == &entry_path {
            return Ok(source.to_owned());
        }
        if let Some(text) = sources.get(path) {
            return Ok(text.clone());
        }
        let text = provider(path)?;
        sources.insert(path.clone(), text.clone());
        Ok(text)
    })
}

fn check_loaded(loaded: &LoadResult) -> Vec<Diagnostic> {
    let (target, diagnostics) = resolve_target_for_analysis(&loaded.module);
    if !diagnostics.is_empty() {
        return diagnostics;
    }
    match prepare_module_for_codegen_with_source_map(
        &loaded.module,
        target,
        BuildProfile::Debug,
        Some(&loaded.source_map),
    ) {
        Ok(program) => program.diagnostics,
        Err(error) => core_diagnostics(error),
    }
}

fn core_diagnostics(error: CoreError) -> Vec<Diagnostic> {
    match error {
        CoreError::Diagnostics(diagnostics) => diagnostics,
        error => source_failure(error.to_string()),
    }
}

fn source_failure(message: String) -> Vec<Diagnostic> {
    vec![loader_error(
        LoaderDiagnosticCode::SourceFailure,
        message,
        Span::dummy(),
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{analyze_loaded_semantics, load_inline_module_with_provider};

    #[test]
    fn editor_queries_reuse_one_snapshot_and_keep_the_selected_import() {
        let source = r#"#no_prelude
#import "./dep" as *
fn main %fn void i32 \void:
    pick 1
"#;
        let dependency = r#"#no_prelude
//: 整数の値
pub fn pick %fn i32 i32 \x: x
//: 真偽値
pub fn pick %fn bool bool \x: x
"#;
        let reads = Cell::new(0);
        let mut provider = |path: &PathBuf| {
            assert!(path.ends_with("dep.nepl"));
            reads.set(reads.get() + 1);
            Ok(dependency.to_owned())
        };
        let entry = PathBuf::from("/workspace/main.nepl");
        let document = CheckedDocument::check(
            "/stdlib".into(),
            entry.clone(),
            source.into(),
            &mut provider,
        );
        assert!(
            document.diagnostics().is_empty(),
            "{:?}",
            document.diagnostics()
        );
        assert!(document.semantics.get().is_none());
        assert_eq!(reads.get(), 1);
        let analysis = document.semantics();
        assert!(std::ptr::eq(analysis, document.semantics()));
        assert_eq!(reads.get(), 1);
        assert_eq!(analysis.functions.len(), 1);
        assert!(analysis
            .expressions
            .iter()
            .all(|expr| expr.range.file_id == 0));
        assert!(analysis.name_resolution.is_none());

        let loaded =
            load_inline_module_with_provider("/stdlib", entry, source, &mut provider).unwrap();
        let full = analyze_loaded_semantics(source, &loaded);
        assert!(full.name_resolution.is_some());
        assert!(full.functions.len() > analysis.functions.len());
        let selected = |analysis: &SemanticsAnalysis| {
            analysis
                .token_hints
                .iter()
                .find(|hint| hint.name.as_deref() == Some("pick"))
                .unwrap()
                .resolved_definition
                .clone()
                .unwrap()
        };
        assert_eq!(selected(analysis), selected(&full));
        assert_eq!(selected(analysis).doc.as_deref(), Some("整数の値"));
    }
}
