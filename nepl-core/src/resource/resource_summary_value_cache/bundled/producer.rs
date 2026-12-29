//! 配布元での初期化検査。新しいキャッシュで全段階を検査し、成功後にだけ出力する。

use crate::compiler::prepare_module_for_codegen_with_source_map_dependency_public_surface_hash_and_resource_summary_value_cache;
use crate::error::CoreError;
use crate::resource::ResourceCheckReport;

use super::*;

mod merge;
use merge::CheckedUnits;

#[derive(Debug)]
pub(super) enum Collection {
    Pending(BTreeSet<(u32, u32, u32)>),
    Verified(BTreeMap<String, FileChecks>),
}

impl ResourceSummaryValueCache {
    /// 配布物に実際に残ったファイルの仮想絶対パスを辞書順に返す。
    /// 依存先の本文照合に必要な、関数の記録がないファイルも含む。
    pub fn bundled_initialized_check_paths(bytes: &[u8]) -> Option<Vec<String>> {
        Some(Bundle::decode(bytes)?.files.into_keys().collect())
    }

    /// 仮想ルートから標準ライブラリを import した、entry を持たない配布用の入力を受け取る。
    /// 利用者のプログラムや外部から読み込んだ proof に由来する値は入力に含めない。
    /// 検査が成功し、配布対象の関数が一つもない場合に限り `Ok(None)` を返す。
    pub fn build_bundled_initialized_checks(
        module: &crate::ast::Module,
        sources: &SourceMap,
        stdlib_hash: u64,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        let mut checked = CheckedUnits::default();
        if let Some(bundle) = Self::check_library_unit(
            module, sources, stdlib_hash, BuildProfile::Release,
        )? {
            checked.add(bundle, sources)?;
        }
        checked.encode()
    }

    /// 検査単位ごとに新しい型環境と資源検査を用いる。失敗した単位は診断だけを返し、
    /// 他の単位で検査を完了した関数を一つの配布物にまとめる。
    pub fn build_bundled_initialized_check_units<'a>(
        units: impl IntoIterator<Item = (&'a str, &'a crate::ast::Module, &'a SourceMap)>,
        stdlib_hash: u64,
        report: impl FnMut(&str, &CoreError, &SourceMap),
    ) -> Result<Option<Vec<u8>>, CoreError> {
        Self::build_bundled_initialized_check_units_with_profile(
            units, stdlib_hash, BuildProfile::Release, report,
        )
    }

    /// 同じ構文木を使っていても、条件付きの定義は要求した profile で選択する。
    /// 単位の併合と検査結果の収集は profile ごとに独立して行う。
    pub fn build_bundled_initialized_check_units_with_profile<'a>(
        units: impl IntoIterator<Item = (&'a str, &'a crate::ast::Module, &'a SourceMap)>,
        stdlib_hash: u64,
        profile: BuildProfile,
        mut report: impl FnMut(&str, &CoreError, &SourceMap),
    ) -> Result<Option<Vec<u8>>, CoreError> {
        let mut checked = CheckedUnits::default();
        for (name, module, sources) in units {
            match Self::check_library_unit(module, sources, stdlib_hash, profile) {
                Ok(Some(bundle)) => checked.add(bundle, sources)?,
                Ok(None) => {}
                Err(error) => report(name, &error, sources),
            }
        }
        checked.encode()
    }

    fn check_library_unit(
        module: &crate::ast::Module,
        sources: &SourceMap,
        stdlib_hash: u64,
        profile: BuildProfile,
    ) -> Result<Option<Bundle>, CoreError> {
        // 総称関数は一通りの具体化しかなくても配布しない。呼び出し側を検査する前に
        // 元のトップレベル宣言と照合し、依存先としても使用しない。
        let mut declarations = BTreeSet::new();
        for item in &module.root.items {
            let crate::ast::Stmt::FnDef(def) = item else { continue };
            if !def.is_lambda && def.type_params.is_empty() {
                let span = def.name.span;
                let file = sources.path(span.file_id).ok_or(CoreError::Internal(
                    "the library function has no source file",
                ))?;
                if canonical_path(file.as_str()).starts_with("/stdlib/") {
                    declarations.insert((span.file_id.0, span.start, span.end));
                }
            }
        }
        let mut cache = Self::new();
        cache.disable_stable_entry_collection();
        cache.bundled.collecting = Some(Collection::Pending(declarations));
        let program = prepare_module_for_codegen_with_source_map_dependency_public_surface_hash_and_resource_summary_value_cache(
            module, CompileTarget::Wasi, profile, false,
            Some(sources), None, Some(&mut cache),
        )?;
        let Some(Collection::Verified(files)) = cache.bundled.collecting else {
            return Err(CoreError::Internal(
                "the initialization check report does not match the library module",
            ));
        };
        if files.values().all(|file| file.records.is_empty()) {
            return Ok(None);
        }
        let header = program.resource_summary_proof_header;
        let bundle = Bundle {
            compiler: header.compiler_identity_hash,
            target: header.target_hash,
            profile: header.profile_hash,
            private_effect: header.private_effect_policy_hash.ok_or(CoreError::Internal(
                "the library check has no private effect policy",
            ))?,
            stdlib: stdlib_hash,
            files,
        };
        Ok(Some(bundle))
    }

    pub(crate) fn capture_bundled_initialized_checks(
        &mut self,
        context: &ResourceSummaryValueCacheContext,
        sources: &SourceMap,
        module: &ResourceModule,
        types: &TypeCtx,
        report: &ResourceCheckReport,
    ) {
        if let Some(Collection::Pending(declarations)) = &self.bundled.collecting {
            self.bundled.collecting = checked_files(
                context, sources, module, types, report, declarations,
            ).map(Collection::Verified);
        }
    }
}

pub(super) fn checked_files(
    context: &ResourceSummaryValueCacheContext,
    sources: &SourceMap,
    module: &ResourceModule,
    types: &TypeCtx,
    report: &ResourceCheckReport,
    declarations: &BTreeSet<(u32, u32, u32)>,
) -> Option<BTreeMap<String, FileChecks>> {
    if module.entry.is_some() || !report.diagnostics.is_empty()
        || module.functions.len() != report.functions.len()
    {
        return None;
    }
    let mut files = BTreeMap::new();
    let mut paths = Vec::new();
    for (path, text, caps, imports) in sources.resource_files() {
        let path = canonical_path(path).into_owned();
        if path.starts_with("/stdlib/") {
            let mut file = FileChecks::default();
            file.policy = caps.stable_scoped_policy_hash(&path, text, 0, text.len().try_into().ok()?)?;
            for (name, to) in imports {
                file.imports.insert(name.clone(), canonical_path(to.as_str()).into_owned());
            }
            if files.insert(path.clone(), file).is_some() {
                return None;
            }
        }
        paths.push(path);
    }
    if module.functions.iter().zip(&report.functions).any(|(function, checked)| function.name != checked.name) {
        return None;
    }
    let records = dependencies::checked(
        context, sources, module, types,
        |index, function| {
            let span = function.span;
            let checked = &report.functions[index];
            (checked.auto_drop_points.is_empty()
                && declarations.contains(&(span.file_id.0, span.start, span.end)))
                .then_some(checked.deferred)
        },
        |pass, body| Some(Record { body, pass }),
    );
    for (function, record) in module.functions.iter().zip(records) {
        let Some(record) = record else { continue };
        let span = function.span;
        let path = paths.get(span.file_id.0 as usize)?;
        files.get_mut(path)?.records.insert((span.start, span.end), record);
    }
    Some(files)
}
