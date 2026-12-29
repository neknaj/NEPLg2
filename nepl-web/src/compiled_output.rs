//! 検査に成功した Wasm をセッション内に保持する。
//! 全入力の一致を先に調べ、異なる本文だけを字句解析してコメント等の差を許容する。

use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use nepl_core::loader::{EntrySource, OverlayText};
use nepl_core::source_cache_key::compiled_source_cache_key_part;
use nepl_core::BuildProfile;
use wasm_bindgen::{JsCast, JsValue};

use super::CompiledWasm;

const COMPILED_OUTPUT_CACHE_LIMIT: usize = 8;

struct Text<T> {
    raw: T,
    tokens: OnceCell<String>,
}

impl<T> Text<T> {
    fn new(raw: T) -> Self {
        Self { raw, tokens: OnceCell::new() }
    }

    fn normalized(&self, lexed: &mut usize, key: impl FnOnce(&T) -> String) -> &str {
        self.tokens.get_or_init(|| {
            *lexed += 1;
            key(&self.raw)
        })
    }
}

/// VFS の入力を JavaScript から UTF-8 に変換した量。入口の直接引数は含まない。
#[derive(Default)]
pub(super) struct Transfers {
    pub(super) path_bytes: Cell<u64>,
    pub(super) source_bytes: Cell<u64>,
    pub(super) source_reads: Cell<u64>,
}

impl Transfers {
    pub(super) fn clear(&self) {
        self.path_bytes.set(0);
        self.source_bytes.set(0);
        self.source_reads.set(0);
    }
}

#[derive(Clone)]
pub(super) struct WebText {
    value: JsValue,
    transfers: Option<Rc<Transfers>>,
}

impl PartialEq for WebText {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl OverlayText for WebText {
    fn source(&self) -> String {
        let text = self.value.as_string().unwrap_or_default();
        if let Some(counts) = &self.transfers {
            counts.source_bytes.set(counts.source_bytes.get().saturating_add(text.len() as u64));
            counts.source_reads.set(counts.source_reads.get().saturating_add(1));
        }
        text
    }
}

struct File {
    path: String,
    // JavaScript の文字列は不変である。同じ VFS オブジェクトの書き換えは次の列挙で検出する。
    source: Text<WebText>,
}

fn file_tokens(value: &WebText) -> String {
    compiled_source_cache_key_part(&value.source())
}

pub(super) type Overlay<'a> = BTreeMap<&'a Path, &'a WebText>;

/// 一度だけ列挙した VFS から、生成物の照合と読み込みに同じ文字列を渡す。
pub(super) struct Files(Vec<File>);

impl Files {
    pub(super) fn new(
        vfs: Option<JsValue>,
        stdlib: Option<JsValue>,
        transfers: Option<&Rc<Transfers>>,
    ) -> Self {
        let mut files = Vec::new();
        for vfs in [stdlib, vfs].into_iter().flatten() {
            if !vfs.is_object() {
                continue;
            }
            let entries = js_sys::Object::entries(&vfs.into());
            files.reserve(entries.length() as usize);
            for entry in entries.iter() {
                let pair: js_sys::Array = entry.unchecked_into();
                let path = pair.get(0).as_string().unwrap_or_default();
                if path.is_empty() {
                    continue;
                }
                if let Some(counts) = transfers {
                    counts.path_bytes.set(counts.path_bytes.get().saturating_add(path.len() as u64));
                }
                let value = pair.get(1);
                let value = if value.is_string() { value } else { JsValue::from_str("") };
                let text = WebText { value, transfers: transfers.cloned() };
                files.push(File { path, source: Text::new(text) });
            }
        }
        Self(files)
    }

    pub(super) fn overlay(&self) -> Overlay<'_> {
        borrowed_overlay(&self.0)
    }
}

fn borrowed_overlay(files: &[File]) -> Overlay<'_> {
    let mut sources = BTreeMap::new();
    for file in files {
        sources.insert(Path::new(&file.path), &file.source.raw);
    }
    sources
}

pub(super) struct OutputKey<'a> {
    entry_path: Cow<'a, str>,
    source: Text<Cow<'a, str>>,
    files: Vec<File>,
    profile: BuildProfile,
    test_mode: bool,
    include_wat_comments: bool,
}

impl<'a> OutputKey<'a> {
    pub(super) fn new(
        entry_path: &'a str,
        source: &'a str,
        files: Files,
        profile: BuildProfile,
        test_mode: bool,
        include_wat_comments: bool,
    ) -> Self {
        // 同じ Path への上書き順を保つ。生成物の照合時だけ独立したファイルを整列する。
        let mut files = files.0;
        files.sort_by(|a, b| Path::new(&a.path).cmp(Path::new(&b.path)));
        Self {
            entry_path: Cow::Borrowed(entry_path),
            source: Text::new(Cow::Borrowed(source)),
            files,
            profile,
            test_mode,
            include_wat_comments,
        }
    }

    fn into_owned(self) -> OutputKey<'static> {
        OutputKey {
            entry_path: Cow::Owned(self.entry_path.into_owned()),
            source: Text {
                raw: Cow::Owned(self.source.raw.into_owned()),
                tokens: self.source.tokens,
            },
            files: self.files,
            profile: self.profile,
            test_mode: self.test_mode,
            include_wat_comments: self.include_wat_comments,
        }
    }

    /// キーを構成した時点の値を使う。VFS の getter を再評価しない。
    pub(super) fn overlay(&self) -> Overlay<'_> {
        borrowed_overlay(&self.files)
    }

    fn matches<'b>(
        &self,
        other: &OutputKey<'b>,
        normalize: bool,
        lexed: &mut usize,
        prepared: &mut Option<EntrySource<'b>>,
    ) -> bool {
        if self.entry_path != other.entry_path || self.profile != other.profile
            || self.test_mode != other.test_mode || self.include_wat_comments != other.include_wat_comments
            || self.files.len() != other.files.len()
            || self.files.iter().zip(&other.files).any(|(a, b)| a.path != b.path)
        {
            return false;
        }
        if self.source.raw != other.source.raw
            && (!normalize || self.source.normalized(lexed, |s| compiled_source_cache_key_part(s))
                != other.source.normalized(lexed, |s| match s {
                    // 要求側の原文を字句解析した場合だけ、ミス時の読み込みへ渡す。
                    // 保存済みの生成物には字句列を追加しない。
                    Cow::Borrowed(text) => {
                        let input = EntrySource::new(*text);
                        let key = input.compiled_cache_key();
                        *prepared = Some(input);
                        key
                    }
                    Cow::Owned(_) => compiled_source_cache_key_part(s),
                }))
        {
            return false;
        }
        self.files.iter().zip(&other.files).all(|(a, b)| {
            a.source.raw == b.source.raw
                || (normalize && a.source.normalized(lexed, file_tokens)
                    == b.source.normalized(lexed, file_tokens))
        })
    }
}

struct CompiledOutputCacheEntry {
    key: OutputKey<'static>,
    compiled: Rc<CompiledWasm>,
}

#[derive(Default)]
pub(super) struct CompiledOutputCache {
    entries: Vec<CompiledOutputCacheEntry>,
    // 直前に検査した入力を保持する項目。解析専用の経路では対応する項目がない。
    generation_entry: Option<usize>,
    pub(super) hits: usize,
    pub(super) stores: usize,
    pub(super) exact_hits: usize,
    pub(super) lexed_sources: usize,
}

impl CompiledOutputCache {
    pub(super) fn detach_generation(&mut self) {
        self.generation_entry = None;
    }

    /// 終了時に指定した入力の検査結果を取得する。コメント等の差を許容する照合や
    /// 利用統計の更新は行わず、現在のソースと各依存先が一致する場合だけ返す。
    pub(super) fn exact(&self, key: &OutputKey<'_>) -> Option<&CompiledWasm> {
        let mut lexed = 0;
        self.entries
            .iter()
            .find(|entry| entry.key.matches(key, false, &mut lexed, &mut None))
            .map(|entry| entry.compiled.as_ref())
    }

    /// 生成物と、直前に検査した入力への完全一致を返す。
    /// コメントを除いて同値でも、位置を持つ Resource IR の検査結果は引き継がない。
    pub(super) fn lookup<'a>(
        &mut self,
        key: OutputKey<'a>,
    ) -> Result<(Rc<CompiledWasm>, bool), (OutputKey<'a>, Option<EntrySource<'a>>)> {
        let mut prepared = None;
        // 後方に完全一致の項目があれば、先頭の不一致で字句解析を始める必要もない。
        for normalize in [false, true] {
            // WAT のデバッグ注釈には局所関数や変数の定義位置を含む名前がある。
            // 字句列が同じでも位置は変わるため、注釈を出力する場合は完全一致だけを認める。
            if normalize && key.include_wat_comments {
                break;
            }
            for (index, entry) in self.entries.iter_mut().enumerate() {
                if entry.key.matches(&key, normalize, &mut self.lexed_sources, &mut prepared) {
                    self.hits += 1;
                    let current = !normalize && self.generation_entry == Some(index);
                    if !current {
                        self.generation_entry = None;
                    }
                    if normalize {
                        entry.key = key.into_owned();
                    } else {
                        self.exact_hits += 1;
                    }
                    return Ok((Rc::clone(&entry.compiled), current));
                }
            }
        }
        Err((key, prepared))
    }

    pub(super) fn store(&mut self, key: OutputKey<'_>, compiled: CompiledWasm) -> Rc<CompiledWasm> {
        if self.entries.len() >= COMPILED_OUTPUT_CACHE_LIMIT {
            self.entries.remove(0);
        }
        let compiled = Rc::new(compiled);
        self.generation_entry = Some(self.entries.len());
        self.entries.push(CompiledOutputCacheEntry {
            key: key.into_owned(),
            compiled: Rc::clone(&compiled),
        });
        self.stores += 1;
        compiled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str, test_mode: bool) -> OutputKey<'_> {
        OutputKey::new("/main.nepl", text, Files(Vec::new()), BuildProfile::Release, test_mode, false)
    }

    #[test]
    fn exact_lookup_and_mode_mismatch_leave_both_sources_unlexed() {
        let input = key("fn main %fn void i32 \\void: 1\n", false);
        let old = key("fn main %fn void i32 \\void: 2\n", false).into_owned();
        let same = key(&input.source.raw, false).into_owned();
        let other_mode = key("fn main %fn void i32 \\void: 3\n", true).into_owned();
        let mut lexed = 0;
        let mut prepared = None;
        assert!(!old.matches(&input, false, &mut lexed, &mut prepared));
        assert!(same.matches(&input, false, &mut lexed, &mut prepared));
        assert!(!other_mode.matches(&input, true, &mut lexed, &mut prepared));
        assert_eq!(lexed, 0);
        assert!(prepared.is_none());
    }

    #[test]
    fn normalized_lookup_lexes_the_request_once_across_candidates() {
        let text = "fn main %fn void str \\void: \"東\" // 現在\n";
        let input = key(text, false);
        let old = key("fn main %fn void str \\void: \"西\"\n", false).into_owned();
        let same = key("fn main %fn void str \\void: \"東\" // 保存済み\n", false).into_owned();
        let mut lexed = 0;
        let mut prepared = None;
        assert!(!old.matches(&input, true, &mut lexed, &mut prepared));
        assert_eq!(lexed, 2);
        assert_eq!(prepared.as_ref().unwrap().text(), text);
        assert!(same.matches(&input, true, &mut lexed, &mut prepared));
        assert_eq!(lexed, 3);
        assert_eq!(prepared.unwrap().compiled_cache_key(), compiled_source_cache_key_part(text));
    }
}
