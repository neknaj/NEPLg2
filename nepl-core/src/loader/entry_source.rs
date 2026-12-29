//! 入口の原文と字句列を一回の読み込みの間だけ共有する。
//! 字句列はファイル番号 0 の原文から生成し、構文解析時に所有権を渡す。

use super::*;
use alloc::borrow::Cow;
use core::cell::OnceCell;

/// コンパイル対象の本文。生成物の照合に不要な場合は字句列を作成しない。
pub struct EntrySource<'a> {
    text: Cow<'a, str>,
    tokens: OnceCell<lexer::LexResult>,
}

impl<'a> EntrySource<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text: Cow::Borrowed(text), tokens: OnceCell::new() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn compiled_cache_key(&self) -> String {
        crate::source_cache_key::compiled_key_from_tokens(self.text(), self.lexed())
    }

    pub(super) fn lexed(&self) -> &lexer::LexResult {
        self.tokens.get_or_init(|| lex(LOCAL_FILE, self.text()))
    }

    pub(super) fn take_tokens(&mut self) -> Option<lexer::LexResult> {
        self.tokens.take()
    }

    pub(super) fn source(&self) -> LoaderSource<'_> {
        LoaderSource { entry: Some(self), ..LoaderSource::new(self.text()) }
    }

    pub(super) fn register<'m>(
        self,
        map: &'m mut SourceMap,
        path: &PathBuf,
    ) -> (FileId, LoaderSource<'m>, Option<lexer::LexResult>) {
        let (file, source) = LoaderSource::register(map, path, self.text.into_owned());
        let tokens = if file == LOCAL_FILE { self.tokens.into_inner() } else { None };
        (file, source, tokens)
    }
}

impl From<String> for EntrySource<'static> {
    fn from(text: String) -> Self {
        Self { text: Cow::Owned(text), tokens: OnceCell::new() }
    }
}

pub(super) fn lex(file: FileId, text: &str) -> lexer::LexResult {
    #[cfg(test)]
    WATCH.with(|watch| {
        if let Some((input, count)) = watch.borrow_mut().as_mut() {
            if text == input.as_str() {
                *count += 1;
            }
        }
    });
    lexer::lex(file, text)
}

#[cfg(test)]
std::thread_local! {
    pub(super) static WATCH: core::cell::RefCell<Option<(String, usize)>> =
        const { core::cell::RefCell::new(None) };
}

impl Loader {
    /// 同一の編集を読み込んだ際の宣言だけを依存先の照合に渡す。
    /// 依存先の本文と公開情報は毎回通常の手順で取得する。
    pub(super) fn matching_entry_surface(
        &self,
        canon: &PathBuf,
        source: &str,
    ) -> Option<&SharedAritySurface> {
        let root = self.loaded_entry_surface.as_ref()?;
        let (path, text, _, _imports) = self.source_map.resource_files().next()?;
        if canon.to_str()? != path || source != text {
            return None;
        }
        // ホストのファイルシステムでは、本文が同じでもリンク先が変わり得る。
        // SourceMap に記録のない辺は再計算する。
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.resolve_path(canon, "std/prelude_base") != root.default_prelude_path {
                return None;
            }
            let mut targets = BTreeSet::new();
            for (spec, target) in _imports {
                if self.resolve_path(canon, spec).to_str()? != target.as_str() {
                    return None;
                }
                targets.insert(target.as_str());
            }
            for edge in &root.edges {
                if !targets.contains(edge.target_path.to_str()?) {
                    return None;
                }
            }
        }
        Some(root)
    }
}
