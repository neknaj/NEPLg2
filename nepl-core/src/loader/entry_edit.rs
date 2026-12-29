//! 同梱ファイル、VFS の依存先、エントリーの宣言を結合した結果を一世代だけ保持する。
//! ファイル単位のキャッシュではセッション間の移植性のため FileId を正規化するが、
//! この領域では SourceMap と構文木を一組で所有し、ファイルの順序を固定する。

use super::*;
use alloc::borrow::Cow;
use std::path::Path;

#[cfg(test)]
mod tests;

pub(super) const MAX_FILES: usize = 128;
pub(super) const MAX_DEPENDENCY_BYTES: usize = 2 * 1024 * 1024;
const MAX_ENTRY_BYTES: usize = 64 * 1024;

type Sources = BTreeMap<PathBuf, &'static str>;
type Analysis = (&'static [u8], &'static [u8]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditMode {
    pub profile: crate::BuildProfile,
    pub test_mode: bool,
    pub include_wat_comments: bool,
}

/// 取得した時点の不変の文字列。等しい値は同じ UTF-8 バイト列を返すこと。
/// JavaScript の文字列など、内容を転送せずに比較できる場合に使用する。
pub trait OverlayText: Clone + PartialEq {
    fn source(&self) -> String;
}

impl OverlayText for String {
    fn source(&self) -> String {
        self.clone()
    }
}

pub struct BundledEdits<T = String> {
    previous: Option<Snapshot<T>>,
    hits: usize,
    stores: usize,
}

impl<T> Default for BundledEdits<T> {
    fn default() -> Self {
        Self { previous: None, hits: 0, stores: 0 }
    }
}

struct Snapshot<T> {
    entry: PathBuf,
    requested: PathBuf,
    stdlib_root: PathBuf,
    namespace: String,
    sources: &'static Sources,
    analysis: Option<Analysis>,
    analysis_enabled: bool,
    mode: EditMode,
    files: usize,
    overlay: Vec<(FileId, T)>,
    layout: Layout,
    loaded: LoadResult,
}

pub(super) struct Layout {
    surface: SharedAritySurface,
    imported: Vec<(String, usize)>,
    directives: usize,
    items: usize,
}

impl Layout {
    /// すべての指示が先頭に並ぶ場合、ルートの宣言は結合後も末尾に連続する。
    /// include とルートからの @merge では、同じ部品の展開回数や宣言の共有先が変わり得る。
    fn body_len(module: &Module) -> Option<usize> {
        let count = module.directives.len();
        let header = module.root.items.get(..count)?;
        let body = module.root.items.get(count..)?;
        if body.is_empty() || body.iter().any(|item| matches!(item, Stmt::Directive(_))) {
            return None;
        }
        for (item, directive) in header.iter().zip(&module.directives) {
            if !matches!(item, Stmt::Directive(d) if d == directive)
                || matches!(directive, Directive::Include { .. }
                    | Directive::Import { clause: ImportClause::Merge, .. })
            {
                return None;
            }
        }
        Some(body.len())
    }

    pub(super) fn new(
        module: &Module,
        surface: &SharedAritySurface,
        imported: Vec<(String, usize)>,
    ) -> Option<Self> {
        Some(Self {
            items: Self::body_len(module)?,
            directives: module.directives.len(),
            surface: surface.clone(),
            imported,
        })
    }
}

impl<T: OverlayText> Snapshot<T> {
    fn matches_analysis(&self, loader: &Loader) -> bool {
        match (self.analysis, loader.bundled.as_ref().map(bundled::BundledRecords::slices)) {
            (None, None) => true,
            (Some((a, b)), Some((x, y))) => core::ptr::eq(a, x) && core::ptr::eq(b, y),
            _ => false,
        }
    }

    fn replace(
        &mut self,
        loader: &Loader,
        cache: &mut LoaderSessionCache,
        sources: &'static Sources,
        overlay: &BTreeMap<&Path, &T>,
        entry: &PathBuf,
        requested: &PathBuf,
        source: &mut EntrySource<'_>,
        mode: EditMode,
    ) -> Result<bool, CoreError> {
        if self.mode != mode || self.analysis_enabled != cache.bundled_analysis_enabled()
            || self.namespace != cache.namespace_hash || self.stdlib_root != loader.stdlib_root
            || !core::ptr::eq(self.sources, sources) || !self.matches_analysis(loader)
            || self.entry.as_os_str() != entry.as_os_str()
            || self.requested.as_os_str() != requested.as_os_str()
        {
            return Ok(false);
        }

        // パスと本文を一組で比較する。再公開しない依存先も変更・削除の対象となる。
        for (id, previous) in &self.overlay {
            let Some(path) = self.loaded.source_map.path(*id) else {
                return Ok(false);
            };
            if overlay.get(Path::new(path.as_str())).copied() != Some(previous) {
                return Ok(false);
            }
        }

        // Wasm のパス解決は字句的であり、同一の不変なソース集合で解決先は変わらない。
        // 実ファイルにアクセスできる環境ではシンボリックリンクの変更も確認する。
        #[cfg(not(target_arch = "wasm32"))]
        if !self.loaded.source_map.iter_import_paths().all(|(from, spec, to)| {
            path_to_source_label(&loader.resolve_path(&PathBuf::from(from.as_str()), spec))
                == to.as_str()
        }) {
            return Ok(false);
        }

        let root = self.loaded.module.root.span.file_id;
        if root != LOCAL_FILE {
            return Ok(false);
        }
        let lex = source.lexed();
        if lex.diagnostics.iter().any(|d| d.severity == Severity::Error)
            || Loader::source_outline(lex).resolve(loader, entry) != *self.layout.surface
        {
            return Ok(false);
        }
        let lex = source.take_tokens().expect("the current entry was just lexed");
        let mut stats = loader.bundled_stats.get();
        stats.parsed += 1;
        loader.bundled_stats.set(stats);
        cache.record_analysis(BundledAnalysisStats { parsed: 1, ..Default::default() });
        let next = Loader::parse_lexed_module(root, lex, self.layout.imported.clone())?;
        let loaded = &mut self.loaded;
        if next.directives.len() != self.layout.directives
            || loaded.module.directives.get(..self.layout.directives) != Some(&next.directives[..])
            || Layout::body_len(&next) != Some(self.layout.items)
        {
            return Ok(false);
        }

        // 検査が完了してからルートの本文と位置を更新する。依存先は一切移動しない。
        let items = &mut loaded.module.root.items;
        let Some(start) = items.len().checked_sub(self.layout.items) else {
            return Ok(false);
        };
        if !loaded.source_map.replace_unprivileged_source(root, source.text()) {
            return Ok(false);
        }
        let new_body = next.root.items.into_iter().skip(self.layout.directives);
        for (slot, stmt) in items[start..].iter_mut().zip(new_body) {
            *slot = stmt;
        }
        loaded.module.doc = next.doc;
        loaded.module.indent_width = next.indent_width;
        loaded.module.root.span = next.root.span;
        Ok(true)
    }
}

impl<T: OverlayText> BundledEdits<T> {
    pub fn discard(&mut self) {
        self.previous = None;
    }

    fn retained_files_and_overlay(
        loaded: &LoadResult,
        loader: &Loader,
        overlay: &BTreeMap<&Path, &T>,
        mut observed: BTreeSet<&Path>,
    ) -> Option<(usize, Vec<(FileId, T)>)> {
        let mut tracked = Vec::with_capacity(observed.len());
        let mut bytes = 0usize;
        let mut files = 1usize;
        let mut paths = loaded.source_map.iter_paths();
        if paths.next()?.0 != loaded.module.root.span.file_id {
            return None;
        }
        for (id, path) in paths {
            files += 1;
            bytes = bytes.saturating_add(loaded.source_map.get(id)?.len());
            if files > MAX_FILES || bytes > MAX_DEPENDENCY_BYTES {
                return None;
            }
            let path = Path::new(path.as_str());
            if !path.starts_with(&loader.stdlib_root) {
                if !observed.remove(path) {
                    return None;
                }
                tracked.push((id, T::clone(*overlay.get(path)?)));
            }
        }
        if files == 1 || loaded.module.directives.iter().any(|d| matches!(d, Directive::Include { .. })) {
            return None;
        }
        // 予備解析でだけ読み込んだ入力には対応する FileId がない。
        observed.is_empty().then_some((files, tracked))
    }

    pub fn hits(&self) -> usize {
        self.hits
    }

    pub fn stores(&self) -> usize {
        self.stores
    }

    pub fn retained_files(&self) -> usize {
        self.previous.as_ref().map_or(0, |snapshot| snapshot.files)
    }

    pub fn retained_overlay_files(&self) -> usize {
        self.previous.as_ref().map_or(0, |snapshot| snapshot.overlay.len())
    }

    /// 不変の同梱ファイルだけで完結する場合に適用する。VFS の差し替え、外部プロバイダー、
    /// 中間成果物を使う場合は通常の読み込み経路で個々の入力を検査する。
    pub fn load<'a>(
        &'a mut self,
        loader: &mut Loader,
        cache: &mut LoaderSessionCache,
        sources: &'static Sources,
        path: PathBuf,
        text: &str,
        mode: EditMode,
        missing: impl Fn(&PathBuf) -> LoaderError,
    ) -> Result<Cow<'a, LoadResult>, LoaderError> {
        self.load_with_overlay(
            loader, cache, sources, &BTreeMap::new(), path, text, mode, missing,
        )
    }

    /// エントリーは常に text を用いる。VFS は実際に参照した依存先だけを比較する。
    /// 標準ライブラリの上書きは、同梱物のセッションキャッシュも経由しない。
    pub fn load_with_overlay<'a>(
        &'a mut self,
        loader: &mut Loader,
        cache: &mut LoaderSessionCache,
        sources: &'static Sources,
        overlay: &BTreeMap<&Path, &T>,
        path: PathBuf,
        text: &str,
        mode: EditMode,
        missing: impl Fn(&PathBuf) -> LoaderError,
    ) -> Result<Cow<'a, LoadResult>, LoaderError> {
        self.load_entry_with_overlay(
            loader, cache, sources, overlay, path, EntrySource::new(text), mode, missing,
        )
    }

    /// 生成物の照合に使った文字列と字句列を、同じ要求の読み込みへ移す。
    pub fn load_entry_with_overlay<'a>(
        &'a mut self,
        loader: &mut Loader,
        cache: &mut LoaderSessionCache,
        sources: &'static Sources,
        overlay: &BTreeMap<&Path, &T>,
        path: PathBuf,
        mut source: EntrySource<'_>,
        mode: EditMode,
        missing: impl Fn(&PathBuf) -> LoaderError,
    ) -> Result<Cow<'a, LoadResult>, LoaderError> {
        let entry = canonicalize_path(&path);
        let root = canonicalize_path(&loader.stdlib_root);
        let overrides = entry.starts_with(&root)
            || overlay.keys().any(|path| path.starts_with(&root));
        let eligible = !overrides && cache.content_addressed_stdlib_namespace
            && source.text().len() <= MAX_ENTRY_BYTES && !sources.contains_key(&entry);
        // 同じ Loader を連続利用するとき、前の診断用の参照を先に解放する。
        // 呼び出し側が保存した SourceMap は引き続き共有中であり、書き換えられない。
        if eligible && self.previous.is_some() && loader.loaded_entry_surface.is_some() {
            loader.replace_source_map(SourceMap::new(), None);
        }
        let replaced = match self.previous.as_mut().filter(|_| eligible) {
            Some(last) => last.replace(loader, cache, sources, overlay, &entry, &path, &mut source, mode),
            None => Ok(false),
        };
        let replaced = match replaced {
            Ok(hit) => hit,
            Err(error) => {
                // 依存先と型の引数個数を照合した後の構文エラーである。
                // 通常の解析失敗時と同様に、現在の原文だけを診断用に保持する。
                self.discard();
                loader.replace_source_map(SourceMap::new(), None);
                let _ = source.register(&mut loader.source_map, &entry);
                return Err(error.into());
            }
        };
        if replaced {
            self.hits += 1;
            let snapshot = self.previous.as_ref().unwrap();
            loader.replace_source_map(
                snapshot.loaded.source_map.clone(), Some(snapshot.layout.surface.clone()),
            );
            return Ok(Cow::Borrowed(&snapshot.loaded));
        }

        // 古い木を解放してから通常の読み込みを開始する。読み込み失敗時も保持しない。
        self.discard();
        let mut layout = None;
        let mut observed = BTreeSet::new();
        let mut complete = eligible;
        let mut provider = |path: &PathBuf| {
            if let Some((&key, file)) = overlay.get_key_value(path.as_path()) {
                if complete {
                    if path == &entry || observed.len() >= MAX_FILES {
                        complete = false;
                    } else {
                        observed.insert(key);
                    }
                }
                return Ok(file.source());
            }
            if !path.starts_with(&root) {
                complete = false;
            }
            sources.get(path).map(|source| (*source).to_string()).ok_or_else(|| missing(path))
        };
        if overrides {
            let result = loader.load_entry_with_provider(path, source, &mut provider);
            cache.record_stdlib_override_load(loader.bundled_analysis_stats());
            return result.map(Cow::Owned);
        }
        let mut loaded = loader.load_inline_with_provider_and_cache_maybe_collecting_nepl_meta_edge_probes(
            path.clone(), source, &mut provider, cache, false, None,
            eligible.then_some(&mut layout),
        )?;
        let Some(layout) = layout.filter(|_| complete) else {
            return Ok(Cow::Owned(loaded));
        };
        let Some((files, tracked)) =
            Self::retained_files_and_overlay(&loaded, loader, overlay, observed)
        else {
            return Ok(Cow::Owned(loaded));
        };
        #[cfg(target_has_atomic = "ptr")]
        loaded.source_map.begin_entry_edits(loaded.module.root.span.file_id);
        self.stores += 1;
        let snapshot = self.previous.insert(Snapshot {
            entry,
            requested: path,
            stdlib_root: loader.stdlib_root.clone(),
            namespace: cache.namespace_hash.clone(),
            sources,
            analysis: loader.bundled.as_ref().map(bundled::BundledRecords::slices),
            analysis_enabled: cache.bundled_analysis_enabled(),
            mode,
            files,
            overlay: tracked,
            layout,
            loaded,
        });
        Ok(Cow::Borrowed(&snapshot.loaded))
    }
}
