//! 標準ライブラリの各モジュールから、宣言の一覧と構文木を個別に復元する。
//! 依存先のパスは実行時の配置で決定し、型引数の個数が異なる構文木は使用しない。

use super::*;
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
mod build;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

const MAGIC: &[u8; 8] = b"NEPLSTD1";
const HEADER: usize = 12;
const INDEX_ENTRY: usize = 44;
const LOCAL_FILE: FileId = FileId(0);

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct SourceOutline {
    pub(super) local_type_arity_hints: Vec<(String, usize)>,
    pub(super) edges: Vec<SourceImportEdge<String>>,
    pub(super) no_prelude: bool,
}

impl SourceOutline {
    pub(super) fn resolve(self, loader: &Loader, base: &PathBuf) -> CachedAritySurface {
        let edges = self
            .edges
            .into_iter()
            .map(|edge| SourceImportEdge {
                kind: edge.kind,
                target_path: loader.resolve_path(base, &edge.target_path),
                visibility: edge.visibility,
                import_clause: edge.import_clause,
                test_dependency: edge.test_dependency,
                source_order: edge.source_order,
            })
            .collect();
        CachedAritySurface {
            local_type_arity_hints: self.local_type_arity_hints,
            edges,
            default_prelude_path: loader.resolve_path(base, "std/prelude_base"),
            no_prelude: self.no_prelude,
            implicit_default_prelude: true,
        }
    }
}

/// 実行中の処理系と一緒にビルドした標準ライブラリの解析結果。
/// 固定長の索引だけを参照し、必要なファイルの構文木を展開する。
#[derive(Clone, Copy, Debug)]
pub struct BundledAnalysis<'a> {
    index: &'a [u8],
    data: &'a [u8],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BundledAnalysisStats {
    pub outlines: u32,
    pub modules: u32,
    pub parsed: u32,
}

struct Record<'a> {
    path: &'a [u8],
    outline: &'a [u8],
    module: &'a [u8],
    module_len: usize,
    source_hash: u64,
    hints_hash: u64,
    checksum: u64,
}

fn u32_at(bytes: &[u8], start: usize) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.get(start..start + 4)?.try_into().ok()?) as usize)
}

fn u64_at(bytes: &[u8], start: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        bytes.get(start..start + 8)?.try_into().ok()?,
    ))
}

impl<'a> BundledAnalysis<'a> {
    pub fn open(bytes: &'a [u8]) -> Option<Self> {
        if !bytes.starts_with(MAGIC) {
            return None;
        }
        let len = u32_at(bytes, MAGIC.len())?.checked_mul(INDEX_ENTRY)?;
        let (index, data) = bytes.get(HEADER..)?.split_at_checked(len)?;
        Some(Self { index, data })
    }

    pub fn module_count(self) -> usize {
        self.index.len() / INDEX_ENTRY
    }

    fn record(self, i: usize) -> Option<Record<'a>> {
        let row = self.index.get(i.checked_mul(INDEX_ENTRY)?..)?;
        let data = self.data.get(u32_at(row, 0)?..)?;
        let (path, data) = data.split_at_checked(u32_at(row, 4)?)?;
        let (outline, data) = data.split_at_checked(u32_at(row, 8)?)?;
        let module = data.get(..u32_at(row, 12)?)?;
        Some(Record {
            path,
            outline,
            module,
            module_len: u32_at(row, 16)?,
            source_hash: u64_at(row, 20)?,
            hints_hash: u64_at(row, 28)?,
            checksum: u64_at(row, 36)?,
        })
    }

    fn lookup(self, path: &Path, source: &str) -> Option<Record<'a>> {
        let path = path.to_str()?;
        #[cfg(windows)]
        let path = path.replace('\\', "/");
        let (mut lo, mut hi) = (0, self.module_count());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let record = self.record(mid)?;
            match path.as_bytes().cmp(record.path) {
                core::cmp::Ordering::Less => hi = mid,
                core::cmp::Ordering::Greater => lo = mid + 1,
                core::cmp::Ordering::Equal => {
                    if record.source_hash != fnv1a64(source.as_bytes())
                        || record.checksum != record.checksum()
                    {
                        return None;
                    }
                    return Some(record);
                }
            }
        }
        None
    }
}

impl Record<'_> {
    fn checksum(&self) -> u64 {
        let mut hash = fnv1a64(self.path);
        hash_u64(&mut hash, self.source_hash);
        hash_u64(&mut hash, self.hints_hash);
        hash_u64(&mut hash, self.module_len as u64);
        hash_u64(&mut hash, self.outline.len() as u64);
        fnv1a64_update(&mut hash, self.outline);
        fnv1a64_update(&mut hash, self.module);
        hash
    }

    fn restore(&self, file: FileId, src: &str, hints: &[(String, usize)]) -> Option<Module> {
        if self.module_len == 0 {
            return None;
        }
        let mut buf = Vec::new();
        buf.try_reserve_exact(self.module_len).ok()?;
        buf.resize(self.module_len, 0);
        let written =
            lz4_flex::block::decompress_into_with_dict(self.module, &mut buf, src.as_bytes())
                .ok()?;
        if written != buf.len() {
            return None;
        }
        let ((trace, mut module), rest) =
            postcard::take_from_bytes::<(parser::ArityTrace, Module)>(&buf).ok()?;
        if !rest.is_empty()
            || (self.hints_hash != hash_type_arity_hints(hints) && !trace.matches(hints))
        {
            return None;
        }
        remap_module_file_id(&mut module, LOCAL_FILE, file);
        Some(module)
    }
}

impl Loader {
    pub fn with_bundled_analysis(mut self, bytes: &'static [u8]) -> Self {
        self.bundled = BundledAnalysis::open(bytes);
        self
    }

    pub fn bundled_analysis_stats(&self) -> BundledAnalysisStats {
        self.bundled_stats.get()
    }

    fn bundled_record(&self, path: &Path, src: &str) -> Option<Record<'static>> {
        self.bundled?
            .lookup(path.strip_prefix(&self.stdlib_root).ok()?, src)
    }

    pub(super) fn bundled_outline(&self, path: &PathBuf, src: &str) -> Option<CachedAritySurface> {
        let entry = self.bundled_record(path, src)?;
        let (outline, rest) = postcard::take_from_bytes::<SourceOutline>(entry.outline).ok()?;
        if !rest.is_empty() {
            return None;
        }
        let mut stats = self.bundled_stats.get();
        stats.outlines += 1;
        self.bundled_stats.set(stats);
        Some(outline.resolve(self, path))
    }

    pub(super) fn bundled_module(
        &self,
        path: &Path,
        file: FileId,
        src: &str,
        hints: &[(String, usize)],
    ) -> Option<Module> {
        let module = self
            .bundled_record(path, src)
            .and_then(|entry| entry.restore(file, src, hints));
        let mut stats = self.bundled_stats.get();
        if module.is_some() {
            stats.modules += 1;
        } else {
            stats.parsed += 1;
        }
        self.bundled_stats.set(stats);
        module
    }
}
