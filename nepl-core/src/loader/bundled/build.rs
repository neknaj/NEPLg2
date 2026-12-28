//! 同じコンパイラで各モジュールを解析し、実行環境に依存しない順序で格納する。

use super::*;
use std::io::{self, Error, ErrorKind};

#[cfg(test)]
mod measure;

// 通常の配布物の生成では元の式だけを評価する。
macro_rules! stage {
    ($report:ident.$phase:ident, $work:expr) => {{
        #[cfg(not(test))]
        {
            $work
        }
        #[cfg(test)]
        {
            match $report.as_deref_mut() {
                Some(report) => measure::timed(&mut report.$phase, || $work),
                None => $work,
            }
        }
    }};
}

fn u32_bytes(n: usize) -> io::Result<[u8; 4]> {
    u32::try_from(n).map(u32::to_le_bytes).map_err(|_| {
        Error::new(
            ErrorKind::InvalidData,
            "stdlib index exceeds 32-bit offset range",
        )
    })
}

impl BundledAnalysis<'_> {
    /// 配布対象のソースを解析する。利用側でしか型引数の個数を決定できない
    /// 部品は、宣言の一覧だけを格納し、読み込み時に構文を解析する。
    pub fn build(root: &Path, sources: &BTreeMap<String, String>) -> io::Result<Vec<u8>> {
        Self::build_index(
            root,
            sources,
            #[cfg(test)]
            None,
        )
    }

    fn build_index(
        root: &Path,
        sources: &BTreeMap<String, String>,
        #[cfg(test)] mut report: Option<&mut measure::Build>,
    ) -> io::Result<Vec<u8>> {
        let loader = Loader::new(root.to_path_buf());
        let mut cache = ShallowTypeArityHintCache::new();
        let mut outlines = BTreeMap::new();
        for (name, src) in sources {
            let canon = loader.stdlib_root.join(name);
            let lex = stage!(report.lex_outline, lexer::lex(LOCAL_FILE, src));
            if lex
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Error)
            {
                continue;
            }
            let outline = stage!(report.outline, Loader::source_outline(&lex));
            let bytes = stage!(report.encode_outline, postcard::to_allocvec(&outline))
                .map_err(|e| Error::new(ErrorKind::InvalidData, e.to_string()))?;
            let surface = stage!(report.resolve, outline.resolve(&loader, &canon));
            cache.insert(
                canon.clone(),
                ShallowTypeArityHintCacheEntry {
                    surface: SharedAritySurface::new(surface),
                    complete_hints: None,
                    merged_declarations: None,
                },
            );
            outlines.insert(name, (canon, bytes));
        }

        let mut index = Vec::with_capacity(HEADER + outlines.len() * INDEX_ENTRY);
        index.extend_from_slice(MAGIC);
        index.extend_from_slice(&u32_bytes(outlines.len())?);
        let mut data = Vec::new();
        for (name, (canon, outline)) in outlines {
            let src = &sources[name];
            let hints = stage!(
                report.hints,
                loader.imported_type_arity_hints_with(
                    &canon,
                    LOCAL_FILE,
                    src,
                    &mut cache,
                    false,
                    &mut |p| Err(LoaderError::Io(format!("external dependency: {p:?}"))),
                    None,
                )
            );
            let (hints_hash, ast) = match hints {
                Ok(hints) => {
                    let hash = hash_type_arity_hints(&hints);
                    let lex = stage!(report.lex_module, lexer::lex(LOCAL_FILE, src));
                    let (parsed, trace) = stage!(
                        report.parse,
                        parser::parse_with_arity_trace(
                            lex,
                            hints,
                            Some(parser::ArityTrace::default()),
                        )
                    );
                    let ast = parsed
                        .module
                        .filter(|_| {
                            !parsed
                                .diagnostics
                                .iter()
                                .any(|d| d.severity == Severity::Error)
                        })
                        .map(|module| {
                            stage!(
                                report.encode_module,
                                postcard::to_allocvec(&(trace.unwrap(), module))
                            )
                        })
                        .transpose()
                        .map_err(|e| Error::new(ErrorKind::InvalidData, e.to_string()))?
                        .unwrap_or_default();
                    (hash, ast)
                }
                Err(_) => (0, Vec::new()),
            };
            let compressed = stage!(
                report.compress,
                lz4_flex::block::compress_with_dict(&ast, src.as_bytes())
            );
            let record = Record {
                path: name.as_bytes(),
                outline: &outline,
                module: &compressed,
                module_len: ast.len(),
                source_hash: fnv1a64(src.as_bytes()),
                hints_hash,
                checksum: 0,
            };
            for n in [
                data.len(),
                name.len(),
                outline.len(),
                compressed.len(),
                ast.len(),
            ] {
                index.extend_from_slice(&u32_bytes(n)?);
            }
            index.extend_from_slice(&record.source_hash.to_le_bytes());
            index.extend_from_slice(&hints_hash.to_le_bytes());
            index.extend_from_slice(&record.checksum().to_le_bytes());
            data.extend_from_slice(record.path);
            data.extend_from_slice(record.outline);
            data.extend_from_slice(record.module);
        }
        index.extend_from_slice(&data);
        #[cfg(test)]
        if let Some(report) = report {
            report.surfaces = cache;
        }
        Ok(index)
    }
}
