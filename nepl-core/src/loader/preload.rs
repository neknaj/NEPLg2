//! 一回の読み込みで型引数の個数と依存先を共有する。
//! 入力が不変の場合は、予備解析で取得した本文を本解析の SourceMap へ移す。

use super::*;
use core::cell::OnceCell;
use core::num::NonZeroUsize;
use std::path::Path;

#[cfg(test)]
mod tests;

/// 正規化したパスごとに宣言と公開依存先を記録する。循環の探索中に取得した
/// 局所的な宣言も保持し、推移的な結果の再利用は探索が完了した場合に限る。
/// 一回の読み込みで本文が不変の場合に限り、予備解析の文字列も一時的に保持する。
#[derive(Debug, Default)]
pub(super) struct ShallowTypeArityHintCache {
    entries: BTreeMap<PathBuf, (ShallowTypeArityHintCacheEntry, Option<NonZeroUsize>)>,
    pending: Option<PendingSources>,
    resolved_imports: BTreeMap<PathBuf, PathBuf>,
}

/// 本文に対する照合値は同じ所有者と共に移す。未計算ならそのまま未計算とする。
#[derive(Debug)]
pub(super) struct PendingSource {
    text: String,
    hash: OnceCell<u64>,
}

impl PendingSource {
    pub(super) fn register<'a>(
        self,
        map: &'a mut SourceMap,
        path: &PathBuf,
    ) -> (FileId, LoaderSource<'a>) {
        let (file, mut source) = LoaderSource::register(map, path, self.text);
        source.hash = self.hash;
        (file, source)
    }
}

#[derive(Debug, Default)]
struct PendingSources {
    files: Vec<Option<PendingSource>>,
    bytes: usize,
}

impl PendingSources {
    /// 一回の読み込みで保持する累計を制限する。大きい入力は通常どおり再取得する。
    fn store(&mut self, text: String, hash: OnceCell<u64>) -> Option<NonZeroUsize> {
        let bytes = self.bytes.checked_add(text.capacity())?;
        if self.files.len() >= entry_edit::MAX_FILES || bytes > entry_edit::MAX_DEPENDENCY_BYTES {
            return None;
        }
        self.bytes = bytes;
        self.files.push(Some(PendingSource { text, hash }));
        NonZeroUsize::new(self.files.len())
    }

    fn take(&mut self, slot: NonZeroUsize) -> Option<PendingSource> {
        self.files.get_mut(slot.get() - 1)?.take()
    }
}

impl ShallowTypeArityHintCache {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn for_snapshot() -> Self {
        Self { pending: Some(PendingSources::default()), ..Self::default() }
    }

    /// ファイルから読み込む場合は、宣言と本文で同じ解決先を使う。
    /// 親ディレクトリの指定はシンボリックリンクの解決が済むまで保持する。
    pub(super) fn resolve_import(&mut self, loader: &Loader, base: &PathBuf, spec: &str) -> PathBuf {
        let path = loader.import_path(base, spec);
        self.resolved_imports.entry(path).or_insert_with_key(canonicalize_path).clone()
    }

    pub(super) fn filesystem_surface(
        &mut self,
        loader: &Loader,
        path: &PathBuf,
        file: FileId,
        src: &LoaderSource<'_>,
    ) -> SharedAritySurface {
        if let Some(entry) = self.get(path) {
            return entry.surface.clone();
        }
        let surface = loader.compute_source_arity_surface_with(
            path, file, src, &mut |spec| self.resolve_import(loader, path, spec),
        );
        let surface = SharedAritySurface::new(surface);
        self.insert(path.clone(), ShallowTypeArityHintCacheEntry {
            surface: surface.clone(),
            complete_hints: None,
            merged_declarations: None,
        });
        surface
    }

    pub(super) fn insert(&mut self, path: PathBuf, entry: ShallowTypeArityHintCacheEntry) {
        self.entries.insert(path, (entry, None));
    }

    pub(super) fn insert_preloaded(
        &mut self,
        path: PathBuf,
        entry: ShallowTypeArityHintCacheEntry,
        text: String,
        hash: OnceCell<u64>,
    ) {
        let slot = self.pending.as_mut().and_then(|pending| pending.store(text, hash));
        self.entries.insert(path, (entry, slot));
    }

    pub(super) fn acquire(
        &mut self,
        path: &PathBuf,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
    ) -> Result<PendingSource, LoaderError> {
        let pending = self.pending.as_mut().and_then(|sources| {
            let (_, slot) = self.entries.get_mut(path)?;
            sources.take(slot.take()?)
        });
        match pending {
            Some(source) => Ok(source),
            None => Ok(PendingSource { text: provider(path)?, hash: OnceCell::new() }),
        }
    }

    /// 本解析の順番で FileId を割り当てる。予備解析の順序は診断位置に影響しない。
    pub(super) fn register<'a>(
        &mut self,
        map: &'a mut SourceMap,
        path: &PathBuf,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
    ) -> Result<(FileId, LoaderSource<'a>), LoaderError> {
        Ok(self.acquire(path, provider)?.register(map, path))
    }

    pub(super) fn get(&self, path: &Path) -> Option<&ShallowTypeArityHintCacheEntry> {
        self.entries.get(path).map(|(entry, _)| entry)
    }

    pub(super) fn get_mut(&mut self, path: &Path) -> Option<&mut ShallowTypeArityHintCacheEntry> {
        self.entries.get_mut(path).map(|(entry, _)| entry)
    }

    pub(super) fn contains_key(&self, path: &Path) -> bool {
        self.entries.contains_key(path)
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
}
