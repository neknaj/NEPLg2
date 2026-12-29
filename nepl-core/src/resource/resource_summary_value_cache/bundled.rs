//! 配布する標準ライブラリで、依存する呼び出し先まで照合できる関数の初期化検査。
//! 利用者のソース、関数番号、型番号、前回の namespace は保存しない。
//! 配布物を組み込んだ処理系からだけ供給し、外部 proof の入出力と分離する。

use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::compiler::{BuildProfile, CompileTarget, ResourceSummaryCacheNamespaceKey};
use crate::resource::{ResourceCheckDeferred, ResourceFunction, ResourceFunctionCheck, ResourceModule};
use crate::source_map::SourceMap;
use crate::span::FileId;
use crate::types::TypeCtx;

use super::{ResourceSummaryProofArtifactHeader, ResourceSummaryValueCache, ResourceSummaryValueCacheContext};

mod dependencies;
mod leaf;
mod paths;
use paths::{LibraryRoot, MatchedFile};
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
mod producer;
#[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
mod tests;

const MAGIC: &[u8; 8] = b"NEPLCHK1";
type Provider = fn(&str) -> Option<&'static str>;

fn canonical_path(path: &str) -> Cow<'_, str> {
    #[cfg(windows)]
    if path.contains('\\') {
        return Cow::Owned(path.replace('\\', "/"));
    }
    Cow::Borrowed(path)
}

#[derive(Default, Debug)]
pub(super) struct BundledChecks {
    installed: Option<InstalledChecks>,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
    collecting: Option<producer::Collection>,
}

#[derive(Debug)]
struct InstalledChecks {
    bundles: InstalledBundles,
    provider: Provider,
    root: LibraryRoot,
}

/// 単独の配布物は登録時に検証する。複数の profile を扱うセッションでは、
/// 最初に要求された時点で各配布物を一度だけ展開し、失敗した側も記録する。
#[derive(Debug)]
enum InstalledBundles {
    Single(Bundle),
    ByProfile { debug: ProfileData, release: ProfileData },
}

#[derive(Debug)]
enum ProfileData {
    Pending(&'static [u8]),
    Decoded(Option<Bundle>),
}

impl InstalledBundles {
    fn get(&mut self, profile: BuildProfile) -> Option<&Bundle> {
        let data = match self {
            Self::Single(bundle) => return Some(bundle),
            Self::ByProfile { debug, release } => match profile {
                BuildProfile::Debug => debug,
                BuildProfile::Release => release,
            },
        };
        if let ProfileData::Pending(bytes) = data {
            *data = ProfileData::Decoded(Bundle::decode(bytes));
        }
        match data {
            ProfileData::Decoded(bundle) => bundle.as_ref(),
            ProfileData::Pending(_) => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Bundle {
    compiler: u64,
    target: u64,
    profile: u64,
    private_effect: u64,
    stdlib: u64,
    files: BTreeMap<String, FileChecks>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct FileChecks {
    imports: BTreeMap<String, String>,
    policy: u64,
    records: BTreeMap<(u32, u32), Record>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    body: Vec<u8>,
    pass: ResourceCheckDeferred,
}

impl Bundle {
    fn decode(bytes: &[u8]) -> Option<Self> {
        let data = bytes.strip_prefix(MAGIC)?;
        let expected = u64::from_le_bytes(data.get(..8)?.try_into().ok()?);
        let payload = &data[8..];
        if super::neplproof_payload_hash(payload) != expected {
            return None;
        }
        let (bundle, rest) = postcard::take_from_bytes::<Self>(payload).ok()?;
        (rest.is_empty() && !bundle.files.is_empty()).then_some(bundle)
    }

    fn supports(namespace: &ResourceSummaryCacheNamespaceKey) -> bool {
        namespace.target == CompileTarget::Wasi && !namespace.test_mode
    }

    fn accepts(
        &self,
        namespace: &ResourceSummaryCacheNamespaceKey,
        header: ResourceSummaryProofArtifactHeader,
    ) -> bool {
        Self::supports(namespace)
            && self.profile == crate::compiler::resource_summary_proof_profile_hash(namespace.profile)
            && header.compiler_identity_hash == self.compiler
            && header.target_hash == self.target
            && header.profile_hash == self.profile
            && header.private_effect_policy_hash == Some(self.private_effect)
            && header.stdlib_content_hash == Some(self.stdlib)
            && header.resource_summary_namespace_hash == namespace.stable_hash
            && header.dependency_public_surface_hash == namespace.dependency_public_surface_hash
            && namespace.dependency_public_surface_hash.is_some()
    }
}

impl ResourceSummaryValueCache {
    /// ビルド時に同じ処理系で検査し、プログラムに埋め込んだデータ専用である。
    /// 破損や欠落があれば登録を解除し、各関数を通常どおり検査する。
    /// VFS や外部から読み込んだ proof を渡してはならない。
    pub fn install_bundled_initialized_checks(
        &mut self,
        bytes: &'static [u8],
        provider: fn(&str) -> Option<&'static str>,
    ) {
        self.install_checks(bytes, provider, Some(LibraryRoot::Virtual));
    }

    /// ビルド時に profile ごとに独立して検査した配布物を登録する。
    /// 本文の供給元は両者で共有する。欠落や破損があれば、その profile だけ通常の
    /// 検査に戻す。VFS や利用者が提供する proof は受け取らない。
    pub fn install_bundled_initialized_check_profiles(
        &mut self,
        debug: &'static [u8],
        release: &'static [u8],
        provider: fn(&str) -> Option<&'static str>,
    ) {
        self.bundled.installed = (!self.stable_entry_collection_enabled
            && (!debug.is_empty() || !release.is_empty()))
            .then_some(InstalledChecks {
                bundles: InstalledBundles::ByProfile {
                    debug: ProfileData::Pending(debug),
                    release: ProfileData::Pending(release),
                },
                provider,
                root: LibraryRoot::Virtual,
            });
    }

    /// 配布した検査結果と本文を、ローダーに指定した標準ライブラリの配置に対応付ける。
    /// provider は配布物の仮想絶対パスを受け取り、実行ファイルに埋め込んだ本文を返す。
    /// ルートを解決できない場合は以前の登録も解除し、通常の検査を行う。
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
    pub fn install_bundled_initialized_checks_for_stdlib_root(
        &mut self,
        bytes: &'static [u8],
        provider: fn(&str) -> Option<&'static str>,
        stdlib_root: &std::path::Path,
    ) {
        self.install_checks(bytes, provider, LibraryRoot::native(stdlib_root));
    }

    fn install_checks(&mut self, bytes: &[u8], provider: Provider, root: Option<LibraryRoot>) {
        self.bundled.installed = root
            .filter(|_| !self.stable_entry_collection_enabled)
            .and_then(|root| Some(InstalledChecks {
                bundles: InstalledBundles::Single(Bundle::decode(bytes)?),
                provider,
                root,
            }));
    }

    pub(crate) fn has_bundled_initialized_checks(&self) -> bool {
        self.bundled.installed.is_some()
    }

    pub(crate) fn match_bundled_initialized_checks(
        &mut self,
        context: &mut ResourceSummaryValueCacheContext,
        sources: &SourceMap,
        root: FileId,
        header: ResourceSummaryProofArtifactHeader,
        namespace: &ResourceSummaryCacheNamespaceKey,
        module: &ResourceModule,
        types: &TypeCtx,
    ) {
        context.bundled.clear();
        let Some(installed) = &mut self.bundled.installed else { return };
        if !Bundle::supports(namespace) || context.namespace_stable_hash() != namespace.stable_hash {
            return;
        }
        let Some(bundle) = installed.bundles.get(namespace.profile) else { return };
        if !bundle.accepts(namespace, header) {
            return;
        }
        let Some(files) = bundle.match_files(
            installed.provider, &installed.root, sources, root,
        ) else {
            return;
        };
        if files.iter().flatten().all(|file| file.checks.records.is_empty()) {
            return;
        }
        context.bundled = dependencies::checked_with_files(
            context, sources, module, types, Some(&files),
            |_, function| {
                let span = function.span;
                let file = files.get(span.file_id.0 as usize)?.as_ref()?;
                file.checks.records.get(&(span.start, span.end))
            },
            |record, body| (record.body == body).then_some(record.pass),
        );
    }

    pub(in crate::resource) fn replay_bundled_initialized_check(
        &mut self,
        function: &ResourceFunction,
        pass: ResourceCheckDeferred,
        op_count: usize,
    ) -> ResourceFunctionCheck {
        self.stats.resource_initialized_bundled_functions += 1;
        self.stats.resource_initialized_bundled_ops += op_count;
        ResourceFunctionCheck {
            name: function.name.clone(),
            final_cells: Vec::new(),
            final_collection_slots: Vec::new(),
            auto_drop_points: Vec::new(),
            deferred: pass,
        }
    }
}
