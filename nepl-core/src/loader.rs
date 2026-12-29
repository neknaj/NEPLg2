use crate::artifact::{
    nepl_meta_source_key_hash_for_source, NeplMetaImportClause, NeplMetaImportItem,
    NeplMetaModuleDependencyEdge, NeplMetaModuleDependencyKind, NeplMetaModuleSurface,
    NeplMetaVisibility,
};
use crate::ast::{
    remap_module_file_id, Directive, Effect, EnumDef, FnAlias, FnDef, ImplDef, ImportClause,
    Module, Stmt, StructDef, TraitCapability, TraitDef, TraitRef, TypeExpr, TypeParam, Visibility,
};
use crate::diagnostic::Severity;
use crate::error::CoreError;
use crate::lexer::{self, TokenKind};
use crate::parser;
use crate::source_capability::module_source_capabilities;
use crate::source_map::{CompilerMemoryType, SourceCapabilityUseSite};
use crate::span::FileId;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::result::Result;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::path::{Component, PathBuf};
extern crate std;

pub use crate::source_map::{SourceCapabilities, SourceMap, SourcePath};

mod bundled;
mod entry_edit;
mod entry_source;
mod preload;
use preload::ShallowTypeArityHintCache;
pub use bundled::{BundledAnalysis, BundledAnalysisStats};
pub use entry_edit::{BundledEdits, EditMode, OverlayText};
pub use entry_source::EntrySource;

const LOADER_SESSION_CACHE_VERSION: &str = "neplg2-loader-session-cache-v2";
const CACHED_MODULE_FILE_ID: FileId = FileId(u32::MAX - 1);
// 依存先を単独で解析する際のファイル番号。結合後の位置には使用しない。
const LOCAL_FILE: FileId = FileId(0);

/// 一度取得したソースの借用と、同じバイト列に対する照合値を保持する。
/// provider が同じパスの内容を変更すると、新しい借用で再計算する。
struct LoaderSource<'a> {
    text: &'a str,
    hash: core::cell::OnceCell<u64>,
    entry: Option<&'a EntrySource<'a>>,
}

impl<'a> LoaderSource<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            hash: core::cell::OnceCell::new(),
            entry: None,
        }
    }

    fn hash(&self) -> u64 {
        *self.hash.get_or_init(|| fnv1a64(self.text.as_bytes()))
    }

    fn register(sm: &'a mut SourceMap, path: &PathBuf, text: String) -> (FileId, Self) {
        let file = sm.add(path_to_source_label(path), text);
        let text = sm.get(file).expect("a new source is available in the source map");
        (file, Self::new(text))
    }
}

macro_rules! loader_log {
    ($($arg:tt)*) => {
        if crate::log::is_verbose() {
            std::eprintln!($($arg)*);
        }
    };
}

#[cfg(not(target_arch = "wasm32"))]
fn loader_stage_start() -> Option<std::time::Instant> {
    loader_stage_timing_enabled().then(std::time::Instant::now)
}

#[cfg(not(target_arch = "wasm32"))]
fn loader_stage_finish(stage: &str, path: &PathBuf, start: Option<std::time::Instant>) {
    if let Some(start) = start {
        std::eprintln!(
            "[loader-stage] {}={}us path={}",
            stage,
            start.elapsed().as_micros(),
            path.to_string_lossy()
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn loader_stage_timing_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("NEPL_LOADER_STAGE_TIMING").is_some())
}

#[cfg(target_arch = "wasm32")]
fn loader_stage_start() -> Option<()> {
    None
}

#[cfg(target_arch = "wasm32")]
fn loader_stage_finish(_stage: &str, _path: &PathBuf, _start: Option<()>) {}

#[derive(Debug)]
pub enum LoaderError {
    Io(String),
    Core(CoreError),
}

impl core::fmt::Display for LoaderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            LoaderError::Io(s) => write!(f, "IO error: {}", s),
            LoaderError::Core(e) => write!(f, "Core error: {:?}", e),
        }
    }
}

impl std::error::Error for LoaderError {}

impl From<CoreError> for LoaderError {
    fn from(e: CoreError) -> Self {
        LoaderError::Core(e)
    }
}

/// Result of loading sources.
#[derive(Debug, Clone)]
pub struct LoadResult {
    pub module: Module,
    pub source_map: SourceMap,
    pub module_surface: Option<NeplMetaModuleSurface>,
    pub nepl_meta_edge_probes: Vec<NeplMetaDependencyEdgePreTypecheckProbe>,
    pub materialized_public_surfaces: Vec<crate::typecheck::MaterializedPublicSurfaceInput>,
}

/// `.neplmeta` import/prelude edge probe に必要な loader-level envelope 入力。
///
/// この値は通常 loader が実際に load した dependency edge だけから作る。`#include` は
/// source merge 境界であり dependency artifact 境界ではないため、この probe には入れない。
/// target module の body/typecheck 結果は含めず、artifact store 側が pre-typecheck envelope
/// と import projection を照合できるだけの情報に限定する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeplMetaDependencyEdgePreTypecheckProbe {
    pub target_module_path: String,
    pub target_file_id: FileId,
    pub target_module_surface: NeplMetaModuleSurface,
    pub target_source_key_hash: u64,
    pub target_source_capability_policy_set_hash: Option<u64>,
    pub dependency_public_surface_hash: u64,
    pub import_clause: Option<NeplMetaImportClause>,
}

/// `.neplmeta` edge probe を typecheck materializer 入力へ変換する host callback。
///
/// loader は source path、FileId、source identity、dependency hash までを安定に計算できる。
/// 実際に artifact store を持つのは Web / CLI session なので、projection の成否はこの
/// callback に委譲する。`None` は通常 source merge fallback を意味する。
pub type NeplMetaDependencyEdgeMaterializer<'a> = dyn FnMut(
        &NeplMetaDependencyEdgePreTypecheckProbe,
    ) -> Option<crate::typecheck::TypedPublicSurfaceTable>
    + 'a;

/// Cumulative counters for a loader session cache.
///
/// The counters are intentionally about compiler query behavior, not wall-clock
/// time.  A caller can use them to prove that a warm compile avoided stdlib
/// parsing before judging the result with higher-level timing metadata.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoaderSessionCacheStats {
    pub bundled_analysis: BundledAnalysisStats,
    pub parsed_module_hits: usize,
    pub parsed_module_misses: usize,
    pub parsed_module_stores: usize,
    pub parsed_module_bypasses: usize,
    pub arity_surface_hits: usize,
    pub arity_surface_misses: usize,
    pub arity_surface_stores: usize,
    pub arity_surface_bypasses: usize,
    pub public_surface_hash_hits: usize,
    pub public_surface_hash_stores: usize,
    pub public_surface_hash_bypasses: usize,
    pub dependency_aggregate_public_surface_hash_hits: usize,
    pub dependency_aggregate_public_surface_hash_misses: usize,
    pub dependency_aggregate_public_surface_hash_stores: usize,
    pub dependency_aggregate_public_surface_hash_bypasses: usize,
    pub stdlib_override_bypasses: usize,
}

/// Session-local cache for pure loader queries.
///
/// This cache is designed for long-lived compiler sessions such as the Web
/// playground's `CompilerSession`.  It keeps only path/hash keyed stdlib
/// artifacts and never stores `SourceMap` or typed HIR state.  Cached parsed
/// modules are normalized to a neutral `FileId` and remapped into the fresh
/// `SourceMap` allocated for each compile, so diagnostic spans and source
/// capabilities still belong to the current load.
#[derive(Debug)]
pub struct LoaderSessionCache {
    namespace_hash: String,
    bundled_analysis_enabled: bool,
    content_addressed_stdlib_namespace: bool,
    parsed_modules: BTreeMap<LoaderParsedModuleKey, CachedParsedModule>,
    arity_surfaces: BTreeMap<LoaderAritySurfaceKey, SharedAritySurface>,
    dependency_aggregate_public_surfaces: BTreeMap<LoaderDependencyAggregatePublicSurfaceKey, u64>,
    dependency_aggregate_public_surfaces_by_source:
        BTreeMap<LoaderDependencyAggregatePublicSurfaceSourceKey, u64>,
    dependency_aggregate_public_surfaces_by_closed_source:
        BTreeMap<LoaderDependencyAggregatePublicSurfaceClosedSourceKey, u64>,
    stats: LoaderSessionCacheStats,
}

impl LoaderSessionCache {
    pub fn new(namespace_hash: impl Into<String>) -> Self {
        Self {
            namespace_hash: namespace_hash.into(),
            bundled_analysis_enabled: true,
            content_addressed_stdlib_namespace: false,
            parsed_modules: BTreeMap::new(),
            arity_surfaces: BTreeMap::new(),
            dependency_aggregate_public_surfaces: BTreeMap::new(),
            dependency_aggregate_public_surfaces_by_source: BTreeMap::new(),
            dependency_aggregate_public_surfaces_by_closed_source: BTreeMap::new(),
            stats: LoaderSessionCacheStats::default(),
        }
    }

    /// stdlib 全体の content hash を namespace に使う session cache を作る。
    ///
    /// bundled stdlib のように provider が不変で、どれか 1 ファイルでも変われば namespace
    /// 自体が変わる場合、dependency aggregate は child closure を毎回再帰確認しなくても
    /// path/source hash で安全に再利用できる。この constructor はその追加 cache を有効化する。
    pub fn new_content_addressed_stdlib(namespace_hash: impl Into<String>) -> Self {
        let mut cache = Self::new(namespace_hash);
        cache.content_addressed_stdlib_namespace = true;
        cache
    }

    /// 解析済みの配布物を使う場合と、全ソースを解析する場合の比較に用いる。
    pub fn set_bundled_analysis_enabled(&mut self, enabled: bool) {
        if enabled != self.bundled_analysis_enabled {
            self.clear();
            self.bundled_analysis_enabled = enabled;
        }
    }

    pub fn bundled_analysis_enabled(&self) -> bool {
        self.bundled_analysis_enabled
    }

    pub fn stats(&self) -> LoaderSessionCacheStats {
        self.stats
    }

    pub fn clear(&mut self) {
        self.parsed_modules.clear();
        self.arity_surfaces.clear();
        self.dependency_aggregate_public_surfaces.clear();
        self.dependency_aggregate_public_surfaces_by_source.clear();
        self.dependency_aggregate_public_surfaces_by_closed_source
            .clear();
        self.stats = LoaderSessionCacheStats::default();
    }

    pub fn record_stdlib_override_bypass(&mut self) {
        self.stats.stdlib_override_bypasses += 1;
    }

    /// VFS で標準ライブラリを置換した回は、復元・解析件数だけをセッションへ返す。
    /// ファイルや宣言、依存関係の探索結果はセッションに登録しない。
    pub fn record_stdlib_override_load(&mut self, delta: BundledAnalysisStats) {
        self.record_stdlib_override_bypass();
        self.record_analysis(delta);
    }

    fn record_analysis(&mut self, delta: BundledAnalysisStats) {
        let counts = &mut self.stats.bundled_analysis;
        counts.outlines = counts.outlines.saturating_add(delta.outlines);
        counts.modules = counts.modules.saturating_add(delta.modules);
        counts.parsed = counts.parsed.saturating_add(delta.parsed);
    }

    fn key_for(
        &self,
        canon: &PathBuf,
        src: &LoaderSource<'_>,
        type_arity_hints: &[(String, usize)],
    ) -> LoaderParsedModuleKey {
        LoaderParsedModuleKey {
            cache_version: String::from(LOADER_SESSION_CACHE_VERSION),
            namespace_hash: self.namespace_hash.clone(),
            path: canon.clone(),
            source_hash: src.hash(),
            type_arity_hints_hash: hash_type_arity_hints(type_arity_hints),
        }
    }

    fn arity_surface_key_for(
        &self,
        stdlib_root: &PathBuf,
        canon: &PathBuf,
        src: &LoaderSource<'_>,
    ) -> LoaderAritySurfaceKey {
        LoaderAritySurfaceKey {
            cache_version: String::from(LOADER_SESSION_CACHE_VERSION),
            namespace_hash: self.namespace_hash.clone(),
            stdlib_root: canonicalize_path(stdlib_root),
            path: canon.clone(),
            source_hash: src.hash(),
        }
    }

    fn get_parsed_module(&mut self, key: &LoaderParsedModuleKey) -> Option<&CachedParsedModule> {
        if let Some(entry) = self.parsed_modules.get(key) {
            self.stats.parsed_module_hits += 1;
            self.stats.public_surface_hash_hits += 1;
            Some(entry)
        } else {
            self.stats.parsed_module_misses += 1;
            None
        }
    }

    fn store_parsed_module(
        &mut self,
        key: LoaderParsedModuleKey,
        file_id: FileId,
        mut entry: CachedParsedModule,
    ) {
        remap_module_file_id(&mut entry.module, file_id, CACHED_MODULE_FILE_ID);
        self.stats.parsed_module_stores += 1;
        self.stats.public_surface_hash_stores += 1;
        self.parsed_modules.insert(key, entry);
    }

    fn record_parsed_module_bypass(&mut self) {
        self.stats.parsed_module_bypasses += 1;
    }

    fn get_arity_surface(&mut self, key: &LoaderAritySurfaceKey) -> Option<SharedAritySurface> {
        if let Some(entry) = self.arity_surfaces.get(key) {
            self.stats.arity_surface_hits += 1;
            Some(entry.clone())
        } else {
            self.stats.arity_surface_misses += 1;
            None
        }
    }

    fn store_arity_surface(&mut self, key: LoaderAritySurfaceKey, entry: SharedAritySurface) {
        self.stats.arity_surface_stores += 1;
        self.arity_surfaces.insert(key, entry);
    }

    fn record_arity_surface_bypass(&mut self) {
        self.stats.arity_surface_bypasses += 1;
    }

    fn record_public_surface_hash_bypass(&mut self) {
        self.stats.public_surface_hash_bypasses += 1;
    }

    fn dependency_aggregate_public_surface_key_for(
        &self,
        stdlib_root: &PathBuf,
        canon: &PathBuf,
        module_public_surface_hash: u64,
        dependency_aggregate_public_surface_hash: u64,
    ) -> LoaderDependencyAggregatePublicSurfaceKey {
        LoaderDependencyAggregatePublicSurfaceKey {
            cache_version: String::from(LOADER_SESSION_CACHE_VERSION),
            namespace_hash: self.namespace_hash.clone(),
            stdlib_root: canonicalize_path(stdlib_root),
            path: canon.clone(),
            module_public_surface_hash,
            dependency_aggregate_public_surface_hash,
        }
    }

    fn dependency_aggregate_public_surface_source_key_for(
        &self,
        stdlib_root: &PathBuf,
        canon: &PathBuf,
        source_hash: u64,
        dependency_aggregate_public_surface_hash: u64,
    ) -> LoaderDependencyAggregatePublicSurfaceSourceKey {
        // dependency aggregate の再計算では、child aggregate が同一で source token も同一なら、
        // module public surface hash を得るための full parse / module clone を繰り返す必要がない。
        // ただし child hash を key に含め、依存先の公開面変更を必ず stale miss にする。
        LoaderDependencyAggregatePublicSurfaceSourceKey {
            cache_version: String::from(LOADER_SESSION_CACHE_VERSION),
            namespace_hash: self.namespace_hash.clone(),
            stdlib_root: canonicalize_path(stdlib_root),
            path: canon.clone(),
            source_hash,
            dependency_aggregate_public_surface_hash,
        }
    }

    fn dependency_aggregate_public_surface_closed_source_key_for(
        &self,
        stdlib_root: &PathBuf,
        canon: &PathBuf,
        source_hash: u64,
    ) -> LoaderDependencyAggregatePublicSurfaceClosedSourceKey {
        LoaderDependencyAggregatePublicSurfaceClosedSourceKey {
            cache_version: String::from(LOADER_SESSION_CACHE_VERSION),
            namespace_hash: self.namespace_hash.clone(),
            stdlib_root: canonicalize_path(stdlib_root),
            path: canon.clone(),
            source_hash,
        }
    }

    fn get_dependency_aggregate_public_surface(
        &mut self,
        key: &LoaderDependencyAggregatePublicSurfaceKey,
    ) -> Option<u64> {
        if let Some(hash) = self.dependency_aggregate_public_surfaces.get(key) {
            self.stats.dependency_aggregate_public_surface_hash_hits += 1;
            Some(*hash)
        } else {
            self.stats.dependency_aggregate_public_surface_hash_misses += 1;
            None
        }
    }

    fn get_dependency_aggregate_public_surface_by_source(
        &mut self,
        key: &LoaderDependencyAggregatePublicSurfaceSourceKey,
    ) -> Option<u64> {
        if let Some(hash) = self.dependency_aggregate_public_surfaces_by_source.get(key) {
            self.stats.dependency_aggregate_public_surface_hash_hits += 1;
            Some(*hash)
        } else {
            None
        }
    }

    fn get_dependency_aggregate_public_surface_by_closed_source(
        &mut self,
        key: &LoaderDependencyAggregatePublicSurfaceClosedSourceKey,
    ) -> Option<u64> {
        if let Some(hash) = self
            .dependency_aggregate_public_surfaces_by_closed_source
            .get(key)
        {
            self.stats.dependency_aggregate_public_surface_hash_hits += 1;
            Some(*hash)
        } else {
            None
        }
    }

    fn store_dependency_aggregate_public_surface(
        &mut self,
        key: LoaderDependencyAggregatePublicSurfaceKey,
        hash: u64,
    ) {
        self.stats.dependency_aggregate_public_surface_hash_stores += 1;
        self.dependency_aggregate_public_surfaces.insert(key, hash);
    }

    fn store_dependency_aggregate_public_surface_source(
        &mut self,
        key: LoaderDependencyAggregatePublicSurfaceSourceKey,
        hash: u64,
    ) {
        self.dependency_aggregate_public_surfaces_by_source
            .insert(key, hash);
    }

    fn store_dependency_aggregate_public_surface_closed_source(
        &mut self,
        key: LoaderDependencyAggregatePublicSurfaceClosedSourceKey,
        hash: u64,
    ) {
        self.dependency_aggregate_public_surfaces_by_closed_source
            .insert(key, hash);
    }

    fn record_dependency_aggregate_public_surface_bypass(&mut self) {
        self.stats.dependency_aggregate_public_surface_hash_bypasses += 1;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct LoaderParsedModuleKey {
    cache_version: String,
    namespace_hash: String,
    path: PathBuf,
    source_hash: u64,
    type_arity_hints_hash: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct LoaderAritySurfaceKey {
    cache_version: String,
    namespace_hash: String,
    stdlib_root: PathBuf,
    path: PathBuf,
    source_hash: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct LoaderDependencyAggregatePublicSurfaceKey {
    cache_version: String,
    namespace_hash: String,
    stdlib_root: PathBuf,
    path: PathBuf,
    module_public_surface_hash: u64,
    dependency_aggregate_public_surface_hash: u64,
}

/// dependency aggregate の full key を作る前に使う source-level key。
///
/// 通常の aggregate key は module public surface hash を含むため、hit 判定の前に
/// module を parse して public surface を再計算する必要がある。この key は source token
/// hash と child aggregate hash を組み合わせ、source と依存閉包が同じ場合だけ parse 前に
/// hit できるようにする。body-only edit では source hash が変わるため保守的に miss し、
/// その後の既存 aggregate key が public surface 不変性を確認して再利用する。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct LoaderDependencyAggregatePublicSurfaceSourceKey {
    cache_version: String,
    namespace_hash: String,
    stdlib_root: PathBuf,
    path: PathBuf,
    source_hash: u64,
    dependency_aggregate_public_surface_hash: u64,
}

/// content-addressed stdlib namespace でだけ使う dependency aggregate key。
///
/// この key は child aggregate hash を含まない。安全に使えるのは、cache namespace が stdlib
/// 全体の内容 hash であり、依存先ファイルの変更が必ず新しい `LoaderSessionCache` へ分離される
/// 場合だけである。通常の mutable provider / test cache では使わず、従来の child hash 付き
/// key で依存閉包の変更を検出する。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct LoaderDependencyAggregatePublicSurfaceClosedSourceKey {
    cache_version: String,
    namespace_hash: String,
    stdlib_root: PathBuf,
    path: PathBuf,
    source_hash: u64,
}

#[derive(Debug, Clone)]
struct ShallowTypeArityHintCacheEntry {
    surface: SharedAritySurface,
    complete_hints: Option<Vec<(String, usize)>>,
    // 結合元の宣言は同じ読み込みの中だけで共有し、外部向けの要約には混ぜない。
    merged_declarations: Option<Rc<Vec<(String, usize)>>>,
}

#[derive(Debug, Clone)]
struct ShallowTypeArityHints {
    hints: Vec<(String, usize)>,
    complete: bool,
}

#[derive(Debug)]
struct CachedParsedModule {
    module: Module,
    capability_root: PathBuf,
    capabilities: SourceCapabilities,
    public_surface_dependency: SharedAritySurface,
    public_surface_hash: u64,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
enum SourceImportEdgeKind {
    Prelude,
    Import,
    Include,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
struct SourceImportEdge<P = PathBuf> {
    kind: SourceImportEdgeKind,
    target_path: P,
    visibility: Visibility,
    import_clause: Option<ImportClause>,
    test_dependency: bool,
    source_order: usize,
}

impl SourceImportEdge {
    fn public_reexport_eligible(&self) -> bool {
        match self.kind {
            SourceImportEdgeKind::Include => true,
            SourceImportEdgeKind::Import => {
                self.visibility == Visibility::Pub && self.import_clause.is_some()
            }
            SourceImportEdgeKind::Prelude => false,
        }
    }

    fn to_nepl_meta_edge(&self) -> NeplMetaModuleDependencyEdge {
        NeplMetaModuleDependencyEdge {
            kind: match self.kind {
                SourceImportEdgeKind::Prelude => NeplMetaModuleDependencyKind::Prelude,
                SourceImportEdgeKind::Import => NeplMetaModuleDependencyKind::Import,
                SourceImportEdgeKind::Include => NeplMetaModuleDependencyKind::Include,
            },
            target_path: canonical_path_string(&self.target_path),
            visibility: match self.visibility {
                Visibility::Pub => NeplMetaVisibility::Pub,
                Visibility::Private => NeplMetaVisibility::Private,
            },
            import_clause: self.import_clause.as_ref().map(nepl_meta_import_clause),
            public_reexport: self.public_reexport_eligible(),
            test_dependency: self.test_dependency,
            source_order: usize_to_u32_saturating(self.source_order),
        }
    }
}

/// 同じ解決結果を浅い走査、セッション、公開宣言の照合で共有する。
/// 再利用の判定にはパス、本文、解決先の内容を用いる。
#[cfg(target_has_atomic = "ptr")]
type SharedAritySurface = alloc::sync::Arc<CachedAritySurface>;
#[cfg(not(target_has_atomic = "ptr"))]
type SharedAritySurface = alloc::boxed::Box<CachedAritySurface>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedAritySurface {
    local_type_arity_hints: Vec<(String, usize)>,
    edges: Vec<SourceImportEdge>,
    default_prelude_path: PathBuf,
    no_prelude: bool,
    implicit_default_prelude: bool,
}

impl CachedAritySurface {
    fn prewarm_surface_hash(&self, is_root: bool, stdlib_root: &PathBuf) -> u64 {
        let mut hash = FNV_OFFSET_BASIS;
        fnv1a64_update(&mut hash, LOADER_SESSION_CACHE_VERSION.as_bytes());
        fnv1a64_update(&mut hash, &[0]);
        hash_path(&mut hash, stdlib_root);
        hash_bool(&mut hash, is_root);
        hash_bool(&mut hash, self.no_prelude);
        hash_bool(&mut hash, self.implicit_default_prelude);
        hash_path(&mut hash, &self.default_prelude_path);
        let mut dependency_edges = self.edges.iter().collect::<Vec<_>>();
        dependency_edges.sort_by_key(|edge| edge.source_order);
        for edge in dependency_edges {
            hash_source_import_edge(&mut hash, edge);
        }
        hash
    }

    fn preload_paths(&self, is_root: bool) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let mut seen = BTreeSet::new();
        let has_explicit_prelude = self
            .edges
            .iter()
            .any(|edge| edge.kind == SourceImportEdgeKind::Prelude);
        if is_root && self.implicit_default_prelude && !self.no_prelude && !has_explicit_prelude {
            push_unique_canonical_path(&mut paths, &mut seen, &self.default_prelude_path);
        }
        let mut dependency_edges = self.edges.iter().collect::<Vec<_>>();
        dependency_edges.sort_by_key(|edge| edge.source_order);
        for edge in dependency_edges.into_iter().filter(|edge| {
            matches!(
                edge.kind,
                SourceImportEdgeKind::Prelude
                    | SourceImportEdgeKind::Import
                    | SourceImportEdgeKind::Include
            )
        }) {
            push_unique_canonical_path(&mut paths, &mut seen, &edge.target_path);
        }
        paths
    }

    fn has_merged_parts(&self) -> bool {
        self.edges
            .iter()
            .any(|edge| matches!(edge.import_clause, Some(ImportClause::Merge)))
    }

    fn exported_type_arity_paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let mut seen = BTreeSet::new();
        let mut reexport_edges = self.edges.iter().collect::<Vec<_>>();
        reexport_edges.sort_by_key(|edge| edge.source_order);
        for edge in reexport_edges
            .into_iter()
            .filter(|edge| {
                edge.public_reexport_eligible()
                    || matches!(edge.import_clause, Some(ImportClause::Merge))
            })
        {
            push_unique_canonical_path(&mut paths, &mut seen, &edge.target_path);
        }
        paths
    }

    fn to_nepl_meta_module_surface(
        &self,
        canonical_module_path: &PathBuf,
    ) -> NeplMetaModuleSurface {
        let edges = self
            .edges
            .iter()
            .map(SourceImportEdge::to_nepl_meta_edge)
            .collect::<Vec<_>>();
        NeplMetaModuleSurface::new(
            canonical_path_string(canonical_module_path),
            canonical_path_string(&self.default_prelude_path),
            self.no_prelude,
            self.implicit_default_prelude,
            edges,
        )
    }
}

/// Loader that builds a single merged module from an entry file,
/// preserving FileId/Span for diagnostics. #include inlines AST;
/// #import loads the module once and inlines its items (simple model).
#[derive(Debug)]
pub struct Loader {
    stdlib_root: PathBuf,
    source_map: SourceMap,
    loaded_entry_surface: Option<SharedAritySurface>,
    bundled: Option<bundled::BundledRecords>,
    bundled_stats: core::cell::Cell<BundledAnalysisStats>,
    #[cfg(test)]
    reused_surface_hashes: core::cell::Cell<usize>,
}

impl Loader {
    pub fn new(stdlib_root: PathBuf) -> Self {
        Self {
            stdlib_root: canonicalize_path(&stdlib_root),
            source_map: SourceMap::new(),
            loaded_entry_surface: None,
            bundled: None,
            bundled_stats: core::cell::Cell::default(),
            #[cfg(test)]
            reused_surface_hashes: core::cell::Cell::default(),
        }
    }

    fn replace_source_map(&mut self, map: SourceMap, root: Option<SharedAritySurface>) {
        self.source_map = map;
        self.loaded_entry_surface = root;
    }

    pub fn source_map(&self) -> &SourceMap {
        &self.source_map
    }

    /// ファイル入力の一回のコンパイルに用いる依存先の識別子。
    /// 宣言を収集し直す代わりに、読み込んだ全依存先の本文と解決済みの辺を含める。
    /// セッションの公開宣言だけを表す識別子とは別の名前空間に置く。
    pub fn loaded_dependency_snapshot_hash(&self) -> u64 {
        let mut hash = FNV_OFFSET_BASIS;
        hash_str(&mut hash, "filesystem-dependency-snapshot-v1");
        hash_path(&mut hash, &self.stdlib_root);
        for (index, (path, text, _, imports)) in self.source_map.resource_files().enumerate() {
            hash_str(&mut hash, path);
            if index != LOCAL_FILE.0 as usize {
                hash_str(&mut hash, text);
            }
            hash_u64(&mut hash, imports.len() as u64);
            for (name, target) in imports {
                hash_str(&mut hash, name);
                hash_str(&mut hash, target.as_str());
            }
        }
        hash
    }

    fn localize_merged_test_directives(
        &self,
        module: &mut Module,
        source_map: &SourceMap,
        root_surface: &NeplMetaModuleSurface,
    ) {
        if !module.root.items.iter().any(|item| {
            matches!(item, Stmt::Directive(Directive::Test { .. } | Directive::DependencyTest { .. }))
        }) {
            return;
        }
        let mut eligible = BTreeSet::new();
        eligible.insert(root_surface.canonical_module_path.clone());
        let mut pending = Vec::new();
        for edge in &root_surface.dependency_edges {
            if edge.kind == NeplMetaModuleDependencyKind::Include
                || edge.kind == NeplMetaModuleDependencyKind::Import && edge.test_dependency
            {
                if eligible.insert(edge.target_path.clone()) {
                    pending.push(edge.target_path.clone());
                }
            }
        }
        while let Some(path) = pending.pop() {
            let Some((file_id, source_path)) = source_map
                .iter_paths()
                .find(|(_, candidate)| candidate.to_string_lossy() == path)
            else {
                continue;
            };
            let Some(source) = source_map.get(file_id) else {
                continue;
            };
            let base = PathBuf::from(source_path.to_string_lossy());
            let surface = self.compute_source_arity_surface(&base, file_id, &LoaderSource::new(source));
            for edge in surface.edges {
                if edge.kind != SourceImportEdgeKind::Include
                    && !(edge.kind == SourceImportEdgeKind::Import && edge.test_dependency)
                {
                    continue;
                }
                let include = canonical_path_string(&edge.target_path);
                if eligible.insert(include.clone()) {
                    pending.push(include);
                }
            }
        }
        for item in &mut module.root.items {
            let (span, active) = match item {
                Stmt::Directive(Directive::Test { span }) => (*span, true),
                Stmt::Directive(Directive::DependencyTest { span }) => (*span, false),
                _ => continue,
            };
            let allowed = source_map
                .path(span.file_id)
                .map(|path| eligible.contains(path.to_string_lossy()))
                .unwrap_or(false);
            if allowed && !active {
                *item = Stmt::Directive(Directive::Test { span });
            } else if !allowed && active {
                *item = Stmt::Directive(Directive::DependencyTest { span });
            }
        }
    }

    /// Load an already-provided source string as a pseudo file (for stdin use).
    pub fn load_inline(&mut self, path: PathBuf, src: String) -> Result<LoadResult, LoaderError> {
        self.load_filesystem_entry(canonicalize_path(&path), src)
    }

    /// 宣言一覧と構文木は一回の読み込みで取得した同じ本文と解決先を使う。
    fn load_filesystem_entry(&mut self, path: PathBuf, src: String) -> Result<LoadResult, LoaderError> {
        let src = EntrySource::from(src);
        let mut shallow_type_arity_cache = ShallowTypeArityHintCache::for_snapshot();
        let module_surface = shallow_type_arity_cache
            .filesystem_surface(self, &path, LOCAL_FILE, &src.source())
            .to_nepl_meta_module_surface(&path);
        let mut sm = SourceMap::new();
        let mut cache: BTreeMap<PathBuf, Module> = BTreeMap::new();
        let mut processing: BTreeSet<PathBuf> = BTreeSet::new();
        let mut imported: BTreeSet<PathBuf> = BTreeSet::new();
        let mut module = match self.load_from_contents(
            path,
            src,
            &mut sm,
            &mut cache,
            &mut processing,
            &mut imported,
            &mut shallow_type_arity_cache,
            true,
        ) {
            Ok(m) => m,
            Err(e) => {
                self.replace_source_map(sm.clone(), None);
                return Err(e);
            }
        };
        self.localize_merged_test_directives(&mut module, &sm, &module_surface);
        self.replace_source_map(sm.clone(), None);
        Ok(LoadResult {
            module,
            source_map: sm,
            module_surface: Some(module_surface),
            nepl_meta_edge_probes: Vec::new(),
            materialized_public_surfaces: Vec::new(),
        })
    }

    pub fn load_inline_with_provider(
        &mut self,
        path: PathBuf,
        src: String,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
    ) -> Result<LoadResult, LoaderError> {
        self.load_entry_with_provider(path, src.into(), provider)
    }

    fn load_entry_with_provider(
        &mut self,
        path: PathBuf,
        src: EntrySource<'_>,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
    ) -> Result<LoadResult, LoaderError> {
        loader_log!("[Loader] load_inline_with_provider: path={:?}", path);
        let mut sm = SourceMap::new();
        let mut cache: BTreeMap<PathBuf, Module> = BTreeMap::new();
        let mut processing: BTreeSet<PathBuf> = BTreeSet::new();
        let mut imported: BTreeSet<PathBuf> = BTreeSet::new();
        let mut shallow_type_arity_cache = ShallowTypeArityHintCache::new();
        let (module_surface, _) = self.entry_surface(
            &path, &src, &mut shallow_type_arity_cache, None,
        );
        let mut module = match self.load_from_contents_with(
            path,
            src,
            &mut sm,
            &mut cache,
            &mut processing,
            &mut imported,
            &mut shallow_type_arity_cache,
            true,
            provider,
            None,
            None,
            None,
            None,
            None,
        ) {
            Ok(m) => m,
            Err(e) => {
                loader_log!("[Loader] load_inline_with_provider: failed: {:?}", e);
                self.replace_source_map(sm.clone(), None);
                return Err(e);
            }
        };
        self.localize_merged_test_directives(&mut module, &sm, &module_surface);
        loader_log!(
            "[Loader] load_inline_with_provider: success. cache_size={}",
            cache.len()
        );
        self.replace_source_map(sm.clone(), None);
        Ok(LoadResult {
            module,
            source_map: sm,
            module_surface: Some(module_surface),
            nepl_meta_edge_probes: Vec::new(),
            materialized_public_surfaces: Vec::new(),
        })
    }

    pub fn load_inline_with_provider_and_cache(
        &mut self,
        path: PathBuf,
        src: String,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
    ) -> Result<LoadResult, LoaderError> {
        self.load_inline_with_provider_and_cache_maybe_collecting_nepl_meta_edge_probes(
            path,
            src.into(),
            provider,
            session_cache,
            false,
            None,
            None,
        )
    }

    /// provider-backed source を dependency module として読み込む。
    ///
    /// root source として読み込む通常入口は、`#no_prelude` がない場合に既定 prelude を
    /// 自動注入する。`.neplmeta` dependency artifact producer は import/prelude edge の
    /// target を単体で検査するが、その target は元の root compile では非 root module として
    /// 読み込まれている。ここで root 扱いにすると、`std/prelude_base` 自身へ既定 prelude を
    /// 再注入して循環を作るため、明示的に non-root load として処理する。
    pub fn load_dependency_inline_with_provider_and_cache(
        &mut self,
        path: PathBuf,
        src: String,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        mut session_cache: Option<&mut LoaderSessionCache>,
    ) -> Result<LoadResult, LoaderError> {
        loader_log!(
            "[Loader] load_dependency_inline_with_provider_and_cache: path={:?}",
            path
        );
        let src = EntrySource::from(src);
        let mut sm = SourceMap::new();
        let mut cache: BTreeMap<PathBuf, Module> = BTreeMap::new();
        let mut processing: BTreeSet<PathBuf> = BTreeSet::new();
        let mut imported: BTreeSet<PathBuf> = BTreeSet::new();
        let mut shallow_type_arity_cache = ShallowTypeArityHintCache::new();
        let (module_surface, _) = self.entry_surface(
            &path, &src, &mut shallow_type_arity_cache, session_cache.as_deref_mut(),
        );
        let mut module = match self.load_from_contents_with(
            path,
            src,
            &mut sm,
            &mut cache,
            &mut processing,
            &mut imported,
            &mut shallow_type_arity_cache,
            false,
            provider,
            session_cache,
            None,
            None,
            None,
            None,
        ) {
            Ok(m) => m,
            Err(e) => {
                loader_log!(
                    "[Loader] load_dependency_inline_with_provider_and_cache: failed: {:?}",
                    e
                );
                self.replace_source_map(sm.clone(), None);
                return Err(e);
            }
        };
        self.localize_merged_test_directives(&mut module, &sm, &module_surface);
        loader_log!(
            "[Loader] load_dependency_inline_with_provider_and_cache: success. cache_size={}",
            cache.len()
        );
        self.replace_source_map(sm.clone(), None);
        Ok(LoadResult {
            module,
            source_map: sm,
            module_surface: Some(module_surface),
            nepl_meta_edge_probes: Vec::new(),
            materialized_public_surfaces: Vec::new(),
        })
    }

    /// `.neplmeta` dependency artifact を検査する呼び出し元だけが edge probe を収集する。
    ///
    /// 通常の compile path では root source と実際に使われる stdlib module の load だけで
    /// 十分であり、dependency edge ごとの envelope 入力を作る必要はない。artifact store が
    /// 空の段階まで probe 材料を作ると base compile の探索範囲を増やしてしまうため、
    /// 呼び出し元が再投影候補を持つときだけこの入口を使う。
    pub fn load_inline_with_provider_and_cache_collecting_nepl_meta_edge_probes(
        &mut self,
        path: PathBuf,
        src: String,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
    ) -> Result<LoadResult, LoaderError> {
        self.load_inline_with_provider_and_cache_maybe_collecting_nepl_meta_edge_probes(
            path,
            src.into(),
            provider,
            session_cache,
            true,
            None,
            None,
        )
    }

    /// `.neplmeta` edge projection が成功した import/prelude body を materialized surface に置換する。
    ///
    /// この入口は Web playground の warm compile 用である。loader は対象 source を通常通り
    /// current `SourceMap` に登録し、projection callback が成功した edge だけ依存 body の
    /// root item merge を省く。callback が `None` を返す edge は従来通り source merge へ戻る。
    pub fn load_inline_with_provider_and_cache_materializing_nepl_meta_edge_probes(
        &mut self,
        path: PathBuf,
        src: String,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
        edge_materializer: &mut NeplMetaDependencyEdgeMaterializer<'_>,
    ) -> Result<LoadResult, LoaderError> {
        self.load_inline_with_provider_and_cache_maybe_collecting_nepl_meta_edge_probes(
            path,
            src.into(),
            provider,
            session_cache,
            true,
            Some(edge_materializer),
            None,
        )
    }

    fn load_inline_with_provider_and_cache_maybe_collecting_nepl_meta_edge_probes(
        &mut self,
        path: PathBuf,
        src: EntrySource<'_>,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
        collect_nepl_meta_edge_probes: bool,
        mut edge_materializer: Option<&mut NeplMetaDependencyEdgeMaterializer<'_>>,
        capture: Option<&mut Option<entry_edit::Layout>>,
    ) -> Result<LoadResult, LoaderError> {
        loader_log!(
            "[Loader] load_inline_with_provider_and_cache: path={:?}",
            path
        );
        let before = self.bundled_analysis_stats();
        let mut sm = SourceMap::new();
        let mut cache: BTreeMap<PathBuf, Module> = BTreeMap::new();
        let mut processing: BTreeSet<PathBuf> = BTreeSet::new();
        let mut imported: BTreeSet<PathBuf> = BTreeSet::new();
        // capture は同じ読み込みで本文が変化しない組み込みソースと VFS に限る。
        let mut shallow_type_arity_cache = if capture.is_some() {
            ShallowTypeArityHintCache::for_snapshot()
        } else {
            ShallowTypeArityHintCache::new()
        };
        let (module_surface, root) = self.entry_surface(
            &path, &src, &mut shallow_type_arity_cache, Some(session_cache),
        );
        let loaded_entry_surface = capture.is_some().then_some(root);
        let mut nepl_meta_edge_probes = Vec::new();
        let mut materialized_public_surfaces = Vec::new();
        let nepl_meta_edge_probes_out =
            if collect_nepl_meta_edge_probes || edge_materializer.is_some() {
                Some(&mut nepl_meta_edge_probes)
            } else {
                None
            };
        let materialized_public_surfaces_out = if edge_materializer.is_some() {
            Some(&mut materialized_public_surfaces)
        } else {
            None
        };
        let loaded = self.load_from_contents_with(
            path,
            src,
            &mut sm,
            &mut cache,
            &mut processing,
            &mut imported,
            &mut shallow_type_arity_cache,
            true,
            provider,
            Some(session_cache),
            nepl_meta_edge_probes_out,
            edge_materializer.as_deref_mut(),
            materialized_public_surfaces_out,
            capture,
        );
        let after = self.bundled_analysis_stats();
        session_cache.record_analysis(BundledAnalysisStats {
            outlines: after.outlines - before.outlines,
            modules: after.modules - before.modules,
            parsed: after.parsed - before.parsed,
        });
        let module = match loaded {
            Ok(m) => m,
            Err(e) => {
                loader_log!(
                    "[Loader] load_inline_with_provider_and_cache: failed: {:?}",
                    e
                );
                self.replace_source_map(sm.clone(), None);
                return Err(e);
            }
        };
        let mut module = module;
        self.localize_merged_test_directives(&mut module, &sm, &module_surface);
        loader_log!(
            "[Loader] load_inline_with_provider_and_cache: success. cache_size={}",
            cache.len()
        );
        self.replace_source_map(sm.clone(), loaded_entry_surface);
        Ok(LoadResult {
            module,
            source_map: sm,
            module_surface: Some(module_surface),
            nepl_meta_edge_probes,
            materialized_public_surfaces,
        })
    }

    /// Prewarm the session-local provider cache for configured stdlib roots.
    ///
    /// This is a loader-only query warmup. It parses stdlib modules through the
    /// same provider path as normal Web/Node compilation, stores only the
    /// path/hash keyed artifacts owned by `LoaderSessionCache`, and discards the
    /// temporary `SourceMap` and merged modules created during traversal. That
    /// keeps the long-lived cache free of per-compile `FileId`,
    /// `ImportResolution`, typed HIR, and Resource IR state.
    ///
    /// The caller must provide roots derived from the current source/import
    /// graph. Walking the whole bundled stdlib file list would make warmup depend
    /// on packaging details rather than program dependencies and would blur the
    /// invalidation boundary for future prechecked artifacts.
    pub fn prewarm_provider_cache(
        &self,
        roots: &[PathBuf],
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
    ) -> Result<usize, LoaderError> {
        let mut sm = SourceMap::new();
        let mut cache: BTreeMap<PathBuf, Module> = BTreeMap::new();
        let mut warmed = 0;
        let mut shallow_type_arity_cache = ShallowTypeArityHintCache::new();
        for root in roots {
            let canon = canonicalize_path(root);
            if !self.configured_stdlib_source_path(&canon) {
                session_cache.record_parsed_module_bypass();
                continue;
            }
            let mut processing = BTreeSet::new();
            let mut imported_once = BTreeSet::new();
            // Prewarm starts from an already selected import root.  Facade modules
            // may re-enter that root through public re-export cycles, and normal
            // compile treats that edge as already imported rather than as a hard
            // loader failure.  Mark the root before traversal so warmup mirrors
            // the real import-once boundary.
            imported_once.insert(canon.clone());
            self.load_file_with(
                &canon,
                &mut sm,
                &mut cache,
                &mut processing,
                &mut imported_once,
                &mut shallow_type_arity_cache,
                false,
                provider,
                Some(session_cache),
                None,
                None,
                None,
            )?;
            warmed += 1;
        }
        Ok(warmed)
    }

    /// Prewarm loader queries reachable from a root source's import surface.
    ///
    /// NEPLg2.1 type syntax requires import arity information before the root
    /// module is fully parsed. The same shallow source surface also gives a
    /// stable warmup boundary: default prelude, explicit prelude, import, and
    /// include roots are resolved first, then only configured stdlib roots are
    /// loaded into `LoaderSessionCache`. User modules and stdlib overlays are
    /// left to the normal compile path.
    pub fn prewarm_provider_cache_for_source(
        &self,
        entry_path: PathBuf,
        source: &str,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
    ) -> Result<usize, LoaderError> {
        let (_, roots) =
            self.root_prewarm_surface_for_source_with_cache(entry_path, source, session_cache);
        self.prewarm_provider_cache(&roots, provider, session_cache)
    }

    /// Compute the stable loader warmup surface for a root source.
    ///
    /// The hash intentionally describes only the dependency surface that can
    /// affect loader prewarm: root default prelude state plus prelude/import/include
    /// edges with their visibility and import clauses.  Function bodies and local
    /// type declarations are not part of this key, so body-only edits can reuse
    /// the already warmed stdlib loader artifacts.  The value is still computed
    /// from the current source text and contains no `FileId`, `Span`,
    /// `ImportResolution`, typed HIR, or `TypeId`.
    pub fn root_prewarm_surface_for_source(
        &self,
        entry_path: PathBuf,
        source: &str,
    ) -> (u64, Vec<PathBuf>) {
        self.compute_root_prewarm_surface_for_source(entry_path, source, None)
    }

    /// Compute a root prewarm surface while recording loader-cache bypass stats.
    ///
    /// User entry source is intentionally not retained in `LoaderSessionCache`,
    /// but the scan should still be visible in session statistics. This helper is
    /// used by prewarm paths that already own a session cache so the observable
    /// boundary stays the same as normal loader query traversal.
    pub fn root_prewarm_surface_for_source_with_cache(
        &self,
        entry_path: PathBuf,
        source: &str,
        session_cache: &mut LoaderSessionCache,
    ) -> (u64, Vec<PathBuf>) {
        self.compute_root_prewarm_surface_for_source(entry_path, source, Some(session_cache))
    }

    fn compute_root_prewarm_surface_for_source(
        &self,
        entry_path: PathBuf,
        source: &str,
        mut session_cache: Option<&mut LoaderSessionCache>,
    ) -> (u64, Vec<PathBuf>) {
        let canon = canonicalize_path(&entry_path);
        let file_id = LOCAL_FILE;
        let surface = self.source_arity_surface(
            &canon, file_id, &LoaderSource::new(source), session_cache.as_deref_mut(),
        );
        let hash = surface.prewarm_surface_hash(true, &self.stdlib_root);
        let roots = surface.preload_paths(true);
        (hash, roots)
    }

    /// Build the `.neplmeta` module edge surface for a root source.
    ///
    /// This query mirrors the loader prewarm surface, but returns structured
    /// payload instead of a hash. The result contains canonical paths and enum
    /// import clauses only; it does not retain parser spans, source-map file ids,
    /// or typed state.
    pub fn nepl_meta_module_surface_for_source(
        &self,
        entry_path: &PathBuf,
        source: &str,
        mut session_cache: Option<&mut LoaderSessionCache>,
    ) -> NeplMetaModuleSurface {
        let canon = canonicalize_path(entry_path);
        let file_id = LOCAL_FILE;
        let surface = self.source_arity_surface(
            &canon, file_id, &LoaderSource::new(source), session_cache.as_deref_mut(),
        );
        surface.to_nepl_meta_module_surface(&canon)
    }

    /// Compute the public surface hash of stdlib dependencies reachable from a root source.
    ///
    /// This query is a loader-level staging artifact for future typed public
    /// surface caches.  It folds the root import surface together with the
    /// public surface hashes of reachable configured stdlib modules, but it
    /// deliberately does not retain the root source, `SourceMap`,
    /// `ImportResolution`, typed HIR, `TypeId`, Resource IR, or codegen
    /// fragments.  User modules and stdlib overlays are outside the long-lived
    /// bundled stdlib cache and therefore become conservative bypass edges.
    pub fn root_dependency_aggregate_public_surface_hash_for_source_with_cache(
        &self,
        entry_path: PathBuf,
        source: &str,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
    ) -> Result<u64, LoaderError> {
        let canon = canonicalize_path(&entry_path);
        let file_id = LOCAL_FILE;
        let mut shallow = ShallowTypeArityHintCache::new();
        if let Some(root) = self.matching_entry_surface(&canon, source) {
            shallow.insert(canon.clone(), ShallowTypeArityHintCacheEntry {
                surface: root.clone(),
                complete_hints: None,
                merged_declarations: None,
            });
        }
        let surface = self.shallow_type_arity_surface(
            &canon, file_id, &LoaderSource::new(source), &mut shallow, Some(session_cache),
        );
        self.prepare_merged_dependencies(
            &canon, file_id, &surface, &mut shallow, provider, session_cache,
        )?;
        let mut visiting = BTreeSet::new();
        let mut computed = BTreeMap::new();
        let dependencies = self.dependency_aggregate_public_surface_hashes_for_paths(
            surface.preload_paths(true),
            provider,
            session_cache,
            &mut shallow,
            &mut visiting,
            &mut computed,
        )?;
        let mut hash = FNV_OFFSET_BASIS;
        fnv1a64_update(&mut hash, LOADER_SESSION_CACHE_VERSION.as_bytes());
        hash_str(&mut hash, "root-dependency-public-surface-v1");
        hash_path(&mut hash, &canonicalize_path(&self.stdlib_root));
        hash_public_dependency_surface(&mut hash, &surface);
        hash_dependency_aggregate_public_surface_entries(&mut hash, &dependencies);
        Ok(hash)
    }

    /// Compute the public surface hash closure for one resolved dependency module.
    ///
    /// This query is the dependency-side counterpart of
    /// `root_dependency_aggregate_public_surface_hash_for_source_with_cache`.  It is used before
    /// typechecking when a caller wants to check whether a stored `.neplmeta` artifact for an
    /// import/prelude target still belongs to the same loader-level dependency context.  Non-stdlib
    /// paths intentionally become conservative bypass hashes rather than cacheable stdlib
    /// artifacts.
    pub fn dependency_aggregate_public_surface_hash_for_path_with_cache(
        &self,
        path: PathBuf,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
    ) -> Result<u64, LoaderError> {
        let canon = canonicalize_path(&path);
        let mut visiting = BTreeSet::new();
        let mut computed = BTreeMap::new();
        self.dependency_aggregate_public_surface_hash_for_path_with(
            &canon,
            provider,
            session_cache,
            &mut ShallowTypeArityHintCache::new(),
            &mut visiting,
            &mut computed,
        )
    }

    pub fn load(&mut self, entry: &PathBuf) -> Result<LoadResult, LoaderError> {
        let canonical_entry = canonicalize_path(entry);
        let entry_source = match read_file_to_string(&canonical_entry) {
            Ok(source) => source,
            Err(e) => {
                self.replace_source_map(SourceMap::new(), None);
                return Err(e);
            }
        };
        self.load_filesystem_entry(canonical_entry, entry_source)
    }

    /// 入口の依存先とテスト権限は、型の引数個数の取得と同じ宣言から求める。
    fn entry_surface(
        &self,
        path: &PathBuf,
        src: &EntrySource<'_>,
        shallow: &mut ShallowTypeArityHintCache,
        cache: Option<&mut LoaderSessionCache>,
    ) -> (NeplMetaModuleSurface, SharedAritySurface) {
        let canon = canonicalize_path(path);
        let root = self.shallow_type_arity_surface(&canon, LOCAL_FILE, &src.source(), shallow, cache);
        (root.to_nepl_meta_module_surface(&canon), root)
    }

    fn load_from_contents<'a>(
        &self,
        path: PathBuf,
        src: impl Into<EntrySource<'a>>,
        sm: &mut SourceMap,
        cache: &mut BTreeMap<PathBuf, Module>,
        processing: &mut BTreeSet<PathBuf>,
        imported_once: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        is_root: bool,
    ) -> Result<Module, LoaderError> {
        let canon = canonicalize_shallow_type_arity_path(&path, shallow_type_arity_cache);
        if let Some(m) = cache.get(&canon) {
            return Ok(m.clone());
        }
        if !processing.insert(canon.clone()) {
            return Err(LoaderError::Io(format!(
                "circular import/include detected at {:?}",
                canon
            )));
        }
        let (file_id, src, tokens) = src.into().register(sm, &canon);
        let type_arity_hints = self.imported_type_arity_hints(
            &canon,
            file_id,
            src.text,
            shallow_type_arity_cache,
            is_root,
        )?;
        let module = self.parse_source_with_tokens(&canon, file_id, &src, type_arity_hints, tokens)?;
        sm.set_capabilities(
            file_id,
            self.source_capabilities_for_module(&canon, &module),
        );
        let module = self.process_directives(
            canon.clone(),
            module,
            sm,
            cache,
            processing,
            imported_once,
            shallow_type_arity_cache,
            is_root,
        )?;
        processing.remove(&canon);
        Ok(module)
    }

    fn load_from_contents_with<'a>(
        &self,
        path: PathBuf,
        src: impl Into<EntrySource<'a>>,
        sm: &mut SourceMap,
        cache: &mut BTreeMap<PathBuf, Module>,
        processing: &mut BTreeSet<PathBuf>,
        imported_once: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        is_root: bool,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        mut session_cache: Option<&mut LoaderSessionCache>,
        mut nepl_meta_edge_probes: Option<&mut Vec<NeplMetaDependencyEdgePreTypecheckProbe>>,
        mut edge_materializer: Option<&mut NeplMetaDependencyEdgeMaterializer<'_>>,
        mut materialized_public_surfaces: Option<
            &mut Vec<crate::typecheck::MaterializedPublicSurfaceInput>,
        >,
        capture: Option<&mut Option<entry_edit::Layout>>,
    ) -> Result<Module, LoaderError> {
        let canon = canonicalize_path(&path);
        loader_log!(
            "[Loader] load_from_contents_with: path={:?}, canon={:?}",
            path,
            canon
        );
        if let Some(m) = cache.get(&canon) {
            return Ok(m.clone());
        }
        if !processing.insert(canon.clone()) {
            return Err(LoaderError::Io(format!(
                "circular import/include detected at {:?}",
                canon
            )));
        }
        let (file_id, src, tokens) = src.into().register(sm, &canon);
        let type_arity_hints = self.imported_type_arity_hints_with(
            &canon,
            file_id,
            src.text,
            shallow_type_arity_cache,
            is_root,
            provider,
            session_cache.as_deref_mut(),
        )?;
        let module = if let Some(capture) = capture {
            let module = self.parse_source_with_tokens(
                &canon, file_id, &src, type_arity_hints.clone(), tokens,
            )?;
            *capture = shallow_type_arity_cache.get(&canon).and_then(|root| {
                entry_edit::Layout::new(&module, &root.surface, type_arity_hints)
            });
            module
        } else {
            self.parse_source_with_tokens(&canon, file_id, &src, type_arity_hints, tokens)?
        };
        sm.set_capabilities(
            file_id,
            self.source_capabilities_for_module(&canon, &module),
        );
        loader_log!("[Loader] processing directives for {:?}", canon);
        let module = self.process_directives_with(
            canon.clone(),
            module,
            sm,
            cache,
            processing,
            imported_once,
            shallow_type_arity_cache,
            is_root,
            provider,
            session_cache.as_deref_mut(),
            nepl_meta_edge_probes.as_deref_mut(),
            edge_materializer.as_deref_mut(),
            materialized_public_surfaces.as_deref_mut(),
        )?;
        processing.remove(&canon);
        loader_log!("[Loader] finished contents for {:?}", canon);
        Ok(module)
    }

    fn load_file(
        &self,
        canon: PathBuf,
        sm: &mut SourceMap,
        cache: &mut BTreeMap<PathBuf, Module>,
        processing: &mut BTreeSet<PathBuf>,
        imported_once: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        is_root: bool,
    ) -> Result<Module, LoaderError> {
        if let Some(m) = cache.get(&canon) {
            return Ok(m.clone());
        }
        if !processing.insert(canon.clone()) {
            return Err(LoaderError::Io(format!(
                "circular import/include detected at {:?}",
                canon
            )));
        }
        loader_log!("[Loader] Loading file: {:?}", canon);
        let stage_start = loader_stage_start();
        let src = shallow_type_arity_cache.acquire(&canon, &mut read_file_to_string)?;
        loader_stage_finish("read_file", &canon, stage_start);
        let stage_start = loader_stage_start();
        let (file_id, src) = src.register(sm, &canon);
        loader_stage_finish("source_map_add", &canon, stage_start);
        loader_log!("[Loader] Parsing module: {:?}", canon);
        let stage_start = loader_stage_start();
        let type_arity_hints = self.imported_type_arity_hints(
            &canon,
            file_id,
            src.text,
            shallow_type_arity_cache,
            is_root,
        )?;
        loader_stage_finish("imported_type_arity_hints", &canon, stage_start);
        let stage_start = loader_stage_start();
        let module = self.parse_source(&canon, file_id, &src, type_arity_hints)?;
        loader_stage_finish("parse_module", &canon, stage_start);
        let stage_start = loader_stage_start();
        sm.set_capabilities(
            file_id,
            self.source_capabilities_for_module(&canon, &module),
        );
        loader_stage_finish("source_capabilities", &canon, stage_start);
        loader_log!("[Loader] Processing directives for: {:?}", canon);
        let stage_start = loader_stage_start();
        let module = self.process_directives(
            canon.clone(),
            module,
            sm,
            cache,
            processing,
            imported_once,
            shallow_type_arity_cache,
            is_root,
        )?;
        loader_stage_finish("process_directives", &canon, stage_start);
        loader_log!("[Loader] Finished loading: {:?}", canon);
        processing.remove(&canon);
        let stage_start = loader_stage_start();
        cache_loaded_module_for_reuse(cache, imported_once, &canon, &module);
        loader_stage_finish("cache_store_module_clone", &canon, stage_start);
        Ok(module)
    }

    fn load_file_with(
        &self,
        path: &PathBuf,
        sm: &mut SourceMap,
        cache: &mut BTreeMap<PathBuf, Module>,
        processing: &mut BTreeSet<PathBuf>,
        imported_once: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        is_root: bool,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        mut session_cache: Option<&mut LoaderSessionCache>,
        mut nepl_meta_edge_probes: Option<&mut Vec<NeplMetaDependencyEdgePreTypecheckProbe>>,
        mut edge_materializer: Option<&mut NeplMetaDependencyEdgeMaterializer<'_>>,
        mut materialized_public_surfaces: Option<
            &mut Vec<crate::typecheck::MaterializedPublicSurfaceInput>,
        >,
    ) -> Result<Module, LoaderError> {
        let canon = canonicalize_path(&path);
        if let Some(m) = cache.get(&canon) {
            return Ok(m.clone());
        }
        if !processing.insert(canon.clone()) {
            return Err(LoaderError::Io(format!(
                "circular import/include detected at {:?}",
                canon
            )));
        }
        let (file_id, src) = shallow_type_arity_cache.register(sm, &canon, provider)?;
        let type_arity_hints = self.imported_type_arity_hints_with(
            &canon,
            file_id,
            src.text,
            shallow_type_arity_cache,
            is_root,
            provider,
            session_cache.as_deref_mut(),
        )?;
        let (module, capabilities) = self.parse_provider_module_with_session_cache(
            &canon,
            file_id,
            &src,
            type_arity_hints,
            session_cache.as_deref_mut(),
        )?;
        sm.set_capabilities(file_id, capabilities);
        let module = self.process_directives_with(
            canon.clone(),
            module,
            sm,
            cache,
            processing,
            imported_once,
            shallow_type_arity_cache,
            is_root,
            provider,
            session_cache.as_deref_mut(),
            nepl_meta_edge_probes.as_deref_mut(),
            edge_materializer.as_deref_mut(),
            materialized_public_surfaces.as_deref_mut(),
        )?;
        processing.remove(&canon);
        cache_loaded_module_for_reuse(cache, imported_once, &canon, &module);
        Ok(module)
    }

    fn imported_type_arity_hints(
        &self,
        base: &PathBuf,
        file_id: FileId,
        src: &str,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        is_root: bool,
    ) -> Result<Vec<(String, usize)>, LoaderError> {
        // NEPLg2.1 prefix type annotations need type-constructor arities before
        // the importing module can be parsed. The arity query must stay shallow:
        // it reads declaration heads from direct dependencies and public
        // facade re-exports, but it does not run the normal loader. A full
        // load would cache context-dependent merged modules before the real
        // import pass and can multiply diamond stdlib graphs into very large
        // merged ASTs.
        let surface = shallow_type_arity_cache.filesystem_surface(
            self, base, file_id, &LoaderSource::new(src),
        );
        let paths = surface.preload_paths(is_root);
        let aliases = imported_type_aliases(&surface.edges, false);
        let mut hints = Vec::new();
        for path in paths {
            let mut visited = BTreeSet::new();
            let shallow_hints = self.shallow_type_arity_hints_from_file(
                &path,
                file_id,
                &mut visited,
                shallow_type_arity_cache,
            )?;
            push_imported_type_arity_hints(&mut hints, shallow_hints.hints, aliases.get(&path));
        }
        extend_with_merged_declarations(base, shallow_type_arity_cache, &mut hints);
        Ok(hints)
    }

    fn imported_type_arity_hints_with(
        &self,
        base: &PathBuf,
        file_id: FileId,
        src: &str,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        is_root: bool,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        mut session_cache: Option<&mut LoaderSessionCache>,
    ) -> Result<Vec<(String, usize)>, LoaderError> {
        // Provider-backed loading has the same shallow arity contract as
        // filesystem loading. Every dependency source comes from the caller's
        // virtual file provider, but this query still avoids normal loading so
        // Web sessions do not cache merged modules from a speculative preload
        // context.
        let surface = self.shallow_type_arity_surface(
            base,
            file_id,
            &LoaderSource::new(src),
            shallow_type_arity_cache,
            session_cache.as_deref_mut(),
        );
        let paths = surface.preload_paths(is_root);
        let aliases = imported_type_aliases(&surface.edges, false);
        let mut hints = Vec::new();
        for path in paths {
            let mut visited = BTreeSet::new();
            let shallow_hints = self.shallow_type_arity_hints_from_file_with(
                &path,
                file_id,
                &mut visited,
                shallow_type_arity_cache,
                provider,
                session_cache.as_deref_mut(),
            )?;
            push_imported_type_arity_hints(&mut hints, shallow_hints.hints, aliases.get(&path));
        }
        extend_with_merged_declarations(base, shallow_type_arity_cache, &mut hints);
        Ok(hints)
    }

    fn shallow_type_arity_hints_from_file(
        &self,
        canon: &PathBuf,
        file_id: FileId,
        visited: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
    ) -> Result<ShallowTypeArityHints, LoaderError> {
        if let Some(hints) = shallow_type_arity_cache
            .get(canon)
            .and_then(|entry| entry.complete_hints.as_ref())
        {
            return Ok(ShallowTypeArityHints {
                hints: hints.clone(),
                complete: true,
            });
        }
        let is_traversal_root = visited.is_empty();
        if !visited.insert(canon.clone()) {
            return Ok(ShallowTypeArityHints {
                hints: Vec::new(),
                complete: false,
            });
        }
        let src = if shallow_type_arity_cache.contains_key(canon) {
            None
        } else {
            Some(read_file_to_string(canon)?)
        };
        let hints = self.shallow_type_arity_hints_from_source(
            canon,
            file_id,
            src,
            visited,
            shallow_type_arity_cache,
        );
        if hints.complete || is_traversal_root {
            shallow_type_arity_cache
                .get_mut(canon)
                .expect("the local shallow arity surface is cached before dependency traversal")
                .complete_hints = Some(hints.hints.clone());
        }
        Ok(ShallowTypeArityHints {
            hints: hints.hints,
            complete: hints.complete || is_traversal_root,
        })
    }

    fn shallow_type_arity_hints_from_file_with(
        &self,
        path: &PathBuf,
        file_id: FileId,
        visited: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: Option<&mut LoaderSessionCache>,
    ) -> Result<ShallowTypeArityHints, LoaderError> {
        let stage_start = loader_stage_start();
        let canon = canonicalize_shallow_type_arity_path(path, shallow_type_arity_cache);
        loader_stage_finish("shallow_arity_canonicalize", &canon, stage_start);
        if let Some(hints) = shallow_type_arity_cache
            .get(&canon)
            .and_then(|entry| entry.complete_hints.as_ref())
        {
            return Ok(ShallowTypeArityHints {
                hints: hints.clone(),
                complete: true,
            });
        }
        let is_traversal_root = visited.is_empty();
        if !visited.insert(canon.clone()) {
            return Ok(ShallowTypeArityHints {
                hints: Vec::new(),
                complete: false,
            });
        }
        let src = if shallow_type_arity_cache.contains_key(&canon) {
            None
        } else {
            Some(provider(&canon)?)
        };
        let hints = self.shallow_type_arity_hints_from_source_with(
            &canon,
            file_id,
            src,
            visited,
            shallow_type_arity_cache,
            provider,
            session_cache,
        )?;
        if hints.complete || is_traversal_root {
            shallow_type_arity_cache
                .get_mut(&canon)
                .expect("the local shallow arity surface is cached before dependency traversal")
                .complete_hints = Some(hints.hints.clone());
        }
        Ok(ShallowTypeArityHints {
            hints: hints.hints,
            complete: hints.complete || is_traversal_root,
        })
    }

    fn shallow_type_arity_hints_from_source(
        &self,
        canon: &PathBuf,
        file_id: FileId,
        src: Option<String>,
        visited: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
    ) -> ShallowTypeArityHints {
        // A module that is already on the import stack cannot be fully parsed
        // again, but its declaration heads and public re-export/include
        // declaration heads are still enough kind metadata for NEPLg2.1 prefix
        // type parsing. Private implementation imports are intentionally not
        // followed here: exposing them to parser-facing type annotations would
        // both leak module boundaries and multiply stdlib implementation
        // graphs during speculative arity discovery.
        if let Some(text) = src {
            let src = LoaderSource::new(&text);
            let surface = self.compute_source_arity_surface_with(canon, file_id, &src, &mut |spec| {
                shallow_type_arity_cache.resolve_import(self, canon, spec)
            });
            let entry = ShallowTypeArityHintCacheEntry {
                surface: SharedAritySurface::new(surface),
                complete_hints: None,
                merged_declarations: None,
            };
            let hash = src.hash;
            shallow_type_arity_cache.insert_preloaded(canon.clone(), entry, text, hash);
        }
        let surface = shallow_type_arity_cache
            .get(canon)
            .expect("a source or cached local shallow arity surface is available")
            .surface
            .clone();
        let dependency_paths = surface.exported_type_arity_paths();
        let aliases = imported_type_aliases(&surface.edges, true);
        let mut hints = surface.local_type_arity_hints.clone();
        let mut complete = true;
        for dep in dependency_paths {
            let Ok(dep_hints) = self.shallow_type_arity_hints_from_file(
                &dep,
                file_id,
                visited,
                shallow_type_arity_cache,
            ) else {
                continue;
            };
            complete &= dep_hints.complete;
            push_imported_type_arity_hints(&mut hints, dep_hints.hints, aliases.get(&dep));
        }
        ShallowTypeArityHints { hints, complete }
    }

    fn shallow_type_arity_hints_from_source_with(
        &self,
        canon: &PathBuf,
        file_id: FileId,
        src: Option<String>,
        visited: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        mut session_cache: Option<&mut LoaderSessionCache>,
    ) -> Result<ShallowTypeArityHints, LoaderError> {
        if let Some(text) = src {
            let src = LoaderSource::new(&text);
            let surface = self.source_arity_surface(
                canon, file_id, &src, session_cache.as_deref_mut(),
            );
            let entry = ShallowTypeArityHintCacheEntry {
                surface,
                complete_hints: None,
                merged_declarations: None,
            };
            let hash = src.hash;
            shallow_type_arity_cache.insert_preloaded(canon.clone(), entry, text, hash);
        }
        let surface = shallow_type_arity_cache
            .get(canon)
            .expect("a source or cached local shallow arity surface is available")
            .surface
            .clone();
        let dependency_paths = surface.exported_type_arity_paths();
        let aliases = imported_type_aliases(&surface.edges, true);
        let mut hints = surface.local_type_arity_hints.clone();
        let mut complete = true;
        for dep in dependency_paths {
            let dep_hints = self.shallow_type_arity_hints_from_file_with(
                &dep,
                file_id,
                visited,
                shallow_type_arity_cache,
                provider,
                session_cache.as_deref_mut(),
            )?;
            complete &= dep_hints.complete;
            push_imported_type_arity_hints(&mut hints, dep_hints.hints, aliases.get(&dep));
        }
        Ok(ShallowTypeArityHints { hints, complete })
    }

    fn shallow_type_arity_surface(
        &self,
        base: &PathBuf,
        file_id: FileId,
        src: &LoaderSource<'_>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        session_cache: Option<&mut LoaderSessionCache>,
    ) -> SharedAritySurface {
        let canon = canonicalize_shallow_type_arity_path(base, shallow_type_arity_cache);
        if let Some(entry) = shallow_type_arity_cache.get(&canon) {
            return entry.surface.clone();
        }
        let surface = self.source_arity_surface(&canon, file_id, src, session_cache);
        shallow_type_arity_cache.insert(
            canon,
            ShallowTypeArityHintCacheEntry {
                surface: surface.clone(),
                complete_hints: None,
                merged_declarations: None,
            },
        );
        surface
    }

    #[cfg(test)]
    fn type_arity_preload_paths_with_cache(
        &self,
        base: &PathBuf,
        file_id: FileId,
        src: &str,
        is_root: bool,
        session_cache: Option<&mut LoaderSessionCache>,
    ) -> Vec<PathBuf> {
        self.source_arity_surface(base, file_id, &LoaderSource::new(src), session_cache)
            .preload_paths(is_root)
    }

    /// 依存先を個別に解析する前に、同じモジュールの宣言を先読みする。
    /// 通常 import の先読みは用いず、外部依存に対するキャッシュの迂回規則を保つ。
    fn prepare_merged_dependencies(
        &self,
        canon: &PathBuf,
        file_id: FileId,
        surface: &CachedAritySurface,
        shallow: &mut ShallowTypeArityHintCache,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
    ) -> Result<(), LoaderError> {
        if !surface.has_merged_parts()
            || shallow
                .get(canon)
                .is_some_and(|entry| entry.merged_declarations.is_some())
        {
            return Ok(());
        }
        for edge in &surface.edges {
            if matches!(edge.import_clause, Some(ImportClause::Merge)) {
                self.shallow_type_arity_hints_from_file_with(
                    &edge.target_path,
                    file_id,
                    &mut BTreeSet::new(),
                    shallow,
                    provider,
                    Some(session_cache),
                )?;
            }
        }
        extend_with_merged_declarations(canon, shallow, &mut Vec::new());
        Ok(())
    }

    fn dependency_aggregate_public_surface_hashes_for_paths(
        &self,
        paths: Vec<PathBuf>,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
        shallow: &mut ShallowTypeArityHintCache,
        visiting: &mut BTreeSet<PathBuf>,
        computed: &mut BTreeMap<PathBuf, u64>,
    ) -> Result<Vec<(PathBuf, u64)>, LoaderError> {
        let mut entries = Vec::new();
        for path in paths {
            let canon = canonicalize_path(&path);
            let hash = self.dependency_aggregate_public_surface_hash_for_path_with(
                &canon,
                provider,
                session_cache,
                shallow,
                visiting,
                computed,
            )?;
            entries.push((canon, hash));
        }
        Ok(entries)
    }

    fn dependency_aggregate_public_surface_hash_for_path_with(
        &self,
        canon: &PathBuf,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: &mut LoaderSessionCache,
        shallow: &mut ShallowTypeArityHintCache,
        visiting: &mut BTreeSet<PathBuf>,
        computed: &mut BTreeMap<PathBuf, u64>,
    ) -> Result<u64, LoaderError> {
        if let Some(hash) = computed.get(canon) {
            return Ok(*hash);
        }
        if !self.configured_stdlib_source_path(canon) {
            session_cache.record_dependency_aggregate_public_surface_bypass();
            let hash = external_dependency_aggregate_public_surface_hash(canon);
            computed.insert(canon.clone(), hash);
            return Ok(hash);
        }

        if !visiting.insert(canon.clone()) {
            session_cache.record_dependency_aggregate_public_surface_bypass();
            let src = provider(canon)?;
            return Ok(cyclic_dependency_aggregate_public_surface_hash(canon, &src));
        }

        let src = provider(canon)?;
        let src = LoaderSource::new(&src);
        let mut source_hash = src.hash();
        // 同じ部品のソースでも、結合元の型宣言によって前置型の区切りが変わる。
        if let Some(declarations) = shallow.get(canon).and_then(|entry| entry.merged_declarations.as_ref()) {
            hash_str(&mut source_hash, "merged-type-arities-v1");
            hash_u64(&mut source_hash, hash_type_arity_hints(declarations));
        }
        let closed_source_key = if session_cache.content_addressed_stdlib_namespace {
            let key = session_cache.dependency_aggregate_public_surface_closed_source_key_for(
                &self.stdlib_root,
                canon,
                source_hash,
            );
            if let Some(hash) =
                session_cache.get_dependency_aggregate_public_surface_by_closed_source(&key)
            {
                visiting.remove(canon);
                computed.insert(canon.clone(), hash);
                return Ok(hash);
            }
            Some(key)
        } else {
            None
        };
        let file_id = LOCAL_FILE;
        let surface = self.shallow_type_arity_surface(
            canon, file_id, &src, shallow, Some(session_cache),
        );
        self.prepare_merged_dependencies(canon, file_id, &surface, shallow, provider, session_cache)?;
        let dependencies = self.dependency_aggregate_public_surface_hashes_for_paths(
            surface.preload_paths(false),
            provider,
            session_cache,
            shallow,
            visiting,
            computed,
        )?;

        let mut child_hash = FNV_OFFSET_BASIS;
        fnv1a64_update(&mut child_hash, LOADER_SESSION_CACHE_VERSION.as_bytes());
        hash_str(&mut child_hash, "dependency-public-surface-children-v1");
        hash_dependency_aggregate_public_surface_entries(&mut child_hash, &dependencies);

        let source_key = session_cache.dependency_aggregate_public_surface_source_key_for(
            &self.stdlib_root,
            canon,
            source_hash,
            child_hash,
        );
        if let Some(hash) =
            session_cache.get_dependency_aggregate_public_surface_by_source(&source_key)
        {
            visiting.remove(canon);
            computed.insert(canon.clone(), hash);
            return Ok(hash);
        }

        let type_arity_hints = self.imported_type_arity_hints_with(
            canon,
            file_id,
            src.text,
            shallow,
            false,
            provider,
            Some(session_cache),
        )?;
        let module_hash = self.provider_public_surface_hash(
            canon,
            file_id,
            &src,
            type_arity_hints,
            surface,
            session_cache,
        )?;
        let key = session_cache.dependency_aggregate_public_surface_key_for(
            &self.stdlib_root,
            canon,
            module_hash,
            child_hash,
        );
        if let Some(hash) = session_cache.get_dependency_aggregate_public_surface(&key) {
            session_cache.store_dependency_aggregate_public_surface_source(source_key, hash);
            if let Some(closed_source_key) = closed_source_key {
                session_cache.store_dependency_aggregate_public_surface_closed_source(
                    closed_source_key,
                    hash,
                );
            }
            visiting.remove(canon);
            computed.insert(canon.clone(), hash);
            return Ok(hash);
        }

        let mut aggregate_hash = FNV_OFFSET_BASIS;
        fnv1a64_update(&mut aggregate_hash, LOADER_SESSION_CACHE_VERSION.as_bytes());
        hash_str(&mut aggregate_hash, "dependency-public-surface-v1");
        hash_path(&mut aggregate_hash, canon);
        hash_u64(&mut aggregate_hash, module_hash);
        hash_u64(&mut aggregate_hash, child_hash);
        hash_dependency_aggregate_public_surface_entries(&mut aggregate_hash, &dependencies);
        session_cache.store_dependency_aggregate_public_surface(key, aggregate_hash);
        session_cache.store_dependency_aggregate_public_surface_source(source_key, aggregate_hash);
        if let Some(closed_source_key) = closed_source_key {
            session_cache.store_dependency_aggregate_public_surface_closed_source(
                closed_source_key,
                aggregate_hash,
            );
        }
        visiting.remove(canon);
        computed.insert(canon.clone(), aggregate_hash);
        Ok(aggregate_hash)
    }

    fn source_arity_surface(
        &self,
        base: &PathBuf,
        file_id: FileId,
        src: &LoaderSource<'_>,
        session_cache: Option<&mut LoaderSessionCache>,
    ) -> SharedAritySurface {
        let stage_start = loader_stage_start();
        let canon = canonicalize_path(base);
        let Some(session_cache) = session_cache else {
            let surface =
                SharedAritySurface::new(self.compute_source_arity_surface(&canon, file_id, src));
            loader_stage_finish("source_arity_surface", &canon, stage_start);
            return surface;
        };

        if !self.configured_stdlib_source_path(&canon) {
            session_cache.record_arity_surface_bypass();
            let surface =
                SharedAritySurface::new(self.compute_source_arity_surface(&canon, file_id, src));
            loader_stage_finish("source_arity_surface", &canon, stage_start);
            return surface;
        }

        let key = session_cache.arity_surface_key_for(&self.stdlib_root, &canon, src);
        if let Some(surface) = session_cache.get_arity_surface(&key) {
            loader_stage_finish("source_arity_surface", &canon, stage_start);
            return surface;
        }
        let surface =
            SharedAritySurface::new(self.compute_source_arity_surface(&canon, file_id, src));
        session_cache.store_arity_surface(key, surface.clone());
        loader_stage_finish("source_arity_surface", &canon, stage_start);
        surface
    }

    fn compute_source_arity_surface(
        &self,
        base: &PathBuf,
        file_id: FileId,
        src: &LoaderSource<'_>,
    ) -> CachedAritySurface {
        self.compute_source_arity_surface_with(base, file_id, src, &mut |spec| {
            self.resolve_path(base, spec)
        })
    }

    fn compute_source_arity_surface_with(
        &self,
        base: &PathBuf,
        file_id: FileId,
        src: &LoaderSource<'_>,
        resolve: &mut dyn FnMut(&str) -> PathBuf,
    ) -> CachedAritySurface {
        let stage_start = loader_stage_start();
        if let Some(outline) = self.bundled_outline(base, src) {
            let surface = outline.resolve_with(resolve);
            loader_stage_finish("compute_source_arity_surface", base, stage_start);
            return surface;
        }
        // This scan reads only file-level dependency directives and declaration
        // heads. Full directive validation, import-clause visibility, and body
        // diagnostics remain the responsibility of the normal parser and
        // `process_directives` path; this artifact is only kind metadata for
        // NEPLg2.1 prefix type boundaries.
        let scanned;
        let lex = match src.entry {
            Some(entry) if file_id == LOCAL_FILE => entry.lexed(),
            _ => {
                scanned = entry_source::lex(file_id, src.text);
                &scanned
            }
        };
        if lex
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
        {
            let surface = CachedAritySurface {
                local_type_arity_hints: Vec::new(),
                edges: Vec::new(),
                default_prelude_path: resolve("std/prelude_base"),
                no_prelude: false,
                implicit_default_prelude: false,
            };
            loader_stage_finish("compute_source_arity_surface", base, stage_start);
            return surface;
        }

        let surface = Self::source_outline(lex).resolve_with(resolve);
        loader_stage_finish("compute_source_arity_surface", base, stage_start);
        surface
    }

    fn source_outline(lex: &lexer::LexResult) -> bundled::SourceOutline {
        let mut edges = Vec::new();
        let mut no_prelude = false;
        for token in &lex.tokens {
            match &token.kind {
                TokenKind::DirPrelude(path) => {
                    edges.push(SourceImportEdge {
                        kind: SourceImportEdgeKind::Prelude,
                        target_path: path.clone(),
                        visibility: Visibility::Private,
                        import_clause: None,
                        test_dependency: false,
                        source_order: edges.len(),
                    });
                }
                TokenKind::DirNoPrelude => no_prelude = true,
                TokenKind::DirImport(text) => {
                    let (path, clause, visibility, test_dependency) =
                        parser::parse_import_directive_parts(text);
                    if !path.is_empty() {
                        edges.push(SourceImportEdge {
                            kind: SourceImportEdgeKind::Import,
                            target_path: path,
                            visibility,
                            import_clause: Some(clause),
                            test_dependency,
                            source_order: edges.len(),
                        });
                    }
                }
                TokenKind::DirInclude(path) => {
                    edges.push(SourceImportEdge {
                        kind: SourceImportEdgeKind::Include,
                        target_path: path.clone(),
                        visibility: Visibility::Pub,
                        import_clause: None,
                        test_dependency: false,
                        source_order: edges.len(),
                    });
                }
                _ => {}
            }
        }

        bundled::SourceOutline {
            local_type_arity_hints: parser::type_arity_hints_from_tokens(&lex.tokens),
            edges,
            no_prelude,
        }
    }

    fn process_directives(
        &self,
        base: PathBuf,
        module: Module,
        sm: &mut SourceMap,
        cache: &mut BTreeMap<PathBuf, Module>,
        processing: &mut BTreeSet<PathBuf>,
        imported_once: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        is_root: bool,
    ) -> Result<Module, LoaderError> {
        let Module {
            doc,
            indent_width,
            mut directives,
            root,
        } = module;
        let root_span = root.span;
        let module_items = root.items;
        let resolve = |sm: &mut SourceMap, cache: &mut ShallowTypeArityHintCache, spec: &str| {
            let target = cache.resolve_import(self, &base, spec);
            sm.record_import(root_span.file_id, spec, path_to_source_label(&target));
            target
        };
        let mut items = Vec::new();
        let mut prelude_paths = Vec::new();
        let mut no_prelude = false;
        for d in &directives {
            match d {
                Directive::Prelude { path, .. } => prelude_paths.push(path.clone()),
                Directive::NoPrelude { .. } => no_prelude = true,
                _ => {}
            }
        }
        if is_root && !no_prelude && prelude_paths.is_empty() {
            prelude_paths.push(String::from("std/prelude_base"));
        }
        for path in prelude_paths {
            let target = resolve(sm, shallow_type_arity_cache, &path);
            if imported_once.insert(target.clone()) {
                let imp_mod = self.load_file(
                    target,
                    sm,
                    cache,
                    processing,
                    imported_once,
                    shallow_type_arity_cache,
                    false,
                )?;
                append_loaded_module_contents(&mut directives, &mut items, imp_mod);
            }
        }
        for stmt in module_items {
            match stmt {
                Stmt::Directive(Directive::Import { path, .. }) => {
                    let target = resolve(sm, shallow_type_arity_cache, &path);
                    if imported_once.insert(target.clone()) {
                        let imp_mod = self.load_file(
                            target,
                            sm,
                            cache,
                            processing,
                            imported_once,
                            shallow_type_arity_cache,
                            false,
                        )?;
                        // Propagate non-file-scoped directives (e.g., externs) so
                        // symbols declared in stdlib become visible to the parent
                        // module during later compilation phases.
                        // Do not propagate file-scoped directives like #entry/#target/#indent
                        append_loaded_module_contents(&mut directives, &mut items, imp_mod);
                    }
                }
                Stmt::Directive(Directive::Include { path, .. }) => {
                    let target = resolve(sm, shallow_type_arity_cache, &path);
                    let inc_mod = self.load_file(
                        target,
                        sm,
                        cache,
                        processing,
                        imported_once,
                        shallow_type_arity_cache,
                        false,
                    )?;
                    // Propagate non-file-scoped directives from included modules as well.
                    append_loaded_module_contents(&mut directives, &mut items, inc_mod);
                }
                _ => items.push(stmt),
            }
        }
        Ok(Module {
            doc,
            indent_width,
            directives,
            root: crate::ast::Block {
                items,
                span: root_span,
            },
        })
    }

    fn process_directives_with(
        &self,
        base: PathBuf,
        module: Module,
        sm: &mut SourceMap,
        cache: &mut BTreeMap<PathBuf, Module>,
        processing: &mut BTreeSet<PathBuf>,
        imported_once: &mut BTreeSet<PathBuf>,
        shallow_type_arity_cache: &mut ShallowTypeArityHintCache,
        is_root: bool,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        mut session_cache: Option<&mut LoaderSessionCache>,
        mut nepl_meta_edge_probes: Option<&mut Vec<NeplMetaDependencyEdgePreTypecheckProbe>>,
        mut edge_materializer: Option<&mut NeplMetaDependencyEdgeMaterializer<'_>>,
        mut materialized_public_surfaces: Option<
            &mut Vec<crate::typecheck::MaterializedPublicSurfaceInput>,
        >,
    ) -> Result<Module, LoaderError> {
        let Module {
            doc,
            indent_width,
            mut directives,
            root,
        } = module;
        let root_span = root.span;
        let module_items = root.items;
        let mut items = Vec::new();
        let mut prelude_paths = Vec::new();
        let mut no_prelude = false;
        for d in &directives {
            match d {
                Directive::Prelude { path, .. } => prelude_paths.push(path.clone()),
                Directive::NoPrelude { .. } => no_prelude = true,
                _ => {}
            }
        }
        if is_root && !no_prelude && prelude_paths.is_empty() {
            prelude_paths.push(String::from("std/prelude_base"));
        }
        for path in prelude_paths {
            let target = self.resolve_dependency(sm, root_span.file_id, &base, &path);
            if import_not_seen(imported_once, &target) {
                let mut staged_nepl_meta_edge_probes = Vec::new();
                let mut staged_materialized_public_surfaces = Vec::new();
                let staged_nepl_meta_edge_probes_out = if nepl_meta_edge_probes.is_some() {
                    Some(&mut staged_nepl_meta_edge_probes)
                } else {
                    None
                };
                let staged_materialized_public_surfaces_out =
                    if materialized_public_surfaces.is_some() {
                        Some(&mut staged_materialized_public_surfaces)
                    } else {
                        None
                    };
                let imp_mod = self.load_file_with(
                    &target,
                    sm,
                    cache,
                    processing,
                    imported_once,
                    shallow_type_arity_cache,
                    false,
                    provider,
                    session_cache.as_deref_mut(),
                    staged_nepl_meta_edge_probes_out,
                    edge_materializer.as_deref_mut(),
                    staged_materialized_public_surfaces_out,
                )?;
                let probe = self.nepl_meta_dependency_edge_probe_with(
                    &target,
                    None,
                    sm,
                    provider,
                    session_cache.as_deref_mut(),
                    shallow_type_arity_cache,
                    nepl_meta_edge_probes.is_some() || edge_materializer.is_some(),
                );
                let mut materialized_surface = Vec::new();
                let mut materialized_surface_out = if materialized_public_surfaces.is_some() {
                    Some(&mut materialized_surface)
                } else {
                    None
                };
                if try_materialize_nepl_meta_dependency_edge(
                    probe.as_ref(),
                    &mut edge_materializer,
                    &mut materialized_surface_out,
                ) {
                    if let Some(probe) = probe {
                        push_loader_artifact(&mut nepl_meta_edge_probes, probe);
                    }
                    commit_staged_loader_artifacts(
                        &mut materialized_public_surfaces,
                        materialized_surface,
                    );
                    continue;
                }
                commit_staged_loader_artifacts(
                    &mut nepl_meta_edge_probes,
                    staged_nepl_meta_edge_probes,
                );
                commit_staged_loader_artifacts(
                    &mut materialized_public_surfaces,
                    staged_materialized_public_surfaces,
                );
                if let Some(probe) = probe {
                    push_loader_artifact(&mut nepl_meta_edge_probes, probe);
                }
                append_loaded_module_contents(&mut directives, &mut items, imp_mod);
            }
        }
        for stmt in module_items {
            match stmt {
                Stmt::Directive(Directive::Import {
                    path,
                    clause,
                    test_dependency,
                    ..
                }) => {
                    let target = self.resolve_dependency(sm, root_span.file_id, &base, &path);
                    if import_not_seen(imported_once, &target) {
                        let mut staged_nepl_meta_edge_probes = Vec::new();
                        let mut staged_materialized_public_surfaces = Vec::new();
                        let staged_nepl_meta_edge_probes_out = if nepl_meta_edge_probes.is_some() {
                            Some(&mut staged_nepl_meta_edge_probes)
                        } else {
                            None
                        };
                        let staged_materialized_public_surfaces_out =
                            if materialized_public_surfaces.is_some() {
                                Some(&mut staged_materialized_public_surfaces)
                            } else {
                                None
                            };
                        let imp_mod = if test_dependency {
                            self.load_file_with(
                                &target,
                                sm,
                                cache,
                                processing,
                                imported_once,
                                shallow_type_arity_cache,
                                false,
                                provider,
                                session_cache.as_deref_mut(),
                                staged_nepl_meta_edge_probes_out,
                                None,
                                None,
                            )?
                        } else {
                            self.load_file_with(
                                &target,
                                sm,
                                cache,
                                processing,
                                imported_once,
                                shallow_type_arity_cache,
                                false,
                                provider,
                                session_cache.as_deref_mut(),
                                staged_nepl_meta_edge_probes_out,
                                edge_materializer.as_deref_mut(),
                                staged_materialized_public_surfaces_out,
                            )?
                        };
                        let probe = self.nepl_meta_dependency_edge_probe_with(
                            &target,
                            Some(&clause),
                            sm,
                            provider,
                            session_cache.as_deref_mut(),
                            shallow_type_arity_cache,
                            nepl_meta_edge_probes.is_some() || edge_materializer.is_some(),
                        );
                        let mut materialized_surface = Vec::new();
                        let mut materialized_surface_out = if materialized_public_surfaces.is_some()
                        {
                            Some(&mut materialized_surface)
                        } else {
                            None
                        };
                        if !test_dependency
                            && try_materialize_nepl_meta_dependency_edge(
                                probe.as_ref(),
                                &mut edge_materializer,
                                &mut materialized_surface_out,
                            )
                        {
                            if let Some(probe) = probe {
                                push_loader_artifact(&mut nepl_meta_edge_probes, probe);
                            }
                            commit_staged_loader_artifacts(
                                &mut materialized_public_surfaces,
                                materialized_surface,
                            );
                            continue;
                        }
                        commit_staged_loader_artifacts(
                            &mut nepl_meta_edge_probes,
                            staged_nepl_meta_edge_probes,
                        );
                        commit_staged_loader_artifacts(
                            &mut materialized_public_surfaces,
                            staged_materialized_public_surfaces,
                        );
                        if let Some(probe) = probe {
                            push_loader_artifact(&mut nepl_meta_edge_probes, probe);
                        }
                        append_loaded_module_contents(&mut directives, &mut items, imp_mod);
                    } else if test_dependency {
                        let target_label = canonical_path_string(&target);
                        let was_materialized =
                            materialized_public_surfaces
                                .as_deref()
                                .is_some_and(|surfaces| {
                                    surfaces
                                        .iter()
                                        .any(|surface| surface.module_path == target_label)
                                });
                        if was_materialized {
                            let mut promoted_cache = BTreeMap::new();
                            let mut promoted_processing = BTreeSet::new();
                            let mut promoted_imported_once = BTreeSet::new();
                            let mut promoted_type_arity_cache =
                                ShallowTypeArityHintCache::default();
                            let imp_mod = self.load_file_with(
                                &target,
                                sm,
                                &mut promoted_cache,
                                &mut promoted_processing,
                                &mut promoted_imported_once,
                                &mut promoted_type_arity_cache,
                                false,
                                provider,
                                session_cache.as_deref_mut(),
                                None,
                                None,
                                None,
                            )?;
                            let promoted_labels = promoted_imported_once
                                .iter()
                                .chain(core::iter::once(&target))
                                .map(canonical_path_string)
                                .collect::<BTreeSet<_>>();
                            if let Some(surfaces) = materialized_public_surfaces.as_deref_mut() {
                                surfaces.retain(|surface| {
                                    !promoted_labels.contains(&surface.module_path)
                                });
                            }
                            append_loaded_module_contents(&mut directives, &mut items, imp_mod);
                        }
                    }
                }
                Stmt::Directive(Directive::Include { path, .. }) => {
                    let target = self.resolve_dependency(sm, root_span.file_id, &base, &path);
                    let inc_mod = self.load_file_with(
                        &target,
                        sm,
                        cache,
                        processing,
                        imported_once,
                        shallow_type_arity_cache,
                        false,
                        provider,
                        session_cache.as_deref_mut(),
                        nepl_meta_edge_probes.as_deref_mut(),
                        edge_materializer.as_deref_mut(),
                        materialized_public_surfaces.as_deref_mut(),
                    )?;
                    append_loaded_module_contents(&mut directives, &mut items, inc_mod);
                }
                _ => items.push(stmt),
            }
        }
        Ok(Module {
            doc,
            indent_width,
            directives,
            root: crate::ast::Block {
                items,
                span: root_span,
            },
        })
    }

    fn nepl_meta_dependency_edge_probe_with(
        &self,
        target: &PathBuf,
        import_clause: Option<&ImportClause>,
        sm: &SourceMap,
        provider: &mut dyn FnMut(&PathBuf) -> Result<String, LoaderError>,
        session_cache: Option<&mut LoaderSessionCache>,
        shallow: &mut ShallowTypeArityHintCache,
        requested: bool,
    ) -> Option<NeplMetaDependencyEdgePreTypecheckProbe> {
        // 通常の読み込みで依存先を単独のモジュールとして再解析する必要はない。
        if !requested {
            return None;
        }
        let Some(session_cache) = session_cache else {
            return None;
        };
        let target = canonicalize_path(target);
        if !self.configured_stdlib_source_path(&target) {
            return None;
        }
        let target_label = path_to_source_label(&target);
        let Some(target_file_id) = sm
            .iter_paths()
            .find(|(_, path)| path.as_str() == target_label)
            .map(|(file_id, _)| file_id)
        else {
            return None;
        };
        let Ok(source) = provider(&target) else {
            return None;
        };
        let target_source_key_hash = nepl_meta_source_key_hash_for_source(source.as_str());
        let target_source_capability_policy_set_hash =
            self.nepl_meta_source_capability_policy_set_hash_for_loaded_target(&target, sm);
        let target_surface = self.source_arity_surface(
            &target, LOCAL_FILE, &LoaderSource::new(&source), Some(session_cache),
        );
        let Ok(dependency_public_surface_hash) = self
            .dependency_aggregate_public_surface_hash_for_path_with(
                &target,
                provider,
                session_cache,
                shallow,
                &mut BTreeSet::new(),
                &mut BTreeMap::new(),
            )
        else {
            return None;
        };
        let target_module_surface = target_surface.to_nepl_meta_module_surface(&target);
        let probe = NeplMetaDependencyEdgePreTypecheckProbe {
            target_module_path: target_module_surface.canonical_module_path.clone(),
            target_file_id,
            target_module_surface,
            target_source_key_hash,
            target_source_capability_policy_set_hash,
            dependency_public_surface_hash,
            import_clause: import_clause.map(nepl_meta_import_clause),
        };
        Some(probe)
    }

    fn nepl_meta_source_capability_policy_set_hash_for_loaded_target(
        &self,
        target: &PathBuf,
        sm: &SourceMap,
    ) -> Option<u64> {
        let target_label = path_to_source_label(target);
        for (file_id, path) in sm.iter_paths() {
            if path.as_str() == target_label {
                let policy_hash = sm.source_capability_policy_hash_for_file(file_id)?;
                return Some(
                    crate::compiler::resource_summary_source_capability_policy_set_hash_for_single_file(
                        path.as_str(),
                        policy_hash,
                    ),
                );
            }
        }
        None
    }

    fn parse_provider_module_with_session_cache(
        &self,
        canon: &PathBuf,
        file_id: FileId,
        src: &LoaderSource<'_>,
        type_arity_hints: Vec<(String, usize)>,
        session_cache: Option<&mut LoaderSessionCache>,
    ) -> Result<(Module, SourceCapabilities), CoreError> {
        let Some(session_cache) = session_cache else {
            let module = self.parse_source(canon, file_id, src, type_arity_hints)?;
            let capabilities = self.source_capabilities_for_module(canon, &module);
            return Ok((module, capabilities));
        };

        if !self.configured_stdlib_source_path(canon) {
            session_cache.record_parsed_module_bypass();
            session_cache.record_public_surface_hash_bypass();
            let module = self.parse_source(canon, file_id, src, type_arity_hints)?;
            let capabilities = self.source_capabilities_for_module(canon, &module);
            return Ok((module, capabilities));
        }

        let key = session_cache.key_for(canon, src, &type_arity_hints);
        if let Some(entry) = session_cache.get_parsed_module(&key) {
            let mut module = entry.module.clone();
            remap_module_file_id(&mut module, CACHED_MODULE_FILE_ID, file_id);
            // 同じパスでも標準ライブラリの起点により、処理系が認める型の定義元は変わる。
            let capabilities = if entry.capability_root == self.stdlib_root {
                entry.capabilities.clone()
            } else {
                self.source_capabilities_for_module(canon, &module)
            };
            return Ok((module, capabilities));
        }

        let surface = self.source_arity_surface(canon, file_id, src, Some(session_cache));
        let entry = self.parse_cacheable_module(canon, file_id, src, type_arity_hints, surface)?;
        let loaded = (entry.module.clone(), entry.capabilities.clone());
        session_cache.store_parsed_module(key, file_id, entry);
        Ok(loaded)
    }

    /// 解析キーに含まれない依存先の解決結果まで一致した場合は保存値を使う。
    /// 解決先が異なる場合は解析済みの木と今回の依存先から再計算する。
    fn provider_public_surface_hash(
        &self,
        canon: &PathBuf,
        file_id: FileId,
        src: &LoaderSource<'_>,
        type_arity_hints: Vec<(String, usize)>,
        surface: SharedAritySurface,
        session_cache: &mut LoaderSessionCache,
    ) -> Result<u64, CoreError> {
        let key = session_cache.key_for(canon, src, &type_arity_hints);
        if let Some(entry) = session_cache.get_parsed_module(&key) {
            if entry.public_surface_dependency == surface {
                #[cfg(test)]
                self.reused_surface_hashes.set(self.reused_surface_hashes.get() + 1);
                return Ok(entry.public_surface_hash);
            }
            return Ok(module_public_surface_hash(&entry.module, Some(&surface)));
        }

        let entry = self.parse_cacheable_module(canon, file_id, src, type_arity_hints, surface)?;
        let hash = entry.public_surface_hash;
        session_cache.store_parsed_module(key, file_id, entry);
        Ok(hash)
    }

    /// 解析と権限の判定には現在のファイル番号を使う。保管する木だけを格納時に正規化する。
    fn parse_cacheable_module(
        &self,
        canon: &PathBuf,
        file_id: FileId,
        src: &LoaderSource<'_>,
        type_arity_hints: Vec<(String, usize)>,
        public_surface_dependency: SharedAritySurface,
    ) -> Result<CachedParsedModule, CoreError> {
        let module = self.parse_source(canon, file_id, src, type_arity_hints)?;
        let capabilities = self.source_capabilities_for_module(canon, &module);
        let public_surface_hash = module_public_surface_hash(&module, Some(&public_surface_dependency));
        Ok(CachedParsedModule {
            module,
            capability_root: self.stdlib_root.clone(),
            capabilities,
            public_surface_dependency,
            public_surface_hash,
        })
    }

    fn parse_source(
        &self,
        canon: &PathBuf,
        file_id: FileId,
        src: &LoaderSource<'_>,
        hints: Vec<(String, usize)>,
    ) -> Result<Module, CoreError> {
        self.parse_source_with_tokens(canon, file_id, src, hints, None)
    }

    fn parse_source_with_tokens(
        &self,
        canon: &PathBuf,
        file_id: FileId,
        src: &LoaderSource<'_>,
        hints: Vec<(String, usize)>,
        tokens: Option<lexer::LexResult>,
    ) -> Result<Module, CoreError> {
        if let Some(module) = self.bundled_module(canon, file_id, src, &hints) {
            return Ok(module);
        }
        if let Some(tokens) = tokens {
            return Self::parse_lexed_module(file_id, tokens, hints);
        }
        self.parse_module_with_type_arity_hints(file_id, src.text, hints)
    }

    fn parse_module_with_type_arity_hints(
        &self,
        file_id: FileId,
        src: impl AsRef<str>,
        type_arity_hints: Vec<(String, usize)>,
    ) -> Result<Module, CoreError> {
        let lex = entry_source::lex(file_id, src.as_ref());
        Self::parse_lexed_module(file_id, lex, type_arity_hints)
    }

    fn parse_lexed_module(
        file_id: FileId,
        lex: lexer::LexResult,
        type_arity_hints: Vec<(String, usize)>,
    ) -> Result<Module, CoreError> {
        if lex
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
        {
            return Err(CoreError::from_diagnostics(lex.diagnostics));
        }
        let parse = parser::parse_tokens_with_type_arity_hints(file_id, lex, type_arity_hints);
        if parse
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
        {
            return Err(CoreError::from_diagnostics(parse.diagnostics));
        }
        if let Some(module) = parse.module {
            Ok(module)
        } else {
            Err(CoreError::from_diagnostics(parse.diagnostics))
        }
    }

    // 読み込み済みのモジュールにも、インポート元ごとの可視範囲がある。
    fn resolve_dependency(
        &self,
        sm: &mut SourceMap,
        source: crate::span::FileId,
        base: &PathBuf,
        spec: &str,
    ) -> PathBuf {
        let target = self.resolve_path(base, spec);
        sm.record_import(source, spec, path_to_source_label(&target));
        target
    }

    /// 検査結果を読み込み前に再利用する場合、別名を経由する依存先は
    /// 解決後のパスだけでは同じファイルを参照することを確認できない。
    #[cfg(not(target_arch = "wasm32"))]
    pub fn imports_use_direct_paths(&self, source_map: &SourceMap) -> bool {
        use std::path::{Component, Path};

        source_map.iter_import_paths().all(|(source, spec, target)| {
            // dir/../ の dir がリンクに変わると、その親が別の場所を指し得る。
            // 先頭の ../ は正規化済みの参照元から親を選ぶため影響しない。
            let mut entered_directory = false;
            for component in Path::new(spec).components() {
                match component {
                    Component::Normal(_) => entered_directory = true,
                    Component::ParentDir if entered_directory => return false,
                    _ => {}
                }
            }
            let path = self.import_path(Path::new(source.as_str()), spec);
            normalize_path_lexically(&path) == Path::new(target.as_str())
        })
    }

    fn import_path(&self, base: &std::path::Path, spec: &str) -> PathBuf {
        let is_std_import = !spec.starts_with('.') && !spec.starts_with('/');
        let mut p = if is_std_import {
            self.stdlib_root.join(spec)
        } else {
            base.parent()
                .map(|p| p.join(spec))
                .unwrap_or_else(|| PathBuf::from(spec))
        };
        if p.extension().is_none() {
            p = p.with_extension("nepl");
        }
        p
    }

    fn resolve_path(&self, base: &PathBuf, spec: &str) -> PathBuf {
        let p = self.import_path(base, spec);
        let p = canonicalize_path(&p);
        loader_log!(
            "[Loader] resolve_path: base={:?}, spec={:?} -> {:?}",
            base,
            spec,
            p
        );
        p
    }

    fn source_capabilities_for_module(
        &self,
        canon: &PathBuf,
        module: &Module,
    ) -> SourceCapabilities {
        if self.configured_stdlib_source_path(canon) {
            let mut capabilities = module_source_capabilities(module);
            capabilities
                .retain_use_sites(|site| self.source_capability_use_site_allowed(canon, site));
            capabilities
        } else {
            SourceCapabilities::none()
        }
    }

    fn source_capability_use_site_allowed(
        &self,
        canon: &PathBuf,
        site: &SourceCapabilityUseSite,
    ) -> bool {
        match site {
            SourceCapabilityUseSite::CompilerMemoryTypeDefinition { memory_type, .. } => {
                self.canonical_compiler_memory_type_definition_path(*memory_type) == *canon
            }
            _ => true,
        }
    }

    fn canonical_compiler_memory_type_definition_path(
        &self,
        memory_type: CompilerMemoryType,
    ) -> PathBuf {
        match memory_type {
            CompilerMemoryType::RawPointer | CompilerMemoryType::OwnerToken => {
                canonicalize_path(&self.stdlib_root.join("core").join("mem").join("types.nepl"))
            }
        }
    }

    fn configured_stdlib_source_path(&self, canon: &PathBuf) -> bool {
        canon.starts_with(&self.stdlib_root)
    }
}

#[cfg(test)]
fn stdlib_path(root: &PathBuf, segments: &[&str]) -> PathBuf {
    segments
        .iter()
        .fold(root.clone(), |path, segment| path.join(segment))
}

#[cfg(not(target_arch = "wasm32"))]
fn read_file_to_string(path: &PathBuf) -> Result<String, LoaderError> {
    fs::read_to_string(path).map_err(|e| LoaderError::Io(format!("{e}")))
}

#[cfg(target_arch = "wasm32")]
fn read_file_to_string(_path: &PathBuf) -> Result<String, LoaderError> {
    Err(LoaderError::Io(
        "filesystem access is not available on this target".into(),
    ))
}

fn append_loaded_module_contents(
    directives: &mut Vec<Directive>,
    items: &mut Vec<Stmt>,
    module: Module,
) {
    // 各依存先の宣言順を保ちながら、最初の列は領域ごと引き継ぐ。
    // 後続の列はファイル内だけで有効な指示を除いてから一括で移動する。
    fn append<T>(target: &mut Vec<T>, mut source: Vec<T>, local: impl Fn(&T) -> bool) {
        source.retain(|value| !local(value));
        if target.is_empty() {
            *target = source;
        } else {
            target.append(&mut source);
        }
    }

    append(directives, module.directives, is_file_scoped_directive);
    append(items, module.root.items, is_file_scoped_directive_stmt);
}

fn is_file_scoped_directive(directive: &Directive) -> bool {
    matches!(
        directive,
        Directive::Entry { .. } | Directive::Target { .. } | Directive::IndentWidth { .. }
    )
}

fn is_file_scoped_directive_stmt(stmt: &Stmt) -> bool {
    matches!(stmt, Stmt::Directive(directive) if is_file_scoped_directive(directive))
}

/// 実ファイルが存在する場合に、SourceMap の登録と同じ規則で絶対パスを返す。
#[cfg(not(target_arch = "wasm32"))]
pub fn canonical_source_path(path: &std::path::Path) -> Option<PathBuf> {
    let canonical = path.canonicalize().ok()?;
    Some(normalize_path_lexically(&strip_windows_verbatim_prefix(canonical)))
}

#[cfg(not(target_arch = "wasm32"))]
fn canonicalize_path(path: &PathBuf) -> PathBuf {
    canonical_source_path(path)
        .unwrap_or_else(|| normalize_path_lexically(&strip_windows_verbatim_prefix(path.clone())))
}

#[cfg(target_arch = "wasm32")]
fn canonicalize_path(path: &PathBuf) -> PathBuf {
    normalize_path_lexically(path)
}

/// Normalize path segments without filesystem access.
/// This keeps virtual paths stable across loader/provider boundaries.
fn normalize_path_lexically(path: &PathBuf) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(all(not(target_arch = "wasm32"), windows))]
fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{}", rest));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path
}

#[cfg(all(not(target_arch = "wasm32"), not(windows)))]
fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    path
}

fn path_to_source_label(path: &PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

fn try_materialize_nepl_meta_dependency_edge(
    probe: Option<&NeplMetaDependencyEdgePreTypecheckProbe>,
    edge_materializer: &mut Option<&mut NeplMetaDependencyEdgeMaterializer<'_>>,
    materialized_public_surfaces: &mut Option<
        &mut Vec<crate::typecheck::MaterializedPublicSurfaceInput>,
    >,
) -> bool {
    let Some(probe) = probe else {
        return false;
    };
    let Some(edge_materializer) = edge_materializer.as_deref_mut() else {
        return false;
    };
    let Some(materialized_public_surfaces) = materialized_public_surfaces.as_deref_mut() else {
        return false;
    };
    let Some(table) = edge_materializer(probe) else {
        return false;
    };
    materialized_public_surfaces.push(crate::typecheck::MaterializedPublicSurfaceInput {
        table,
        module_path: probe.target_module_path.clone(),
        file_id: probe.target_file_id,
    });
    true
}

fn commit_staged_loader_artifacts<T>(target: &mut Option<&mut Vec<T>>, staged: Vec<T>) {
    if let Some(target) = target.as_deref_mut() {
        target.extend(staged);
    }
}

fn push_loader_artifact<T>(target: &mut Option<&mut Vec<T>>, value: T) {
    if let Some(target) = target.as_deref_mut() {
        target.push(value);
    }
}

fn import_not_seen(imported_once: &mut BTreeSet<PathBuf>, target: &PathBuf) -> bool {
    imported_once.insert(canonicalize_path(target))
}

/// `@merge` 配下の宣言は、親と兄弟のソースを解析するときにも必要になる。
/// 先読みした宣言だけをたどり、各部品が通常の import で導入した型は共有しない。
/// 結合元のヒントを含めた結果を構文解析キャッシュのキーに使う。
fn extend_with_merged_declarations(
    base: &PathBuf,
    cache: &mut ShallowTypeArityHintCache,
    hints: &mut Vec<(String, usize)>,
) {
    let Some(entry) = cache.get(base) else {
        return;
    };
    if let Some(declarations) = &entry.merged_declarations {
        push_loader_type_arity_hints(hints, declarations.as_ref().clone());
        return;
    }
    let merged = |edge: &SourceImportEdge| matches!(edge.import_clause, Some(ImportClause::Merge));
    if !entry.surface.edges.iter().any(merged) {
        return;
    }
    let mut stack = alloc::vec![base.clone()];
    let mut members = BTreeSet::new();
    let mut declarations = Vec::new();
    while let Some(path) = stack.pop() {
        let Some(member) = cache.get(&path) else {
            continue;
        };
        if !members.insert(path) {
            continue;
        }
        push_loader_type_arity_hints(
            &mut declarations,
            member.surface.local_type_arity_hints.clone(),
        );
        for edge in member
            .surface
            .edges
            .iter()
            .rev()
            .filter(|edge| merged(edge))
        {
            stack.push(edge.target_path.clone());
        }
    }
    let declarations = Rc::new(declarations);
    for path in members {
        if path != *base {
            if let Some(member) = cache.get_mut(&path) {
                member
                    .merged_declarations
                    .get_or_insert_with(|| Rc::clone(&declarations));
            }
        }
    }
}

fn canonicalize_shallow_type_arity_path(
    path: &PathBuf,
    cache: &ShallowTypeArityHintCache,
) -> PathBuf {
    if cache.contains_key(path) {
        path.clone()
    } else {
        canonicalize_path(path)
    }
}

/// 通常 import は import-once 集合だけで再読込を防ぎ、include だけが完成済み module を再利用する。
///
/// import 済み module は依存先を展開した累積 AST なので、各階層で clone して保持すると深い
/// import chain の保持量が二次増加する。include だけで到達した module は同じ内容を複数箇所へ
/// 展開できるよう cache を使う。入口の結果は呼び出し元へ移動し、再利用の対象から外す。
fn cache_loaded_module_for_reuse(
    cache: &mut BTreeMap<PathBuf, Module>,
    imported_once: &BTreeSet<PathBuf>,
    canon: &PathBuf,
    module: &Module,
) {
    if !imported_once.contains(canon) {
        cache.insert(canon.clone(), module.clone());
    }
}

fn push_unique_canonical_path(
    paths: &mut Vec<PathBuf>,
    seen: &mut BTreeSet<PathBuf>,
    path: &PathBuf,
) {
    // 依存先は宣言の一覧を作るときに解決済みである。
    if seen.insert(path.clone()) {
        paths.push(path.clone());
    }
}

fn nepl_meta_import_clause(clause: &ImportClause) -> NeplMetaImportClause {
    match clause {
        ImportClause::DefaultAlias => NeplMetaImportClause::DefaultAlias,
        ImportClause::Alias(name) => NeplMetaImportClause::Alias(name.clone()),
        ImportClause::Open => NeplMetaImportClause::Open,
        ImportClause::Selective(items) => NeplMetaImportClause::Selective(
            items
                .iter()
                .map(|item| NeplMetaImportItem {
                    name: item.name.clone(),
                    alias: item.alias.clone(),
                    glob: item.glob,
                })
                .collect(),
        ),
        ImportClause::Merge => NeplMetaImportClause::Merge,
    }
}

fn canonical_path_string(path: &PathBuf) -> String {
    canonicalize_path(path).to_string_lossy().into_owned()
}

fn usize_to_u32_saturating(value: usize) -> u32 {
    if value > u32::MAX as usize {
        u32::MAX
    } else {
        value as u32
    }
}

/// Merge dependency arity hints while preserving the latest known declaration.
///
/// Import graphs can expose the same constructor through multiple facades. The
/// parser needs a single arity for boundary detection, and duplicate entries
/// with the same name should therefore refresh rather than accumulate.
/// 依存先ごとに選択 import の別名をまとめる。再公開時には非公開の別名を除外する。
fn imported_type_aliases(
    edges: &[SourceImportEdge],
    exported_only: bool,
) -> BTreeMap<PathBuf, Vec<(&str, &str)>> {
    let mut aliases = BTreeMap::new();
    for edge in edges {
        let Some(ImportClause::Selective(items)) = &edge.import_clause else {
            continue;
        };
        if exported_only && !edge.public_reexport_eligible() {
            continue;
        }
        for item in items {
            if let Some(alias) = &item.alias {
                aliases
                    .entry(edge.target_path.clone())
                    .or_insert_with(Vec::new)
                    .push((item.name.as_str(), alias.as_str()));
            }
        }
    }
    aliases
}

/// 別名にも元の宣言と同じ型引数の個数を割り当てる。
/// 同じ import に書いた別名を他の別名の定義に使うことはできない。
fn push_imported_type_arity_hints(
    target: &mut Vec<(String, usize)>,
    mut source: Vec<(String, usize)>,
    aliases: Option<&Vec<(&str, &str)>>,
) {
    if let Some(aliases) = aliases {
        let declared = source.len();
        for &(original, alias) in aliases {
            if let Some((_, arity)) = source[..declared].iter().find(|(name, _)| name == original) {
                source.push((alias.to_string(), *arity));
            }
        }
    }
    push_loader_type_arity_hints(target, source);
}

fn push_loader_type_arity_hints(target: &mut Vec<(String, usize)>, source: Vec<(String, usize)>) {
    for (name, arity) in source {
        if let Some((_, existing_arity)) = target.iter_mut().rev().find(|(known, _)| known == &name)
        {
            *existing_arity = arity;
        } else {
            target.push((name, arity));
        }
    }
}

fn hash_type_arity_hints(type_arity_hints: &[(String, usize)]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for (name, arity) in type_arity_hints {
        fnv1a64_update(&mut hash, name.as_bytes());
        fnv1a64_update(&mut hash, &[0]);
        fnv1a64_update(&mut hash, arity.to_string().as_bytes());
        fnv1a64_update(&mut hash, &[0xff]);
    }
    hash
}

/// Hash the module surface that can affect downstream modules.
///
/// This is intentionally a stable frontend artifact, not a typed HIR cache. It
/// includes public declaration headers, logical import/prelude/include edges,
/// public re-export directives, and impl headers because those can affect name
/// lookup, kind boundaries, trait lookup, and later typed public-surface cache
/// invalidation. It excludes docs, spans, private function bodies, `SourceMap`,
/// `ImportResolution`, `TypeId`, Resource IR, and codegen fragments.
fn module_public_surface_hash(
    module: &Module,
    dependency_surface: Option<&CachedAritySurface>,
) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    fnv1a64_update(&mut hash, LOADER_SESSION_CACHE_VERSION.as_bytes());
    hash_str(&mut hash, "module-public-surface-v1");
    match dependency_surface {
        Some(surface) => {
            hash_u8(&mut hash, 1);
            hash_public_dependency_surface(&mut hash, surface);
        }
        None => hash_u8(&mut hash, 0),
    }
    for directive in &module.directives {
        hash_public_directive_surface(&mut hash, directive, dependency_surface.is_some());
    }
    for stmt in &module.root.items {
        hash_public_stmt_surface(&mut hash, stmt, module, dependency_surface.is_some());
    }
    hash
}

fn hash_public_dependency_surface(hash: &mut u64, surface: &CachedAritySurface) {
    hash_str(hash, "dependency-surface");
    hash_bool(hash, surface.no_prelude);
    hash_bool(hash, surface.implicit_default_prelude);
    hash_path(hash, &surface.default_prelude_path);
    let mut dependency_edges = surface.edges.iter().collect::<Vec<_>>();
    dependency_edges.sort_by_key(|edge| edge.source_order);
    hash_usize(hash, dependency_edges.len());
    for edge in dependency_edges {
        hash_source_import_edge(hash, edge);
    }
}

fn external_dependency_aggregate_public_surface_hash(path: &PathBuf) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    fnv1a64_update(&mut hash, LOADER_SESSION_CACHE_VERSION.as_bytes());
    hash_str(&mut hash, "external-dependency-public-surface-v1");
    hash_path(&mut hash, path);
    hash
}

fn cyclic_dependency_aggregate_public_surface_hash(path: &PathBuf, source: &str) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    fnv1a64_update(&mut hash, LOADER_SESSION_CACHE_VERSION.as_bytes());
    hash_str(&mut hash, "cyclic-dependency-public-surface-v1");
    hash_path(&mut hash, path);
    hash_u64(&mut hash, fnv1a64(source.as_bytes()));
    hash
}

fn hash_dependency_aggregate_public_surface_entries(hash: &mut u64, entries: &[(PathBuf, u64)]) {
    hash_usize(hash, entries.len());
    for (source_order, (path, dependency_hash)) in entries.iter().enumerate() {
        hash_usize(hash, source_order);
        hash_path(hash, path);
        hash_u64(hash, *dependency_hash);
    }
}

fn hash_public_directive_surface(
    hash: &mut u64,
    directive: &Directive,
    dependency_surface_hashed: bool,
) {
    match directive {
        Directive::Import {
            path, clause, vis, ..
        } if *vis == Visibility::Pub && !dependency_surface_hashed => {
            hash_str(hash, "directive.import.pub");
            hash_str(hash, path);
            hash_import_clause(hash, clause);
        }
        Directive::Include { path, .. } if !dependency_surface_hashed => {
            hash_str(hash, "directive.include.pub");
            hash_str(hash, path);
        }
        Directive::Extern {
            vis,
            module,
            name,
            func,
            signature,
            ..
        } if *vis == Visibility::Pub => {
            hash_str(hash, "directive.extern.pub");
            hash_str(hash, module);
            hash_str(hash, name);
            hash_str(hash, &func.name);
            hash_type_expr(hash, signature);
        }
        Directive::IfTarget { target, .. } => {
            hash_str(hash, "directive.if_target");
            hash_str(hash, target);
        }
        Directive::IfProfile { profile, .. } => {
            hash_str(hash, "directive.if_profile");
            hash_str(hash, profile);
        }
        Directive::Test { .. } | Directive::DependencyTest { .. } => {
            hash_str(hash, "directive.test");
        }
        Directive::NoPrelude { .. } => hash_str(hash, "directive.no_prelude"),
        Directive::Prelude { path, .. } if !dependency_surface_hashed => {
            hash_str(hash, "directive.prelude");
            hash_str(hash, path);
        }
        Directive::Entry { .. } | Directive::Target { .. } | Directive::IndentWidth { .. } => {}
        Directive::Import { .. }
        | Directive::Extern { .. }
        | Directive::Include { .. }
        | Directive::Prelude { .. } => {}
        Directive::Use { path, .. } => {
            hash_str(hash, "directive.use");
            hash_str(hash, path);
        }
    }
}

fn hash_public_stmt_surface(
    hash: &mut u64,
    stmt: &Stmt,
    module: &Module,
    dependency_surface_hashed: bool,
) {
    match stmt {
        Stmt::Directive(directive) => {
            hash_public_directive_surface(hash, directive, dependency_surface_hashed)
        }
        Stmt::FnDef(def) if def.vis == Visibility::Pub => hash_fn_def_signature(hash, def),
        Stmt::FnAlias(alias) if alias.vis == Visibility::Pub => hash_fn_alias(hash, alias, module),
        Stmt::StructDef(def) if def.vis == Visibility::Pub => hash_struct_def(hash, def),
        Stmt::EnumDef(def) if def.vis == Visibility::Pub => hash_enum_def(hash, def),
        Stmt::Trait(def) if def.vis == Visibility::Pub => hash_trait_def(hash, def),
        Stmt::Impl(def) => hash_impl_def(hash, def),
        Stmt::FnDef(_)
        | Stmt::FnAlias(_)
        | Stmt::StructDef(_)
        | Stmt::EnumDef(_)
        | Stmt::Trait(_)
        | Stmt::Expr(_)
        | Stmt::ExprSemi(_, _)
        | Stmt::Wasm(_)
        | Stmt::LlvmIr(_) => {}
    }
}

fn hash_fn_def_signature(hash: &mut u64, def: &FnDef) {
    hash_str(hash, "fn");
    hash_visibility(hash, def.vis);
    hash_str(hash, &def.name.name);
    hash_bool(hash, def.no_shadow);
    hash_type_params(hash, &def.type_params);
    hash_type_expr(hash, &def.signature);
    hash_usize(hash, def.params.len());
}

fn hash_fn_alias(hash: &mut u64, alias: &FnAlias, module: &Module) {
    hash_str(hash, "fn_alias");
    hash_visibility(hash, alias.vis);
    hash_str(hash, &alias.name.name);
    hash_bool(hash, alias.no_shadow);
    hash_str(hash, &alias.target.name);
    let matching_targets = module
        .root
        .items
        .iter()
        .filter_map(|stmt| match stmt {
            Stmt::FnDef(def) if def.name.name == alias.target.name => Some(def),
            _ => None,
        })
        .collect::<Vec<_>>();
    hash_usize(hash, matching_targets.len());
    for target in matching_targets {
        hash_fn_def_signature(hash, target);
    }
}

fn hash_struct_def(hash: &mut u64, def: &StructDef) {
    hash_str(hash, "struct");
    hash_str(hash, &def.name.name);
    hash_type_params(hash, &def.type_params);
    hash_usize(hash, def.fields.len());
    for (name, ty) in &def.fields {
        hash_str(hash, &name.name);
        hash_type_expr(hash, ty);
    }
}

fn hash_enum_def(hash: &mut u64, def: &EnumDef) {
    hash_str(hash, "enum");
    hash_str(hash, &def.name.name);
    hash_type_params(hash, &def.type_params);
    hash_usize(hash, def.variants.len());
    for variant in &def.variants {
        hash_str(hash, &variant.name.name);
        match &variant.payload {
            Some(payload) => {
                hash_u8(hash, 1);
                hash_type_expr(hash, payload);
            }
            None => hash_u8(hash, 0),
        }
    }
}

fn hash_trait_def(hash: &mut u64, def: &TraitDef) {
    hash_str(hash, "trait");
    hash_str(hash, &def.name.name);
    hash_type_params(hash, &def.type_params);
    hash_usize(hash, def.capabilities.len());
    for capability in &def.capabilities {
        hash_trait_capability(hash, capability);
    }
    hash_usize(hash, def.methods.len());
    for method in &def.methods {
        hash_fn_def_signature(hash, method);
    }
}

fn hash_impl_def(hash: &mut u64, def: &ImplDef) {
    hash_str(hash, "impl");
    hash_type_params(hash, &def.type_params);
    match &def.trait_ref {
        Some(trait_ref) => {
            hash_u8(hash, 1);
            hash_trait_ref(hash, trait_ref);
        }
        None => hash_u8(hash, 0),
    }
    hash_type_expr(hash, &def.target_ty);
    hash_usize(hash, def.methods.len());
    for method in &def.methods {
        hash_fn_def_signature(hash, method);
    }
}

fn hash_type_params(hash: &mut u64, params: &[TypeParam]) {
    hash_usize(hash, params.len());
    for param in params {
        hash_str(hash, &param.name.name);
        hash_usize(hash, param.bounds.len());
        for bound in &param.bounds {
            hash_trait_ref(hash, bound);
        }
    }
}

fn hash_trait_ref(hash: &mut u64, trait_ref: &TraitRef) {
    hash_str(hash, &trait_ref.name.name);
    hash_usize(hash, trait_ref.args.len());
    for arg in &trait_ref.args {
        hash_type_expr(hash, arg);
    }
}

fn hash_trait_capability(hash: &mut u64, capability: &TraitCapability) {
    match capability {
        TraitCapability::Copy => hash_str(hash, "copy"),
        TraitCapability::Clone => hash_str(hash, "clone"),
        TraitCapability::Drop => hash_str(hash, "drop"),
        TraitCapability::Unknown(name) => {
            hash_str(hash, "unknown");
            hash_str(hash, name);
        }
    }
}

fn hash_type_expr(hash: &mut u64, ty: &TypeExpr) {
    match ty.as_unspanned() {
        TypeExpr::Unit => hash_str(hash, "unit"),
        TypeExpr::I32 => hash_str(hash, "i32"),
        TypeExpr::U8 => hash_str(hash, "u8"),
        TypeExpr::F32 => hash_str(hash, "f32"),
        TypeExpr::Bool => hash_str(hash, "bool"),
        TypeExpr::Char => hash_str(hash, "char"),
        TypeExpr::Never => hash_str(hash, "never"),
        TypeExpr::Str => hash_str(hash, "str"),
        TypeExpr::Label(label) => {
            hash_str(hash, "label");
            match label {
                Some(label) => {
                    hash_u8(hash, 1);
                    hash_str(hash, label);
                }
                None => hash_u8(hash, 0),
            }
        }
        TypeExpr::Named(name) => {
            hash_str(hash, "named");
            hash_str(hash, name);
        }
        TypeExpr::Apply(base, args) => {
            hash_str(hash, "apply");
            hash_type_expr(hash, base);
            hash_usize(hash, args.len());
            for arg in args {
                hash_type_expr(hash, arg);
            }
        }
        TypeExpr::Boxed(inner) => {
            hash_str(hash, "boxed");
            hash_type_expr(hash, inner);
        }
        TypeExpr::Reference(inner, mutable) => {
            hash_str(hash, "ref");
            hash_bool(hash, *mutable);
            hash_type_expr(hash, inner);
        }
        TypeExpr::Tuple(items) => {
            hash_str(hash, "tuple");
            hash_usize(hash, items.len());
            for item in items {
                hash_type_expr(hash, item);
            }
        }
        TypeExpr::Function {
            params,
            result,
            effect,
        } => {
            hash_str(hash, "fn");
            hash_effect(hash, *effect);
            hash_usize(hash, params.len());
            for param in params {
                hash_type_expr(hash, param);
            }
            hash_type_expr(hash, result);
        }
        TypeExpr::Spanned(_, _) => unreachable!("as_unspanned removes span wrappers"),
    }
}

fn hash_effect(hash: &mut u64, effect: Effect) {
    match effect {
        Effect::Pure => hash_str(hash, "pure"),
        Effect::Impure => hash_str(hash, "impure"),
    }
}

fn hash_source_import_edge(hash: &mut u64, edge: &SourceImportEdge) {
    hash_u8(
        hash,
        match edge.kind {
            SourceImportEdgeKind::Prelude => 1,
            SourceImportEdgeKind::Import => 2,
            SourceImportEdgeKind::Include => 3,
        },
    );
    hash_path(hash, &edge.target_path);
    hash_visibility(hash, edge.visibility);
    match &edge.import_clause {
        Some(clause) => {
            hash_u8(hash, 1);
            hash_import_clause(hash, clause);
        }
        None => hash_u8(hash, 0),
    }
    hash_bool(hash, edge.test_dependency);
    hash_usize(hash, edge.source_order);
}

fn hash_import_clause(hash: &mut u64, clause: &ImportClause) {
    match clause {
        ImportClause::DefaultAlias => hash_u8(hash, 1),
        ImportClause::Alias(name) => {
            hash_u8(hash, 2);
            hash_str(hash, name);
        }
        ImportClause::Open => hash_u8(hash, 3),
        ImportClause::Selective(items) => {
            hash_u8(hash, 4);
            hash_usize(hash, items.len());
            for item in items {
                hash_str(hash, &item.name);
                match &item.alias {
                    Some(alias) => {
                        hash_u8(hash, 1);
                        hash_str(hash, alias);
                    }
                    None => hash_u8(hash, 0),
                }
                hash_bool(hash, item.glob);
            }
        }
        ImportClause::Merge => hash_u8(hash, 5),
    }
}

fn hash_visibility(hash: &mut u64, visibility: Visibility) {
    hash_u8(
        hash,
        match visibility {
            Visibility::Pub => 1,
            Visibility::Private => 2,
        },
    );
}

fn hash_path(hash: &mut u64, path: &PathBuf) {
    let canonical = canonicalize_path(path);
    hash_str(hash, &canonical.to_string_lossy());
}

fn hash_str(hash: &mut u64, value: &str) {
    fnv1a64_update(hash, value.as_bytes());
    fnv1a64_update(hash, &[0]);
}

fn hash_bool(hash: &mut u64, value: bool) {
    hash_u8(hash, if value { 1 } else { 0 });
}

fn hash_usize(hash: &mut u64, value: usize) {
    fnv1a64_update(hash, value.to_string().as_bytes());
    fnv1a64_update(hash, &[0]);
}

fn hash_u64(hash: &mut u64, value: u64) {
    fnv1a64_update(hash, &value.to_le_bytes());
    fnv1a64_update(hash, &[0]);
}

fn hash_u8(hash: &mut u64, value: u8) {
    fnv1a64_update(hash, &[value, 0xff]);
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    fnv1a64_update(&mut hash, bytes);
    hash
}

fn fnv1a64_update(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

#[cfg(test)]
mod tests {
    use super::*;

    use crate::effects::{PrivateCacheOp, RawBodyMemoryOp, RawMemoryOp, WasmRawBodyMemoryOp};
    use crate::resource_primitives::{
        CollectionSlotBorrowPrimitive, CollectionSlotLifecyclePrimitive,
    };
    use crate::source_map::{CompilerMemoryField, CompilerMemoryType, SourceCapabilityUseSite};
    use crate::span::Span;
    use alloc::vec;

    trait SourceCapabilitiesTestExt {
        fn allows_raw_memory_structural_boundary(&self) -> bool;
        fn allows_raw_address_view_boundary(&self) -> bool;
        fn allows_raw_address_alias_boundary(&self) -> bool;
        fn allows_owner_token_construct_boundary(&self) -> bool;
        fn allows_raw_memory_operation_boundary(&self, operation: RawMemoryOp) -> bool;
        fn allows_raw_body_memory_operation_boundary(&self, operation: RawBodyMemoryOp) -> bool;
        fn allows_owner_aggregate_constructor_boundary(&self, name: &str) -> bool;
        fn allows_owner_aggregate_field_boundary(&self) -> bool;
        fn allows_compiler_memory_field_boundary(&self, field: CompilerMemoryField) -> bool;
        fn allows_compiler_memory_type_definition(&self, memory_type: CompilerMemoryType) -> bool;
        fn allows_collection_slot_lifecycle_boundary(
            &self,
            primitive: CollectionSlotLifecyclePrimitive,
        ) -> bool;
        fn allows_collection_slot_borrow_boundary(
            &self,
            primitive: CollectionSlotBorrowPrimitive,
        ) -> bool;
        fn allows_private_cache_boundary(&self, operation: PrivateCacheOp) -> bool;
    }

    impl SourceCapabilitiesTestExt for SourceCapabilities {
        fn allows_raw_memory_structural_boundary(&self) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::RawMemoryStructuralBoundary { .. }
                )
            })
        }

        fn allows_raw_address_view_boundary(&self) -> bool {
            self.use_sites_for_tests()
                .any(|site| matches!(site, SourceCapabilityUseSite::RawAddressViewBoundary { .. }))
        }

        fn allows_raw_address_alias_boundary(&self) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::RawAddressAliasBoundary { .. }
                )
            })
        }

        fn allows_owner_token_construct_boundary(&self) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::OwnerTokenConstructBoundary { .. }
                )
            })
        }

        fn allows_raw_memory_operation_boundary(&self, operation: RawMemoryOp) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::RawMemoryOperationBoundary {
                        operation: site_op,
                        ..
                    } if *site_op == operation
                )
            })
        }

        fn allows_raw_body_memory_operation_boundary(&self, operation: RawBodyMemoryOp) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::RawBodyMemoryOperationBoundary {
                        operation: site_op,
                        ..
                    } if *site_op == operation
                )
            })
        }

        fn allows_owner_aggregate_constructor_boundary(&self, name: &str) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::OwnerAggregateConstructorBoundary {
                        name: site_name,
                        ..
                    } if site_name == name
                )
            })
        }

        fn allows_owner_aggregate_field_boundary(&self) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::OwnerAggregateFieldBoundary { .. }
                )
            })
        }

        fn allows_compiler_memory_field_boundary(&self, field: CompilerMemoryField) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::CompilerMemoryFieldBoundary {
                        field: site_field,
                        ..
                    } if *site_field == field
                )
            })
        }

        fn allows_compiler_memory_type_definition(&self, memory_type: CompilerMemoryType) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::CompilerMemoryTypeDefinition {
                        memory_type: site_type,
                        ..
                    } if *site_type == memory_type
                )
            })
        }

        fn allows_collection_slot_lifecycle_boundary(
            &self,
            primitive: CollectionSlotLifecyclePrimitive,
        ) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::CollectionSlotLifecycleBoundary {
                        primitive: site_primitive,
                        ..
                    } if *site_primitive == primitive
                )
            })
        }

        fn allows_collection_slot_borrow_boundary(
            &self,
            primitive: CollectionSlotBorrowPrimitive,
        ) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::CollectionSlotBorrowBoundary {
                        primitive: site_primitive,
                        ..
                    } if *site_primitive == primitive
                )
            })
        }

        fn allows_private_cache_boundary(&self, operation: PrivateCacheOp) -> bool {
            self.use_sites_for_tests().any(|site| {
                matches!(
                    site,
                    SourceCapabilityUseSite::PrivateCacheBoundary {
                        operation: site_operation,
                        region: crate::effects::PrivateEffectRegion::UnsealedIntrinsic,
                        ..
                    } if *site_operation == operation
                )
            })
        }
    }

    fn test_loader() -> Loader {
        Loader::new(PathBuf::from("C:/nepl-test/stdlib"))
    }

    fn real_test_loader() -> Loader {
        Loader::new(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("stdlib"),
        )
    }

    fn path_from_segments(root: &str, segments: &[&str]) -> PathBuf {
        segments
            .iter()
            .fold(PathBuf::from(root), |path, segment| path.join(segment))
    }

    fn load_source_capabilities(loader: &Loader, path: PathBuf, src: &str) -> SourceCapabilities {
        let mut sm = SourceMap::new();
        let mut cache = BTreeMap::new();
        let mut processing = BTreeSet::new();
        let mut imported_once = BTreeSet::new();
        let mut shallow_type_arity_cache = ShallowTypeArityHintCache::new();
        // 検査対象は単独のソース断片である。別ファイルから型の宣言だけを取り込み、
        // 実装の使用箇所や定義元のファイルに由来する権限を混入させない。
        let declarations = r"#no_prelude
pub struct MemPtr<.T>:
    item %.T
pub struct RegionToken<.T>:
    item %.T
pub struct OwnerBox<.T>:
    item %.T
pub struct PtrHolder<.T>:
    item %.T
pub struct Vec<.T>:
    item %.T
pub enum Option<.T>:
    Some %.T
    None
pub enum Result<.T, .E>:
    Ok %.T
    Err %.E
";
        let mut provider = |file: &PathBuf| {
            if file.ends_with("capability_types.nepl") {
                Ok(String::from(declarations))
            } else {
                read_file_to_string(file)
            }
        };
        let _ = loader
            .load_from_contents_with(
                path,
                format!("{src}\n#import \"./capability_types\" as *\n"),
                &mut sm,
                &mut cache,
                &mut processing,
                &mut imported_once,
                &mut shallow_type_arity_cache,
                false,
                &mut provider,
                None,
                None,
                None,
                None,
                None,
            )
            .expect("test source should parse");
        sm.capabilities(FileId(0))
    }

    #[test]
    fn imported_once_uses_canonical_paths() {
        let mut imported_once = BTreeSet::new();
        let direct = PathBuf::from("C:/nepl-test/stdlib/alloc/io/bytebuf.nepl");
        let via_parent = PathBuf::from("C:/nepl-test/nepl-core/../stdlib/alloc/io/bytebuf.nepl");

        assert!(import_not_seen(&mut imported_once, &via_parent));
        assert!(
            !import_not_seen(&mut imported_once, &direct),
            "same import reached through a lexical parent path must not be loaded twice"
        );
    }

    #[test]
    fn shallow_arity_path_reuses_known_canonical_key_and_resolves_aliases() {
        let direct = canonicalize_path(&PathBuf::from(
            "C:/nepl-test/stdlib/alloc/io/bytebuf.nepl",
        ));
        let via_parent = PathBuf::from(
            "C:/nepl-test/stdlib/alloc/collections/../io/bytebuf.nepl",
        );
        let mut cache = ShallowTypeArityHintCache::default();
        cache.insert(
            direct.clone(),
            ShallowTypeArityHintCacheEntry {
                surface: SharedAritySurface::new(CachedAritySurface {
                    local_type_arity_hints: Vec::new(),
                    edges: Vec::new(),
                    default_prelude_path: direct.clone(),
                    no_prelude: true,
                    implicit_default_prelude: false,
                }),
                complete_hints: None,
                merged_declarations: None,
            },
        );

        assert_eq!(
            canonicalize_shallow_type_arity_path(&direct, &cache),
            direct
        );
        assert_eq!(
            canonicalize_shallow_type_arity_path(&via_parent, &cache),
            direct
        );
    }

    #[test]
    fn shallow_arity_surface_keeps_first_source_snapshot() {
        let loader = test_loader();
        let path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let mut cache = ShallowTypeArityHintCache::default();

        let first = loader.shallow_type_arity_surface(
            &path,
            FileId(0),
            &LoaderSource::new("#no_prelude\n#import \"a\" as *\n"),
            &mut cache,
            None,
        );
        let second = loader.shallow_type_arity_surface(
            &path,
            FileId(0),
            &LoaderSource::new("#no_prelude\n#import \"b\" as *\n"),
            &mut cache,
            None,
        );

        #[cfg(target_has_atomic = "ptr")]
        assert!(SharedAritySurface::ptr_eq(&first, &second));
        assert_eq!(first.preload_paths(true), second.preload_paths(true));
        assert!(second
            .preload_paths(true)
            .iter()
            .any(|dependency| dependency.ends_with("a.nepl")));
        assert!(!second
            .preload_paths(true)
            .iter()
            .any(|dependency| dependency.ends_with("b.nepl")));
    }

    #[test]
    fn inline_contents_returns_the_entry_without_retaining_its_tree() {
        let loader = test_loader();
        let mut sm = SourceMap::new();
        let mut cache = BTreeMap::new();
        let module = loader
            .load_from_contents(
                PathBuf::from("C:/nepl-test/user/main.nepl"),
                String::from("#no_prelude\nfn main %fn void i32 \\void:\n    42\n"),
                &mut sm,
                &mut cache,
                &mut BTreeSet::new(),
                &mut BTreeSet::new(),
                &mut ShallowTypeArityHintCache::new(),
                true,
            )
            .expect("the inline entry should load without dependencies");
        assert!(cache.is_empty());
        assert!(module
            .root
            .items
            .iter()
            .any(|stmt| matches!(stmt, Stmt::FnDef(def) if def.name.name == "main")));
    }

    #[test]
    fn dependency_merge_reuses_the_first_block_and_preserves_declaration_order() {
        let loader = test_loader();
        let first = loader
            .parse_module_with_type_arity_hints(
                FileId(1),
                "#entry first\n#target core\n#no_prelude\nfn first %fn void i32 \\void:\n    1\n",
                Vec::new(),
            )
            .unwrap();
        let second = loader
            .parse_module_with_type_arity_hints(
                FileId(2),
                "#entry second\n#target core\n#no_prelude\nfn second %fn void i32 \\void:\n    2\n",
                Vec::new(),
            )
            .unwrap();
        let mut directives = Vec::new();
        let mut items = Vec::new();
        let first_items = first.root.items.as_ptr();
        append_loaded_module_contents(&mut directives, &mut items, first);
        assert_eq!(items.as_ptr(), first_items);
        append_loaded_module_contents(&mut directives, &mut items, second);

        assert!(!directives.iter().any(is_file_scoped_directive));
        assert!(!items.iter().any(is_file_scoped_directive_stmt));
        let files = directives
            .iter()
            .filter_map(|d| match d {
                Directive::NoPrelude { span } => Some(span.file_id),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(files, [FileId(1), FileId(2)]);
        let functions = items
            .iter()
            .filter_map(|item| match item {
                Stmt::FnDef(f) => Some((f.name.name.as_str(), f.name.span.file_id)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(functions, [("first", FileId(1)), ("second", FileId(2))]);
    }

    #[test]
    fn completed_module_cache_retains_includes_but_not_import_chains() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let a_path = canonicalize_path(&stdlib_path(&stdlib_root, &["a.nepl"]));
        let b_path = canonicalize_path(&stdlib_path(&stdlib_root, &["b.nepl"]));
        let included_path = canonicalize_path(&stdlib_path(&stdlib_root, &["included.nepl"]));
        let mut sources = BTreeMap::new();
        sources.insert(
            a_path.clone(),
            String::from("#import \"b\" as *\npub fn a %fn void i32 \\void:\n    b\n"),
        );
        sources.insert(
            b_path.clone(),
            String::from("pub fn b %fn void i32 \\void:\n    1\n"),
        );
        sources.insert(
            included_path.clone(),
            String::from("fn included %fn void i32 \\void:\n    2\n"),
        );
        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let loader = Loader::new(stdlib_root);
        let mut sm = SourceMap::new();
        let mut cache = BTreeMap::new();
        let mut processing = BTreeSet::new();
        let mut imported_once = BTreeSet::new();
        let mut shallow_type_arity_cache = ShallowTypeArityHintCache::new();

        let loaded = loader
            .load_from_contents_with(
                entry_path,
                String::from(
                    "#no_prelude\n#import \"a\" as *\n#include \"a\"\n#include \"a\"\n#include \"included\"\nfn main %fn void i32 \\void:\n    a\n",
                ),
                &mut sm,
                &mut cache,
                &mut processing,
                &mut imported_once,
                &mut shallow_type_arity_cache,
                true,
                &mut provider,
                None,
                None,
                None,
                None,
                None,
            )
            .expect("mixed import/include graph should load");

        assert!(imported_once.contains(&a_path));
        assert!(imported_once.contains(&b_path));
        assert!(!cache.contains_key(&a_path));
        assert!(!cache.contains_key(&b_path));
        assert!(cache.contains_key(&included_path));
        assert_eq!(cache.len(), 1, "only the included file is reusable");
        let a_count = loaded
            .root
            .items
            .iter()
            .filter(|item| matches!(item, Stmt::FnDef(def) if def.name.name == "a"))
            .count();
        let b_count = loaded
            .root
            .items
            .iter()
            .filter(|item| matches!(item, Stmt::FnDef(def) if def.name.name == "b"))
            .count();
        assert_eq!(a_count, 3, "import and both includes must expand a");
        assert_eq!(b_count, 1, "a's dependency must remain import-once");
    }

    #[test]
    fn resolve_path_returns_canonical_loader_key() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let base = path_from_segments(
            "C:/nepl-test/stdlib/alloc/collections/vec",
            &["storage", "view.nepl"],
        );

        assert_eq!(
            loader.resolve_path(&base, "../types"),
            canonicalize_path(&stdlib_path(
                &stdlib_root,
                &["alloc", "collections", "vec", "types.nepl"],
            )),
            "relative imports must enter loader surfaces as canonical cache keys",
        );
        assert_eq!(
            loader.resolve_path(&base, "core/result"),
            canonicalize_path(&stdlib_path(&stdlib_root, &["core", "result.nepl"])),
            "stdlib imports must use the same canonical root as cache and import-once checks",
        );
    }

    #[test]
    fn arity_preload_does_not_cache_merged_diamond_import_modules() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let a_path = canonicalize_path(&stdlib_path(&stdlib_root, &["a.nepl"]));
        let b_path = canonicalize_path(&stdlib_path(&stdlib_root, &["b.nepl"]));
        let c_path = canonicalize_path(&stdlib_path(&stdlib_root, &["c.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"a\" as *\n#import \"b\" as *\nfn main %fn void i32 \\void:\n    0\n",
        );
        let mut sources = BTreeMap::new();
        sources.insert(
            a_path,
            String::from("#import \"c\" as *\npub fn a_value %fn void i32 \\void:\n    1\n"),
        );
        sources.insert(
            b_path,
            String::from("#import \"c\" as *\npub fn b_value %fn void i32 \\void:\n    2\n"),
        );
        sources.insert(
            c_path,
            String::from("pub struct Shared<.T>:\n    value %.T\n"),
        );

        let mut loader = Loader::new(stdlib_root);
        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let loaded = loader
            .load_inline_with_provider(entry_path, entry_source, &mut provider)
            .expect("diamond import graph should load through shallow arity preload");
        let shared_count = loaded
            .module
            .root
            .items
            .iter()
            .filter(|stmt| matches!(stmt, Stmt::StructDef(def) if def.name.name == "Shared"))
            .count();

        assert_eq!(
            shared_count, 1,
            "type-arity preload must not cache context-dependent merged modules before the real import-once pass",
        );
    }

    #[test]
    fn test_mode_origin_follows_opt_in_imports_and_include_closure_only() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let a_path = canonicalize_path(&stdlib_path(&stdlib_root, &["a.nepl"]));
        let c_path = canonicalize_path(&stdlib_path(&stdlib_root, &["c.nepl"]));
        let d_path = canonicalize_path(&stdlib_path(&stdlib_root, &["d.nepl"]));
        let e_path = canonicalize_path(&stdlib_path(&stdlib_root, &["e.nepl"]));
        let f_path = canonicalize_path(&stdlib_path(&stdlib_root, &["f.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#test\nfn root_test %fn void i32 \\void:\n    0\n#import \"a\" as * with tests\n#import \"c\" as *\nfn main %fn void i32 \\void:\n    0\n",
        );
        let mut sources = BTreeMap::new();
        sources.insert(a_path, String::from("#import \"c\" as *\n#import \"d\" as * with tests\n#include \"e\"\n#test\npub fn a_test %fn void i32 \\void:\n    1\n"));
        sources.insert(
            c_path,
            String::from("#test\npub fn c_test %fn void i32 \\void:\n    2\n"),
        );
        sources.insert(d_path, String::from("#import \"a\" as * with tests\n#include \"f\"\n#test\npub fn d_test %fn void i32 \\void:\n    3\n"));
        sources.insert(
            e_path,
            String::from("#test\npub fn e_test %fn void i32 \\void:\n    4\n"),
        );
        sources.insert(
            f_path,
            String::from("#test\npub fn f_test %fn void i32 \\void:\n    5\n"),
        );
        let mut loader = Loader::new(stdlib_root);
        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let loaded = loader
            .load_inline_with_provider(entry_path, entry_source, &mut provider)
            .expect("test origin graph should load");
        let active = loaded
            .module
            .root
            .items
            .iter()
            .filter(|item| matches!(item, Stmt::Directive(Directive::Test { .. })))
            .count();
        let dependency = loaded
            .module
            .root
            .items
            .iter()
            .filter(|item| matches!(item, Stmt::Directive(Directive::DependencyTest { .. })))
            .count();
        assert_eq!(
            active, 5,
            "root, opted-in a/d, and their include closure stay eligible"
        );
        assert_eq!(
            dependency, 1,
            "ordinary direct and transitive import c stays inactive"
        );
        let active_names = crate::target_precheck::active_stmt_indices_with_test_mode(
            &loaded.module.root,
            crate::CompileTarget::Wasm,
            crate::BuildProfile::Debug,
            true,
        )
        .into_iter()
        .filter_map(|index| match &loaded.module.root.items[index] {
            Stmt::FnDef(def) => Some(def.name.name.as_str()),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
        assert!(active_names.contains("root_test"));
        assert!(active_names.contains("a_test"));
        assert!(active_names.contains("d_test"));
        assert!(active_names.contains("e_test"));
        assert!(active_names.contains("f_test"));
        assert!(!active_names.contains("c_test"));
        assert!(active_names.contains("main"));
    }

    #[test]
    fn dependency_load_localizes_test_origin_in_cold_and_warm_sessions() {
        let dependency_path = canonicalize_path(&PathBuf::from("C:/nepl-test/stdlib/a.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let b_path = canonicalize_path(&stdlib_path(&stdlib_root, &["b.nepl"]));
        let c_path = canonicalize_path(&stdlib_path(&stdlib_root, &["c.nepl"]));
        let dependency_source = String::from(
            "#import \"b\" as *\n#import \"c\" as * with tests\n#test\npub fn a_test %fn void i32 \\void:\n    1\n",
        );
        let mut sources = BTreeMap::new();
        sources.insert(
            b_path,
            String::from("#test\npub fn b_test %fn void i32 \\void:\n    2\n"),
        );
        sources.insert(
            c_path,
            String::from("#test\npub fn c_test %fn void i32 \\void:\n    3\n"),
        );
        let mut session_cache = LoaderSessionCache::new("test-stdlib");
        let mut loader = Loader::new(stdlib_root);
        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };

        for _ in 0..2 {
            let loaded = loader
                .load_dependency_inline_with_provider_and_cache(
                    dependency_path.clone(),
                    dependency_source.clone(),
                    &mut provider,
                    Some(&mut session_cache),
                )
                .expect("dependency test origin should localize");
            let active_names = crate::target_precheck::active_stmt_indices_with_test_mode(
                &loaded.module.root,
                crate::CompileTarget::Wasm,
                crate::BuildProfile::Debug,
                true,
            )
            .into_iter()
            .filter_map(|index| match &loaded.module.root.items[index] {
                Stmt::FnDef(def) => Some(def.name.name.as_str()),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
            assert!(active_names.contains("a_test"));
            assert!(active_names.contains("c_test"));
            assert!(!active_names.contains("b_test"));
        }
    }

    #[test]
    fn provider_session_cache_reuses_stdlib_parsed_modules_with_fresh_file_ids() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    foo unit\n",
        );
        let foo_source = String::from("pub fn foo %fn void i32 \\void:\n    1\n");
        let mut sources = BTreeMap::new();
        sources.insert(foo_path, foo_source);
        let mut session_cache = LoaderSessionCache::new("test-stdlib");

        for _ in 0..2 {
            let mut loader = Loader::new(stdlib_root.clone());
            let mut provider = |path: &PathBuf| {
                sources
                    .get(path)
                    .cloned()
                    .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
            };
            let loaded = loader
                .load_inline_with_provider_and_cache(
                    entry_path.clone(),
                    entry_source.clone(),
                    &mut provider,
                    &mut session_cache,
                )
                .expect("provider-backed load should parse");
            let foo_file_id = loaded
                .source_map
                .iter_paths()
                .find_map(|(file_id, path)| {
                    (path.to_string_lossy().ends_with("/foo.nepl")
                        || path.to_string_lossy().ends_with("\\foo.nepl"))
                    .then_some(file_id)
                })
                .expect("imported stdlib file should be present in the fresh source map");
            let foo_def = loaded
                .module
                .root
                .items
                .iter()
                .find_map(|stmt| match stmt {
                    Stmt::FnDef(def) if def.name.name == "foo" => Some(def),
                    _ => None,
                })
                .expect("imported stdlib function should be merged into the loaded module");
            assert_eq!(
                foo_def.name.span.file_id, foo_file_id,
                "cached stdlib AST spans must be projected to the current SourceMap file id",
            );
        }

        let stats = session_cache.stats();
        assert!(
            stats.parsed_module_stores >= 1,
            "the first stdlib load should populate the parsed-module cache",
        );
        assert!(
            stats.parsed_module_hits >= 1,
            "the second stdlib load should reuse the parsed-module cache",
        );
    }

    #[test]
    fn neplmeta_edge_probe_uses_target_source_policy_boundary() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    foo unit\n",
        );
        let foo_source = String::from("pub fn foo %fn void i32 \\void:\n    1\n");
        let mut sources = BTreeMap::new();
        sources.insert(foo_path.clone(), foo_source.clone());
        let mut session_cache = LoaderSessionCache::new("test-stdlib");
        let mut loader = Loader::new(stdlib_root);
        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };

        let loaded = loader
            .load_inline_with_provider_and_cache_collecting_nepl_meta_edge_probes(
                entry_path,
                entry_source.clone(),
                &mut provider,
                &mut session_cache,
            )
            .expect("provider-backed load should collect stdlib edge probes");
        let probe = loaded
            .nepl_meta_edge_probes
            .iter()
            .find(|probe| probe.target_module_path.ends_with("foo.nepl"))
            .expect("imported stdlib module should produce one edge probe");
        let (foo_file_id, foo_source_path) = loaded
            .source_map
            .iter_paths()
            .find(|(_, path)| path.as_str() == path_to_source_label(&foo_path))
            .expect("imported stdlib source should be present in the load source map");
        let foo_policy_hash = loaded
            .source_map
            .source_capability_policy_hash_for_file(foo_file_id)
            .expect("loaded stdlib source must have a capability policy hash");
        let expected_target_policy_set_hash =
            crate::compiler::resource_summary_source_capability_policy_set_hash_for_single_file(
                foo_source_path.as_str(),
                foo_policy_hash,
            );
        let root_compile_policy_set_hash =
            crate::compiler::resource_summary_source_capability_policy_set_hash(Some(
                &loaded.source_map,
            ))
            .expect("root compile source map must have a capability policy hash");

        assert_eq!(
            probe.target_source_key_hash,
            nepl_meta_source_key_hash_for_source(foo_source.as_str()),
            "edge probe source key must be computed from the target module source",
        );
        assert_eq!(
            probe.target_source_capability_policy_set_hash,
            Some(expected_target_policy_set_hash),
            "edge probe must use the target module policy boundary, not the root compile map",
        );
        assert_ne!(
            probe.target_source_capability_policy_set_hash,
            Some(root_compile_policy_set_hash),
            "root source-map scoped policy hash would make dependency artifacts root-dependent",
        );
    }

    #[test]
    fn neplmeta_edge_materializer_skips_dependency_body_merge() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    1\n",
        );
        let foo_source = String::from("pub fn foo %fn void i32 \\void:\n    1\n");
        let mut sources = BTreeMap::new();
        sources.insert(foo_path.clone(), foo_source);
        let mut session_cache = LoaderSessionCache::new("test-stdlib");
        let mut loader = Loader::new(stdlib_root);
        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let mut projected_edges = 0usize;
        let mut edge_materializer = |probe: &NeplMetaDependencyEdgePreTypecheckProbe| {
            assert!(
                probe.target_module_path.ends_with("foo.nepl"),
                "the test import should be the only materialized edge"
            );
            projected_edges += 1;
            Some(crate::typecheck::TypedPublicSurfaceTable::default())
        };

        let loaded = loader
            .load_inline_with_provider_and_cache_materializing_nepl_meta_edge_probes(
                entry_path,
                entry_source.clone(),
                &mut provider,
                &mut session_cache,
                &mut edge_materializer,
            )
            .expect("provider-backed load should accept materialized stdlib edge");

        assert_eq!(
            projected_edges, 1,
            "the loader should ask the host materializer for the import edge"
        );
        assert_eq!(
            loaded.materialized_public_surfaces.len(),
            1,
            "successful projection should become one typecheck materialized input"
        );
        assert!(
            loaded
                .source_map
                .iter_paths()
                .any(|(_, path)| path.as_str() == path_to_source_label(&foo_path)),
            "body skip must still reserve the dependency file in the current SourceMap"
        );
        assert!(
            !loaded
                .module
                .root
                .items
                .iter()
                .any(|stmt| { matches!(stmt, Stmt::FnDef(def) if def.name.name == "foo") }),
            "materialized dependency body must not be merged into the root AST"
        );
    }

    #[test]
    fn neplmeta_edge_materializer_keeps_opted_in_test_body_in_source() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let bar_path = canonicalize_path(&stdlib_path(&stdlib_root, &["bar.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"bar\" as *\n#import \"foo\" as *\n#import \"foo\" as * with tests\nfn main %fn void i32 \\void:\n    1\n",
        );
        let foo_source = String::from(
            "#import \"bar\" as *\npub fn foo %fn void i32 \\void:\n    bar\n#test\npub fn foo_test %fn void i32 \\void:\n    bar\n",
        );
        let mut sources = BTreeMap::new();
        sources.insert(foo_path, foo_source);
        sources.insert(
            bar_path,
            String::from("pub fn bar %fn void i32 \\void:\n    2\n"),
        );
        let mut session_cache = LoaderSessionCache::new("test-stdlib");
        let mut loader = Loader::new(stdlib_root);
        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let mut projected_edges = 0usize;
        let mut edge_materializer = |_probe: &NeplMetaDependencyEdgePreTypecheckProbe| {
            projected_edges += 1;
            Some(crate::typecheck::TypedPublicSurfaceTable::default())
        };

        let loaded = loader
            .load_inline_with_provider_and_cache_materializing_nepl_meta_edge_probes(
                entry_path,
                entry_source.clone(),
                &mut provider,
                &mut session_cache,
                &mut edge_materializer,
            )
            .expect("opted-in test dependency should load from source");

        assert_eq!(loaded.materialized_public_surfaces.len(), 0);
        assert!(loaded
            .module
            .root
            .items
            .iter()
            .any(|stmt| { matches!(stmt, Stmt::FnDef(def) if def.name.name == "foo_test") }));
        assert!(loaded
            .module
            .root
            .items
            .iter()
            .any(|stmt| { matches!(stmt, Stmt::FnDef(def) if def.name.name == "bar") }));
        assert!(loaded
            .module
            .root
            .items
            .iter()
            .any(|stmt| { matches!(stmt, Stmt::Directive(Directive::Test { .. })) }));
        let checked = crate::typecheck::typecheck_with_materialized_public_surfaces_and_test_mode(
            &loaded.module,
            crate::compiler::CompileTarget::Wasm,
            crate::compiler::BuildProfile::Debug,
            true,
            Some(&loaded.source_map),
            &loaded.materialized_public_surfaces,
        );
        assert!(
            checked.diagnostics.is_empty(),
            "cold promoted dependency diagnostics: {:?}",
            checked.diagnostics
        );

        let loaded_warm = loader
            .load_inline_with_provider_and_cache_materializing_nepl_meta_edge_probes(
                canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl")),
                entry_source,
                &mut provider,
                &mut session_cache,
                &mut edge_materializer,
            )
            .expect("warm opted-in test dependency should still load from source");
        assert_eq!(
            projected_edges, 4,
            "ordinary edges may materialize, while later with-tests edges must restore cached source bodies in cold and warm loads"
        );
        assert_eq!(loaded_warm.materialized_public_surfaces.len(), 0);
        assert!(loaded_warm
            .module
            .root
            .items
            .iter()
            .any(|stmt| { matches!(stmt, Stmt::FnDef(def) if def.name.name == "foo_test") }));
        assert!(loaded_warm
            .module
            .root
            .items
            .iter()
            .any(|stmt| { matches!(stmt, Stmt::FnDef(def) if def.name.name == "bar") }));
        assert!(loaded_warm
            .module
            .root
            .items
            .iter()
            .any(|stmt| { matches!(stmt, Stmt::Directive(Directive::Test { .. })) }));
        let checked_warm =
            crate::typecheck::typecheck_with_materialized_public_surfaces_and_test_mode(
                &loaded_warm.module,
                crate::compiler::CompileTarget::Wasm,
                crate::compiler::BuildProfile::Debug,
                true,
                Some(&loaded_warm.source_map),
                &loaded_warm.materialized_public_surfaces,
            );
        assert!(
            checked_warm.diagnostics.is_empty(),
            "warm promoted dependency diagnostics: {:?}",
            checked_warm.diagnostics
        );
    }

    #[test]
    fn neplmeta_parent_materialized_edge_discards_staged_child_surfaces() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let bar_path = canonicalize_path(&stdlib_path(&stdlib_root, &["bar.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    1\n",
        );
        let mut sources = BTreeMap::new();
        sources.insert(
            foo_path.clone(),
            String::from("#import \"bar\" as *\npub fn foo %fn void i32 \\void:\n    bar unit\n"),
        );
        sources.insert(
            bar_path.clone(),
            String::from("pub fn bar %fn void i32 \\void:\n    1\n"),
        );
        let mut session_cache = LoaderSessionCache::new("test-stdlib");
        let mut loader = Loader::new(stdlib_root);
        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let mut projected_edges = Vec::new();
        let mut edge_materializer = |probe: &NeplMetaDependencyEdgePreTypecheckProbe| {
            projected_edges.push(probe.target_module_path.clone());
            Some(crate::typecheck::TypedPublicSurfaceTable::default())
        };

        let loaded = loader
            .load_inline_with_provider_and_cache_materializing_nepl_meta_edge_probes(
                entry_path,
                entry_source,
                &mut provider,
                &mut session_cache,
                &mut edge_materializer,
            )
            .expect("provider-backed load should accept materialized parent edge");

        assert!(
            projected_edges
                .iter()
                .any(|path| path.ends_with("bar.nepl")),
            "child edge should be explored before the parent projection is decided"
        );
        assert!(
            projected_edges
                .iter()
                .any(|path| path.ends_with("foo.nepl")),
            "parent edge should also be projected"
        );
        assert_eq!(
            loaded.materialized_public_surfaces.len(),
            1,
            "parent projection should discard child surfaces staged inside the skipped body"
        );
        assert_eq!(
            loaded.nepl_meta_edge_probes.len(),
            1,
            "only the actually skipped parent edge should be committed for root artifact work"
        );
        assert!(
            loaded
                .materialized_public_surfaces
                .iter()
                .all(|surface| surface.module_path.ends_with("foo.nepl")),
            "root compile should see the parent surface, not the parent's private child surface"
        );
        assert!(
            !loaded.module.root.items.iter().any(|stmt| {
                matches!(stmt, Stmt::FnDef(def) if def.name.name == "foo" || def.name.name == "bar")
            }),
            "source body of the materialized parent edge must not be merged"
        );
    }

    #[test]
    fn neplmeta_parent_source_fallback_commits_staged_child_surfaces() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let bar_path = canonicalize_path(&stdlib_path(&stdlib_root, &["bar.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    foo unit\n",
        );
        let mut sources = BTreeMap::new();
        sources.insert(
            foo_path.clone(),
            String::from("#import \"bar\" as *\npub fn foo %fn void i32 \\void:\n    bar unit\n"),
        );
        sources.insert(
            bar_path.clone(),
            String::from("pub fn bar %fn void i32 \\void:\n    1\n"),
        );
        let mut session_cache = LoaderSessionCache::new("test-stdlib");
        let mut loader = Loader::new(stdlib_root);
        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let mut edge_materializer = |probe: &NeplMetaDependencyEdgePreTypecheckProbe| {
            if probe.target_module_path.ends_with("bar.nepl") {
                Some(crate::typecheck::TypedPublicSurfaceTable::default())
            } else {
                None
            }
        };

        let loaded = loader
            .load_inline_with_provider_and_cache_materializing_nepl_meta_edge_probes(
                entry_path,
                entry_source,
                &mut provider,
                &mut session_cache,
                &mut edge_materializer,
            )
            .expect("provider-backed load should accept source fallback parent edge");

        assert_eq!(
            loaded.materialized_public_surfaces.len(),
            1,
            "parent source fallback should commit the child surface used by the source body"
        );
        assert!(
            loaded
                .materialized_public_surfaces
                .iter()
                .all(|surface| surface.module_path.ends_with("bar.nepl")),
            "only the materialized child edge should be committed"
        );
        assert!(
            loaded
                .module
                .root
                .items
                .iter()
                .any(|stmt| matches!(stmt, Stmt::FnDef(def) if def.name.name == "foo")),
            "source fallback parent body should still be merged"
        );
        assert!(
            !loaded
                .module
                .root
                .items
                .iter()
                .any(|stmt| matches!(stmt, Stmt::FnDef(def) if def.name.name == "bar")),
            "materialized child body should stay skipped"
        );
    }

    #[test]
    fn provider_session_cache_misses_when_stdlib_source_hash_changes() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    foo unit\n",
        );
        let mut sources = BTreeMap::new();
        sources.insert(
            foo_path.clone(),
            String::from("pub fn foo %fn void i32 \\void:\n    1\n"),
        );
        let mut session_cache = LoaderSessionCache::new("test-stdlib");

        for body_value in ["1", "2"] {
            sources.insert(
                foo_path.clone(),
                format!("pub fn foo %fn void i32 \\void:\n    {body_value}\n"),
            );
            let mut loader = Loader::new(stdlib_root.clone());
            let mut provider = |path: &PathBuf| {
                sources
                    .get(path)
                    .cloned()
                    .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
            };
            loader
                .load_inline_with_provider_and_cache(
                    entry_path.clone(),
                    entry_source.clone(),
                    &mut provider,
                    &mut session_cache,
                )
                .expect("provider-backed load should parse");
        }

        let stats = session_cache.stats();
        assert_eq!(
            stats.parsed_module_misses, 2,
            "each distinct stdlib source hash should create a separate parsed-module key",
        );
        assert_eq!(
            stats.parsed_module_stores, 2,
            "both source versions should be stored independently",
        );
        assert!(
            stats.parsed_module_hits <= stats.parsed_module_stores,
            "same-run probe reuse may hit an already stored key, but changed source text must still create distinct stored entries",
        );
    }

    #[test]
    fn merged_type_arity_changes_invalidate_sibling_parse_cache() {
        let entry = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let root = PathBuf::from("C:/nepl-test/stdlib");
        let mut sources = BTreeMap::new();
        let key = |name| canonicalize_path(&stdlib_path(&root, &[name]));
        sources.insert(
            key("facade.nepl"),
            String::from("#import \"ops\" as @merge\n#import \"types\" as @merge\n"),
        );
        sources.insert(
            key("ops.nepl"),
            String::from("pub fn read %fn &Pair Item i32 fn i32 i32 \\item\\y: y\n"),
        );
        let mut session = LoaderSessionCache::new("merge-types");
        let mut previous_misses = 0;
        let mut aggregate = LoaderSessionCache::new("merge-aggregate");
        let mut hashes = Vec::new();
        for (source, misses) in [
            (
                "struct Pair<.T>:\n    a %.T\nstruct Item<.T>:\n    b %.T\n",
                3,
            ),
            (
                "struct Pair<.T,.U>:\n    a %.T\n    b %.U\nstruct Item:\n    b %i32\n",
                3,
            ),
            (
                "struct Pair<.T,.U>:\n    a %.T\n    b %.U\nstruct Item:\n    b %i32\n",
                0,
            ),
        ] {
            sources.insert(key("types.nepl"), String::from(source));
            let mut provider = |path: &PathBuf| {
                sources
                    .get(path)
                    .cloned()
                    .ok_or_else(|| LoaderError::Io(format!("{path:?}")))
            };
            Loader::new(root.clone())
                .load_inline_with_provider_and_cache(
                    entry.clone(),
                    String::from("#no_prelude\n#import \"facade\" as *\n"),
                    &mut provider,
                    &mut session,
                )
                .unwrap();
            let current = session.stats().parsed_module_misses;
            assert_eq!(current - previous_misses, misses);
            previous_misses = current;
            let hash = Loader::new(root.clone())
                .dependency_aggregate_public_surface_hash_for_path_with_cache(
                    key("facade.nepl"),
                    &mut provider,
                    &mut aggregate,
                )
                .unwrap();
            hashes.push(hash);
        }
        assert_ne!(hashes[0], hashes[1]);
        assert_eq!(hashes[1], hashes[2]);
        assert_eq!(aggregate.stats().parsed_module_misses, 6);
    }

    #[test]
    fn provider_session_cache_misses_when_imported_type_arity_hints_change() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let defs_path = canonicalize_path(&stdlib_path(&stdlib_root, &["defs.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    foo unit\n",
        );
        let foo_source =
            String::from("#import \"defs\" as *\npub fn foo %fn void i32 \\void:\n    1\n");
        let mut sources = BTreeMap::new();
        sources.insert(foo_path.clone(), foo_source);
        sources.insert(defs_path.clone(), String::new());
        let mut session_cache = LoaderSessionCache::new("test-stdlib");

        for defs_source in [
            "pub struct Box<.T>:\n    value %.T\n",
            "pub struct Box<.T,.U>:\n    first %.T\n    second %.U\n",
        ] {
            sources.insert(defs_path.clone(), String::from(defs_source));
            let mut loader = Loader::new(stdlib_root.clone());
            let mut provider = |path: &PathBuf| {
                sources
                    .get(path)
                    .cloned()
                    .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
            };
            loader
                .load_inline_with_provider_and_cache(
                    entry_path.clone(),
                    entry_source.clone(),
                    &mut provider,
                    &mut session_cache,
                )
                .expect("provider-backed load should parse");
        }

        let stats = session_cache.stats();
        assert_eq!(
            stats.parsed_module_misses, 4,
            "both defs.nepl and foo.nepl should miss again when the imported public type arity changes",
        );
        assert_eq!(
            stats.parsed_module_stores, 4,
            "cache entries should be separated by imported type arity hint hash as well as source hash",
        );
        assert!(
            stats.parsed_module_hits <= stats.parsed_module_stores,
            "same-run dependency probe reuse may hit an already stored key, but imported arity changes must still create distinct stored entries",
        );
    }

    #[test]
    fn provider_session_cache_reuses_source_arity_surfaces() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let loader = Loader::new(stdlib_root.clone());
        let foo_source = "#import \"defs\" as *\n";
        let mut session_cache = LoaderSessionCache::new("test-stdlib");

        for _ in 0..2 {
            let paths = loader.type_arity_preload_paths_with_cache(
                &foo_path,
                FileId(0),
                foo_source,
                false,
                Some(&mut session_cache),
            );
            assert_eq!(
                paths,
                vec![canonicalize_path(&stdlib_path(
                    &stdlib_root,
                    &["defs.nepl"]
                ))],
                "arity preload must keep using the same directive semantics on cache hit",
            );
        }

        let stats = session_cache.stats();
        assert_eq!(
            stats.arity_surface_stores, 1,
            "the first source scan should store one arity surface artifact",
        );
        assert_eq!(
            stats.arity_surface_hits, 1,
            "the second source scan should reuse the path/source-hash keyed arity surface",
        );
    }

    #[test]
    fn shared_arity_surface_keeps_the_alias_of_each_source_revision() {
        let loader = test_loader();
        let path = canonicalize_path(&loader.stdlib_root.join("facade.nepl"));
        let mut session = LoaderSessionCache::new("test-stdlib");
        let mut read = |file_id, text: &str| {
            loader.source_arity_surface(
                &path,
                FileId(file_id),
                &LoaderSource::new(text),
                Some(&mut session),
            )
        };
        let first = read(1, "#import pub \"defs\" as { Item as One }\n");
        let same = read(7, "#import pub \"defs\" as { Item as One }\n");
        let changed = read(1, "#import pub \"defs\" as { Item as Two }\n");
        assert_eq!(first, same);
        #[cfg(target_has_atomic = "ptr")]
        assert!(SharedAritySurface::ptr_eq(&first, &same));
        assert_ne!(first, changed);
        for (surface, expected) in [(&first, "One"), (&changed, "Two")] {
            let aliases = imported_type_aliases(&surface.edges, true);
            assert_eq!(aliases.len(), 1);
            assert_eq!(aliases.values().next().unwrap().as_slice(), &[("Item", expected)]);
        }
        assert_eq!(session.stats().arity_surface_hits, 1);
        assert_eq!(session.stats().arity_surface_stores, 2);
    }

    #[test]
    fn provider_session_cache_does_not_store_user_source_arity_surfaces() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let entry_source = "#no_prelude\n#import \"foo\" as *\n";
        let mut session_cache = LoaderSessionCache::new("test-stdlib");

        for _ in 0..2 {
            let paths = loader.type_arity_preload_paths_with_cache(
                &entry_path,
                FileId(0),
                entry_source,
                true,
                Some(&mut session_cache),
            );
            assert_eq!(
                paths,
                vec![canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]))],
                "user source scans should still resolve stdlib import roots for prewarm",
            );
        }

        let stats = session_cache.stats();
        assert_eq!(
            stats.arity_surface_stores, 0,
            "long-lived LoaderSessionCache must not retain user-source arity surfaces",
        );
        assert_eq!(
            stats.arity_surface_hits, 0,
            "user source arity scans should be recomputed instead of becoming session hits",
        );
        assert_eq!(
            stats.arity_surface_bypasses, 2,
            "bypass stats should make the stdlib-only cache boundary observable",
        );
    }

    #[test]
    fn source_import_surface_preserves_clause_visibility_and_order() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let path = canonicalize_path(&stdlib_path(&stdlib_root, &["facade.nepl"]));
        let source = [
            "#prelude std/prelude_base",
            "#import pub \"types\" as { Box as PublicBox, Result::* } with tests",
            "#include \"included\"",
            "",
        ]
        .join("\n");

        let surface = loader.compute_source_arity_surface(&path, FileId(0), &LoaderSource::new(&source));
        assert_eq!(
            surface.preload_paths(false),
            vec![
                canonicalize_path(&stdlib_path(&stdlib_root, &["std", "prelude_base.nepl"],)),
                canonicalize_path(&stdlib_path(&stdlib_root, &["types.nepl"])),
                canonicalize_path(&stdlib_path(&stdlib_root, &["included.nepl"])),
            ],
            "preload paths should be derived from source-order import edges",
        );
        assert_eq!(
            surface.exported_type_arity_paths(),
            vec![
                canonicalize_path(&stdlib_path(&stdlib_root, &["types.nepl"])),
                canonicalize_path(&stdlib_path(&stdlib_root, &["included.nepl"])),
            ],
            "public re-export recovery should use the same import surface edges",
        );

        let import_edge = surface
            .edges
            .iter()
            .find(|edge| edge.kind == SourceImportEdgeKind::Import)
            .expect("test source should contain one import edge");
        assert_eq!(import_edge.visibility, Visibility::Pub);
        assert!(import_edge.test_dependency);
        assert_eq!(import_edge.source_order, 1);
        assert!(
            matches!(import_edge.import_clause, Some(ImportClause::Selective(_))),
            "logical import graph groundwork must preserve import clauses instead of reducing them to path-only edges",
        );

        let module_surface = surface.to_nepl_meta_module_surface(&path);
        assert_eq!(module_surface.dependency_edges.len(), 3);
        assert_eq!(
            module_surface.canonical_module_path,
            canonical_path_string(&path)
        );
        assert_eq!(
            module_surface.default_prelude_path,
            canonical_path_string(&stdlib_path(&stdlib_root, &["std", "prelude_base.nepl"]))
        );
        let meta_import = module_surface
            .dependency_edges
            .iter()
            .find(|edge| edge.kind == NeplMetaModuleDependencyKind::Import)
            .expect("module surface should retain the import edge");
        assert_eq!(meta_import.visibility, NeplMetaVisibility::Pub);
        assert!(meta_import.public_reexport);
        assert!(meta_import.test_dependency);
        assert!(
            matches!(
                meta_import.import_clause,
                Some(NeplMetaImportClause::Selective(_))
            ),
            ".neplmeta module surface must retain selective import projection authority",
        );
    }

    #[test]
    fn source_import_surface_does_not_treat_quoted_path_text_as_test_authority() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let path = canonicalize_path(&stdlib_path(&stdlib_root, &["facade.nepl"]));
        let surface = loader.compute_source_arity_surface(
            &path,
            FileId(0),
            &LoaderSource::new(
                "#import \"support with tests\" as *\n#import \"enabled\" as * with tests\n#import \"attached\" as aliaswith tests\n",
            ),
        );
        let imports = surface
            .edges
            .iter()
            .filter(|edge| edge.kind == SourceImportEdgeKind::Import)
            .collect::<Vec<_>>();
        assert_eq!(imports.len(), 3);
        assert!(imports[0].target_path.ends_with("support with tests.nepl"));
        assert!(!imports[0].test_dependency);
        assert!(imports[1].target_path.ends_with("enabled.nepl"));
        assert!(imports[1].test_dependency);
        assert!(imports[2].target_path.ends_with("attached.nepl"));
        assert!(!imports[2].test_dependency);
    }

    #[test]
    fn module_public_surface_hash_ignores_body_and_private_edits() {
        let loader = Loader::new(PathBuf::from("C:/nepl-test/stdlib"));
        let first = loader
            .parse_module_with_type_arity_hints(
                FileId(0),
                "fn helper %fn void i32 \\void:\n    1\npub fn api %fn void i32 \\void:\n    helper unit\n"
                    .to_string(),
                Vec::new(),
            )
            .expect("first module should parse");
        let body_edit = loader
            .parse_module_with_type_arity_hints(
                FileId(0),
                "fn helper %fn void u8 \\void:\n    2\npub fn api %fn void i32 \\void:\n    3\n"
                    .to_string(),
                Vec::new(),
            )
            .expect("body edit module should parse");

        assert_eq!(
            module_public_surface_hash(&first, None),
            module_public_surface_hash(&body_edit, None),
            "private helper signatures and public function bodies are not downstream public surface",
        );
    }

    #[test]
    fn module_public_surface_hash_tracks_public_signature_and_reexports() {
        let loader = Loader::new(PathBuf::from("C:/nepl-test/stdlib"));
        let first = loader
            .parse_module_with_type_arity_hints(
                FileId(0),
                "#import pub \"types\" as { Box as PublicBox }\npub fn api %fn void i32 \\void:\n    1\n"
                    .to_string(),
                Vec::new(),
            )
            .expect("first module should parse");
        let signature_edit = loader
            .parse_module_with_type_arity_hints(
                FileId(0),
                "#import pub \"types\" as { Box as PublicBox }\npub fn api %fn void u8 \\void:\n    1\n"
                    .to_string(),
                Vec::new(),
            )
            .expect("signature edit module should parse");
        let reexport_edit = loader
            .parse_module_with_type_arity_hints(
                FileId(0),
                "#import pub \"types\" as { Box as RenamedBox }\npub fn api %fn void i32 \\void:\n    1\n"
                    .to_string(),
                Vec::new(),
            )
            .expect("reexport edit module should parse");

        let first_hash = module_public_surface_hash(&first, None);
        assert_ne!(
            first_hash,
            module_public_surface_hash(&signature_edit, None),
            "public function signature changes must invalidate the public surface",
        );
        assert_ne!(
            first_hash,
            module_public_surface_hash(&reexport_edit, None),
            "public re-export clause changes must invalidate the public surface",
        );
    }

    #[test]
    fn module_public_surface_hash_tracks_lookup_context_and_alias_targets() {
        let loader = Loader::new(PathBuf::from("C:/nepl-test/stdlib"));
        let base = PathBuf::from("C:/nepl-test/stdlib/pkg/main.nepl");
        let first_src =
            "#import \"a\" as *\nfn helper %fn void i32 \\void:\n    1\npub fn api helper;\n";
        let body_edit_src =
            "#import \"a\" as *\nfn helper %fn void i32 \\void:\n    2\npub fn api helper;\n";
        let target_signature_edit_src =
            "#import \"a\" as *\nfn helper %fn void u8 \\void:\n    1\npub fn api helper;\n";
        let private_import_edit_src =
            "#import \"b\" as *\nfn helper %fn void i32 \\void:\n    1\npub fn api helper;\n";

        let first = loader
            .parse_module_with_type_arity_hints(FileId(0), first_src.to_string(), Vec::new())
            .expect("first module should parse");
        let body_edit = loader
            .parse_module_with_type_arity_hints(FileId(0), body_edit_src.to_string(), Vec::new())
            .expect("body edit module should parse");
        let target_signature_edit = loader
            .parse_module_with_type_arity_hints(
                FileId(0),
                target_signature_edit_src.to_string(),
                Vec::new(),
            )
            .expect("target signature edit module should parse");
        let private_import_edit = loader
            .parse_module_with_type_arity_hints(
                FileId(0),
                private_import_edit_src.to_string(),
                Vec::new(),
            )
            .expect("private import edit module should parse");

        let surface = |text| loader.compute_source_arity_surface(&base, FileId(0), &LoaderSource::new(text));
        let first_surface = surface(first_src);
        let body_edit_surface = surface(body_edit_src);
        let target_signature_edit_surface = surface(target_signature_edit_src);
        let private_import_edit_surface = surface(private_import_edit_src);

        let first_hash = module_public_surface_hash(&first, Some(&first_surface));
        assert_eq!(
            first_hash,
            module_public_surface_hash(&body_edit, Some(&body_edit_surface)),
            "public alias targets should ignore private target body edits",
        );
        assert_ne!(
            first_hash,
            module_public_surface_hash(
                &target_signature_edit,
                Some(&target_signature_edit_surface)
            ),
            "public alias targets must include local callable signatures exposed through the alias",
        );
        assert_ne!(
            first_hash,
            module_public_surface_hash(&private_import_edit, Some(&private_import_edit_surface)),
            "private import edges can affect public signature name resolution and must invalidate the surface",
        );
    }

    #[test]
    fn module_public_surface_hash_tracks_public_no_shadow_contract() {
        let loader = Loader::new(PathBuf::from("C:/nepl-test/stdlib"));
        let ordinary = loader
            .parse_module_with_type_arity_hints(
                FileId(0),
                "pub fn api %fn void i32 \\void:\n    1\n".to_string(),
                Vec::new(),
            )
            .expect("ordinary module should parse");
        let no_shadow = loader
            .parse_module_with_type_arity_hints(
                FileId(0),
                "pub fn noshadow api %fn void i32 \\void:\n    1\n".to_string(),
                Vec::new(),
            )
            .expect("noshadow module should parse");

        assert_ne!(
            module_public_surface_hash(&ordinary, None),
            module_public_surface_hash(&no_shadow, None),
            "noshadow participates in cross-file binding behavior and is part of the public contract",
        );
    }

    #[test]
    fn aggregate_reuses_the_loaded_public_surface_once_per_source_and_resolution() {
        let mut loader = test_loader();
        let path = canonicalize_path(&loader.stdlib_root.join("dep.nepl"));
        let entry = PathBuf::from("C:/nepl-test/user/main.nepl");
        let mut cache = LoaderSessionCache::new("same-source");
        let mut hashes = Vec::new();
        for (expected_reuses, source) in [
            (1, "#no_prelude\npub fn dep %fn void i32 \\void: 42\n"),
            (1, "#no_prelude\npub fn dep %fn void i32 \\void: 42\n"),
            (2, "#no_prelude\npub fn dep %fn void i32 \\void: 43\n"),
            (3, "#no_prelude\npub fn dep %fn i32 i32 \\x: x\n"),
        ] {
            let mut provider = |requested: &PathBuf| {
                assert_eq!(requested, &path);
                Ok(source.to_string())
            };
            loader
                .load_inline_with_provider_and_cache(
                    entry.clone(),
                    "#no_prelude\n#import \"dep\" as *\n".to_string(),
                    &mut provider,
                    &mut cache,
                )
                .unwrap();
            let mut aggregate = |loader: &Loader, cache: &mut LoaderSessionCache| {
                loader
                    .dependency_aggregate_public_surface_hash_for_path_with_cache(
                        path.clone(), &mut provider, cache,
                    )
                    .unwrap()
            };
            let hash = aggregate(&loader, &mut cache);
            let fresh = aggregate(&test_loader(), &mut LoaderSessionCache::new("same-source"));
            assert_eq!(hash, fresh);
            assert_eq!(loader.reused_surface_hashes.get(), expected_reuses);
            hashes.push(hash);
        }
        assert_eq!(hashes[0], hashes[1]);
        assert_eq!(hashes[0], hashes[2]);
        assert_ne!(hashes[2], hashes[3]);
    }

    #[test]
    fn dependency_aggregate_projects_the_current_resolution_from_a_cached_tree() {
        let outer = test_loader();
        let inner = Loader::new(outer.stdlib_root.join("nested"));
        let path = canonicalize_path(&inner.stdlib_root.join("dep.nepl"));
        let source = "#no_prelude\npub fn dep %fn void i32 \\void:\n    42\n";
        let aggregate = |loader: &Loader, cache: &mut LoaderSessionCache| {
            loader
                .dependency_aggregate_public_surface_hash_for_path_with_cache(
                    path.clone(),
                    &mut |requested| {
                        assert_eq!(requested, &path);
                        Ok(source.to_string())
                    },
                    cache,
                )
                .expect("the dependency should hash")
        };
        let mut cache = LoaderSessionCache::new("shared");
        let first = aggregate(&outer, &mut cache);
        let initial = cache.stats();
        let second = aggregate(&inner, &mut cache);
        assert_eq!(inner.reused_surface_hashes.get(), 0);
        let current = cache.stats();
        assert_eq!(current.parsed_module_hits, initial.parsed_module_hits + 1);
        assert_eq!(current.parsed_module_stores, initial.parsed_module_stores);
        assert_eq!(
            current.public_surface_hash_hits,
            initial.public_surface_hash_hits + 1
        );
        assert_ne!(first, second, "the resolved prelude paths are different");
        assert_eq!(
            second,
            aggregate(&inner, &mut LoaderSessionCache::new("shared"))
        );
        let cached = cache.parsed_modules.values().next().unwrap();
        assert!(cached.module.root.items.iter().any(|stmt| matches!(
            stmt, Stmt::FnDef(def) if def.name.span.file_id == CACHED_MODULE_FILE_ID
        )));
    }

    #[test]
    fn aggregate_then_load_preserves_import_identity_and_overlay_diagnostics() {
        let mut loader = test_loader();
        let path = canonicalize_path(&loader.stdlib_root.join("dep.nepl"));
        let entry = PathBuf::from("C:/nepl-test/user/main.nepl");
        let main = "#no_prelude\n#import \"dep\" as *\n#import \"dep\" as *\n";
        let source = "#no_prelude\npub fn dep %fn void i32 \\void:\n    42\n";
        let mut cache = LoaderSessionCache::new("test");
        let mut provider = |requested: &PathBuf| {
            assert_eq!(requested, &path);
            Ok(source.to_string())
        };
        loader
            .dependency_aggregate_public_surface_hash_for_path_with_cache(
                path.clone(),
                &mut provider,
                &mut cache,
            )
            .unwrap();
        let loaded = loader
            .load_inline_with_provider_and_cache(
                entry.clone(),
                main.to_string(),
                &mut provider,
                &mut cache,
            )
            .unwrap();
        let mut definitions = loaded
            .module
            .root
            .items
            .iter()
            .filter_map(|stmt| match stmt {
                Stmt::FnDef(def) if def.name.name == "dep" => Some(def.name.span),
                _ => None,
            });
        let span = definitions
            .next()
            .expect("the import should yield a definition");
        assert!(definitions.next().is_none());
        assert_eq!(loaded.source_map.get(span.file_id), Some(source));
        assert_eq!(&source[span.start as usize..span.end as usize], "dep");
        assert_eq!(cache.stats().parsed_module_hits, 1);

        let overlay = "#no_prelude\npub fn dep %fn void i32 \\void:\n    \"unterminated\n";
        let error = loader
            .load_inline_with_provider(entry, main.to_string(), &mut |_| Ok(overlay.to_string()))
            .expect_err("the replacement source must be parsed");
        let LoaderError::Core(CoreError::Diagnostics(diagnostics)) = error else {
            panic!("expected a source diagnostic");
        };
        let error = diagnostics
            .iter()
            .find(|d| d.severity == Severity::Error)
            .unwrap();
        assert_eq!(
            loader.source_map().get(error.primary.span.file_id),
            Some(overlay)
        );
    }

    #[test]
    fn root_dependency_aggregate_public_surface_hash_tracks_reexported_stdlib_changes() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let entry_path = PathBuf::from("C:/nepl-test/user/main.nepl");
        let facade_path = canonicalize_path(&stdlib_path(&stdlib_root, &["facade.nepl"]));
        let types_path = canonicalize_path(&stdlib_path(&stdlib_root, &["types.nepl"]));
        let root_source =
            "#no_prelude\n#import \"facade\" as *\nfn main %fn void i32 \\void:\n    exported unit\n";
        let facade_source = "#import pub \"types\" as *\n";

        let mut cache = LoaderSessionCache::new("dependency-public-surface-test");
        let mut sources = BTreeMap::new();
        sources.insert(facade_path.clone(), facade_source.to_string());
        sources.insert(
            types_path.clone(),
            "pub fn exported %fn void i32 \\void:\n    1\n".to_string(),
        );
        let mut provider = |path: &PathBuf| {
            sources
                .get(&canonicalize_path(path))
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {}", path.display())))
        };
        let first_hash = loader
            .root_dependency_aggregate_public_surface_hash_for_source_with_cache(
                entry_path.clone(),
                root_source,
                &mut provider,
                &mut cache,
            )
            .expect("first dependency surface should hash");
        let after_first = cache.stats();
        assert!(
            after_first.dependency_aggregate_public_surface_hash_stores >= 2,
            "facade and re-exported dependency should store aggregate public-surface hashes",
        );

        sources.insert(
            types_path.clone(),
            "pub fn exported %fn void i32 \\void:\n    2\n".to_string(),
        );
        let mut provider = |path: &PathBuf| {
            sources
                .get(&canonicalize_path(path))
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {}", path.display())))
        };
        let body_edit_hash = loader
            .root_dependency_aggregate_public_surface_hash_for_source_with_cache(
                entry_path.clone(),
                root_source,
                &mut provider,
                &mut cache,
            )
            .expect("body edit dependency surface should hash");
        let after_body_edit = cache.stats();
        assert_eq!(
            first_hash, body_edit_hash,
            "dependency aggregate hash should ignore re-exported function body-only edits",
        );
        assert!(
            after_body_edit.dependency_aggregate_public_surface_hash_hits
                > after_first.dependency_aggregate_public_surface_hash_hits,
            "body-only edits should reuse aggregate public-surface entries keyed by the stable public surface",
        );

        let before_repeat = cache.stats();
        let mut provider = |path: &PathBuf| {
            sources
                .get(&canonicalize_path(path))
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {}", path.display())))
        };
        let repeated_body_edit_hash = loader
            .root_dependency_aggregate_public_surface_hash_for_source_with_cache(
                entry_path.clone(),
                root_source,
                &mut provider,
                &mut cache,
            )
            .expect("repeated body edit dependency surface should hash");
        let after_repeat = cache.stats();
        assert_eq!(
            body_edit_hash, repeated_body_edit_hash,
            "repeated dependency body edit hash should remain stable",
        );
        assert_eq!(
            before_repeat.parsed_module_hits, after_repeat.parsed_module_hits,
            "source-level aggregate hits should avoid reparsing unchanged dependency source",
        );

        sources.insert(
            types_path,
            "pub fn exported %fn void u8 \\void:\n    1\n".to_string(),
        );
        let mut provider = |path: &PathBuf| {
            sources
                .get(&canonicalize_path(path))
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {}", path.display())))
        };
        let signature_edit_hash = loader
            .root_dependency_aggregate_public_surface_hash_for_source_with_cache(
                entry_path,
                root_source,
                &mut provider,
                &mut cache,
            )
            .expect("signature edit dependency surface should hash");
        assert_ne!(
            first_hash, signature_edit_hash,
            "dependency aggregate hash must change when a re-exported public signature changes",
        );
    }

    #[test]
    fn content_addressed_stdlib_dependency_aggregate_uses_namespace_as_closure_identity() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let entry_path = PathBuf::from("C:/nepl-test/user/main.nepl");
        let facade_path = canonicalize_path(&stdlib_path(&stdlib_root, &["facade.nepl"]));
        let types_path = canonicalize_path(&stdlib_path(&stdlib_root, &["types.nepl"]));
        let root_source =
            "#no_prelude\n#import \"facade\" as *\nfn main %fn void i32 \\void:\n    exported unit\n";
        let facade_source = "#import pub \"types\" as *\n";

        let mut cache_a = LoaderSessionCache::new_content_addressed_stdlib("stdlib-content-a");
        let mut sources = BTreeMap::new();
        sources.insert(facade_path.clone(), facade_source.to_string());
        sources.insert(
            types_path.clone(),
            "pub fn exported %fn void i32 \\void:\n    1\n".to_string(),
        );
        let mut reads = BTreeMap::<PathBuf, usize>::new();
        let first_hash = {
            let mut provider = |path: &PathBuf| {
                let canon = canonicalize_path(path);
                *reads.entry(canon.clone()).or_insert(0) += 1;
                sources.get(&canon).cloned().ok_or_else(|| {
                    LoaderError::Io(format!("missing test source: {}", path.display()))
                })
            };
            loader
                .root_dependency_aggregate_public_surface_hash_for_source_with_cache(
                    entry_path.clone(),
                    root_source,
                    &mut provider,
                    &mut cache_a,
                )
                .expect("first content-addressed dependency surface should hash")
        };
        let first_types_reads = reads.get(&types_path).copied().unwrap_or(0);
        let before_repeat = cache_a.stats();

        let repeated_hash = {
            let mut provider = |path: &PathBuf| {
                let canon = canonicalize_path(path);
                *reads.entry(canon.clone()).or_insert(0) += 1;
                sources.get(&canon).cloned().ok_or_else(|| {
                    LoaderError::Io(format!("missing test source: {}", path.display()))
                })
            };
            loader
                .root_dependency_aggregate_public_surface_hash_for_source_with_cache(
                    entry_path.clone(),
                    root_source,
                    &mut provider,
                    &mut cache_a,
                )
                .expect("repeated content-addressed dependency surface should hash")
        };
        let after_repeat = cache_a.stats();
        let repeated_types_reads = reads.get(&types_path).copied().unwrap_or(0);

        assert_eq!(
            first_hash, repeated_hash,
            "same stdlib content namespace should reuse the same dependency aggregate hash",
        );
        assert_eq!(
            first_types_reads, repeated_types_reads,
            "closed-source aggregate hit should avoid walking child dependencies in an unchanged content namespace",
        );
        assert!(
            after_repeat.dependency_aggregate_public_surface_hash_hits
                > before_repeat.dependency_aggregate_public_surface_hash_hits,
            "closed-source aggregate reuse should be visible as an aggregate hash hit",
        );

        sources.insert(
            types_path,
            "pub fn exported %fn void u8 \\void:\n    1\n".to_string(),
        );
        let mut cache_b = LoaderSessionCache::new_content_addressed_stdlib("stdlib-content-b");
        let mut provider = |path: &PathBuf| {
            let canon = canonicalize_path(path);
            sources
                .get(&canon)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {}", path.display())))
        };
        let signature_edit_hash = loader
            .root_dependency_aggregate_public_surface_hash_for_source_with_cache(
                entry_path,
                root_source,
                &mut provider,
                &mut cache_b,
            )
            .expect("new content namespace should recompute dependency surface");

        assert_ne!(
            first_hash, signature_edit_hash,
            "changing a re-exported child signature is safe because the stdlib content namespace changes",
        );
    }

    #[test]
    fn root_dependency_aggregate_public_surface_hash_bypasses_non_stdlib_edges() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root);
        let entry_path = PathBuf::from("C:/nepl-test/user/main.nepl");
        let root_source =
            "#no_prelude\n#import \"./helper\" as *\nfn main %fn void i32 \\void:\n    1\n";
        let mut cache = LoaderSessionCache::new("dependency-public-surface-test");
        let mut provider = |_path: &PathBuf| {
            Err(LoaderError::Io(
                "non-stdlib dependency should not be read by bundled stdlib aggregate hash".into(),
            ))
        };

        let _hash = loader
            .root_dependency_aggregate_public_surface_hash_for_source_with_cache(
                entry_path,
                root_source,
                &mut provider,
                &mut cache,
            )
            .expect("non-stdlib dependency edges should become conservative bypass hashes");
        assert!(
            cache
                .stats()
                .dependency_aggregate_public_surface_hash_bypasses
                >= 1,
            "user dependency edges are outside the bundled stdlib aggregate cache boundary",
        );
    }

    #[test]
    fn root_prewarm_surface_hash_ignores_body_edits_but_tracks_import_surface() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let first_source =
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    1\n";
        let body_edit_source =
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    2\n";
        let import_edit_source =
            "#no_prelude\n#import \"bar\" as *\nfn main %fn void i32 \\void:\n    2\n";
        let clause_edit_source =
            "#no_prelude\n#import \"foo\" as { value as renamed }\nfn main %fn void i32 \\void:\n    2\n";

        let (first_hash, first_roots) =
            loader.root_prewarm_surface_for_source(entry_path.clone(), first_source);
        let (body_hash, body_roots) =
            loader.root_prewarm_surface_for_source(entry_path.clone(), body_edit_source);
        let (import_hash, import_roots) =
            loader.root_prewarm_surface_for_source(entry_path.clone(), import_edit_source);
        let (clause_hash, clause_roots) =
            loader.root_prewarm_surface_for_source(entry_path, clause_edit_source);

        assert_eq!(
            body_hash, first_hash,
            "body-only edits should reuse the same loader prewarm surface",
        );
        assert_eq!(
            body_roots, first_roots,
            "body-only edits must not change prewarm roots",
        );
        assert_ne!(
            import_hash, first_hash,
            "changing the imported module path must invalidate the prewarm surface",
        );
        assert_ne!(
            import_roots, first_roots,
            "changed import paths should produce different prewarm roots",
        );
        assert_ne!(
            clause_hash, first_hash,
            "the hash keeps import-clause changes visible for the future logical import graph",
        );
        assert_eq!(
            clause_roots, first_roots,
            "alias-only changes still warm the same loader roots even though the graph surface hash changes",
        );
    }

    #[test]
    fn root_prewarm_surface_hash_tracks_relative_import_resolution_and_lexer_errors() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root);
        let left_entry = canonicalize_path(&PathBuf::from("C:/nepl-test/user/left/main.nepl"));
        let right_entry = canonicalize_path(&PathBuf::from("C:/nepl-test/user/right/main.nepl"));
        let relative_source = "#no_prelude\n#import \"./shared\" as *\n";
        let invalid_source = "fn main %fn void i32 \\void:\n    \"unterminated\n";
        let valid_no_prelude_source = "#no_prelude\n";

        let (left_hash, left_roots) =
            loader.root_prewarm_surface_for_source(left_entry, relative_source);
        let (right_hash, right_roots) =
            loader.root_prewarm_surface_for_source(right_entry, relative_source);
        let (invalid_hash, invalid_roots) = loader.root_prewarm_surface_for_source(
            PathBuf::from("C:/nepl-test/user/main.nepl"),
            invalid_source,
        );
        let (valid_no_prelude_hash, valid_no_prelude_roots) = loader
            .root_prewarm_surface_for_source(
                PathBuf::from("C:/nepl-test/user/main.nepl"),
                valid_no_prelude_source,
            );

        assert_ne!(
            left_hash, right_hash,
            "relative imports must hash the resolved target path, not only the literal spec",
        );
        assert_ne!(
            left_roots, right_roots,
            "entry paths in different directories should resolve relative imports to different roots",
        );
        assert_ne!(
            invalid_hash, valid_no_prelude_hash,
            "lexer-error surfaces must not collide with valid no-prelude surfaces",
        );
        assert!(invalid_roots.is_empty());
        assert!(valid_no_prelude_roots.is_empty());
    }

    #[test]
    fn source_arity_surface_keeps_root_default_prelude_out_of_non_root_loads() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let entry_path = canonicalize_path(&stdlib_path(&stdlib_root, &["root_like.nepl"]));
        let loader = Loader::new(stdlib_root.clone());
        let mut session_cache = LoaderSessionCache::new("test-stdlib");

        let root_paths = loader.type_arity_preload_paths_with_cache(
            &entry_path,
            FileId(0),
            "",
            true,
            Some(&mut session_cache),
        );
        let non_root_paths = loader.type_arity_preload_paths_with_cache(
            &entry_path,
            FileId(0),
            "",
            false,
            Some(&mut session_cache),
        );

        assert_eq!(
            root_paths,
            vec![canonicalize_path(&stdlib_path(
                &stdlib_root,
                &["std", "prelude_base.nepl"],
            ))],
            "root sources without explicit prelude should preload the default prelude",
        );
        assert!(
            non_root_paths.is_empty(),
            "the same cached surface must not inject the root-only default prelude into non-root modules",
        );
        assert_eq!(
            session_cache.stats().arity_surface_hits,
            1,
            "root and non-root path lists should be derived from one cached surface, not from stale path output",
        );
    }

    #[test]
    fn source_arity_surface_skips_default_prelude_when_lexer_errors() {
        let entry_path = canonicalize_path(&stdlib_path(
            &PathBuf::from("C:/nepl-test/stdlib"),
            &["broken.nepl"],
        ));
        let loader = test_loader();
        let mut session_cache = LoaderSessionCache::new("test-stdlib");

        let paths = loader.type_arity_preload_paths_with_cache(
            &entry_path,
            FileId(0),
            "#target wasm\nlet broken \"unterminated\n",
            true,
            Some(&mut session_cache),
        );

        assert!(
            paths.is_empty(),
            "lexer errors must not trigger default prelude preloading before the normal parser path reports the real diagnostic",
        );
        let paths_again = loader.type_arity_preload_paths_with_cache(
            &entry_path,
            FileId(0),
            "#target wasm\nlet broken \"unterminated\n",
            true,
            Some(&mut session_cache),
        );
        assert!(
            paths_again.is_empty(),
            "cached lexer-error surfaces must preserve the old no-preload behavior",
        );
        assert_eq!(
            session_cache.stats().arity_surface_hits,
            1,
            "the lexer-error surface is still a pure source-hash query and can be reused safely",
        );
    }

    #[test]
    fn provider_session_cache_can_prewarm_stdlib_loader_queries() {
        let entry_path = canonicalize_path(&PathBuf::from("C:/nepl-test/user/main.nepl"));
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let foo_path = canonicalize_path(&stdlib_path(&stdlib_root, &["foo.nepl"]));
        let defs_path = canonicalize_path(&stdlib_path(&stdlib_root, &["defs.nepl"]));
        let entry_source = String::from(
            "#no_prelude\n#import \"foo\" as *\nfn main %fn void i32 \\void:\n    foo unit\n",
        );
        let mut sources = BTreeMap::new();
        sources.insert(
            foo_path.clone(),
            String::from("#import \"defs\" as *\npub fn foo %fn void Box i32 \\void:\n    Box 1\n"),
        );
        sources.insert(
            defs_path,
            String::from("pub struct Box<.T>:\n    value %.T\n"),
        );
        let loader = Loader::new(stdlib_root.clone());
        let mut session_cache = LoaderSessionCache::new("test-stdlib");

        {
            let mut provider = |path: &PathBuf| {
                sources
                    .get(path)
                    .cloned()
                    .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
            };
            let warmed = loader
                .prewarm_provider_cache_for_source(
                    entry_path.clone(),
                    &entry_source,
                    &mut provider,
                    &mut session_cache,
                )
                .expect("prewarm should load stdlib roots through the provider cache");
            assert_eq!(
                warmed, 1,
                "prewarm should count configured stdlib roots reached from the root source",
            );
        }

        let after_prewarm = session_cache.stats();
        assert!(
            after_prewarm.parsed_module_stores >= 2,
            "prewarm should store parsed modules for the root and its imported arity dependency",
        );
        assert!(
            after_prewarm.arity_surface_stores >= 2,
            "prewarm should store source arity surfaces for the same stdlib dependency graph",
        );
        assert!(
            after_prewarm.public_surface_hash_stores >= 2,
            "prewarm should compute stable public-surface hashes for parsed stdlib modules",
        );
        assert!(
            after_prewarm.arity_surface_bypasses >= 1,
            "the entry source itself is not a long-lived stdlib artifact and should bypass arity caching",
        );

        let mut provider = |path: &PathBuf| {
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let mut fresh_loader = Loader::new(stdlib_root);
        fresh_loader
            .load_inline_with_provider_and_cache(
                entry_path,
                entry_source,
                &mut provider,
                &mut session_cache,
            )
            .expect("compile-time load should reuse prewarmed stdlib artifacts");
        let after_load = session_cache.stats();
        assert!(
            after_load.parsed_module_hits > after_prewarm.parsed_module_hits,
            "a later load in the same session should hit the prewarmed parsed-module cache",
        );
        assert!(
            after_load.arity_surface_hits > after_prewarm.arity_surface_hits,
            "a later load in the same session should hit the prewarmed arity-surface cache",
        );
        assert!(
            after_load.public_surface_hash_hits > after_prewarm.public_surface_hash_hits,
            "a later load in the same session should observe prewarmed public-surface hashes",
        );
    }

    #[test]
    fn shallow_type_arity_cache_reuses_complete_cycle_root_hints() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let a_path = canonicalize_path(&stdlib_path(&stdlib_root, &["a.nepl"]));
        let b_path = canonicalize_path(&stdlib_path(&stdlib_root, &["b.nepl"]));
        let mut sources = BTreeMap::new();
        sources.insert(
            a_path.clone(),
            String::from("#import pub \"b\" as *\npub struct AType<.T>:\n    value %.T\n"),
        );
        sources.insert(
            b_path.clone(),
            String::from("#import pub \"a\" as *\npub struct BType<.T>:\n    value %.T\n"),
        );
        let mut session_cache = LoaderSessionCache::new("test-stdlib");
        let mut shallow_type_arity_cache = ShallowTypeArityHintCache::new();
        let mut provider_reads = 0usize;

        {
            let mut provider = |path: &PathBuf| {
                provider_reads += 1;
                sources
                    .get(path)
                    .cloned()
                    .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
            };
            let mut visited = BTreeSet::new();
            let hints = loader
                .shallow_type_arity_hints_from_file_with(
                    &a_path,
                    FileId(0),
                    &mut visited,
                    &mut shallow_type_arity_cache,
                    &mut provider,
                    Some(&mut session_cache),
                )
                .expect("the first cycle traversal should return the whole reachable type surface");
            assert!(
                hints.hints.iter().any(|(name, _)| name == "AType")
                    && hints.hints.iter().any(|(name, _)| name == "BType"),
                "cycle recovery should keep every reachable type constructor visible to prefix type parsing",
            );
        }

        let mut provider = |path: &PathBuf| {
            provider_reads += 1;
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let mut visited = BTreeSet::new();
        let hints = loader
            .shallow_type_arity_hints_from_file_with(
                &b_path,
                FileId(0),
                &mut visited,
                &mut shallow_type_arity_cache,
                &mut provider,
                Some(&mut session_cache),
            )
            .expect("the second cycle traversal should reuse only complete root results");

        assert!(
            hints.hints.iter().any(|(name, _)| name == "AType")
                && hints.hints.iter().any(|(name, _)| name == "BType"),
            "a cycle traversal root should cache the whole reachable aggregate surface",
        );
        assert_eq!(
            provider_reads, 2,
            "cycle retries should reuse cached local surfaces and dependency paths without rereading either module",
        );
    }

    #[test]
    fn shallow_type_arity_cache_bounds_diamond_provider_reads() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let root = canonicalize_path(&stdlib_path(&stdlib_root, &["root.nepl"]));
        let left = canonicalize_path(&stdlib_path(&stdlib_root, &["left.nepl"]));
        let right = canonicalize_path(&stdlib_path(&stdlib_root, &["right.nepl"]));
        let common = canonicalize_path(&stdlib_path(&stdlib_root, &["common.nepl"]));
        let mut sources = BTreeMap::new();
        sources.insert(
            root.clone(),
            String::from("#import pub \"left\" as *\n#import pub \"right\" as *\n"),
        );
        sources.insert(
            left,
            String::from("#import pub \"common\" as *\npub struct Left:\n    value Common\n"),
        );
        sources.insert(
            right,
            String::from("#import pub \"common\" as *\npub struct Right:\n    value Common\n"),
        );
        sources.insert(common, String::from("pub struct Common:\n    value i32\n"));
        let mut reads = BTreeMap::<PathBuf, usize>::new();
        let mut provider = |path: &PathBuf| {
            *reads.entry(path.clone()).or_default() += 1;
            sources
                .get(path)
                .cloned()
                .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
        };
        let mut cache = ShallowTypeArityHintCache::new();
        let mut visited = BTreeSet::new();
        let hints = loader
            .shallow_type_arity_hints_from_file_with(
                &root,
                FileId(0),
                &mut visited,
                &mut cache,
                &mut provider,
                None,
            )
            .expect("diamond arity discovery should complete");

        assert!(hints.complete);
        assert!(hints.hints.iter().any(|(name, _)| name == "Common"));
        assert!(
            reads.values().all(|count| *count == 1) && reads.len() == 4,
            "each diamond module should be read exactly once: {:?}",
            reads,
        );
    }

    #[test]
    fn shallow_arity_surface_rechecks_public_reexport_dependency_source_hash() {
        let stdlib_root = PathBuf::from("C:/nepl-test/stdlib");
        let loader = Loader::new(stdlib_root.clone());
        let facade_path = canonicalize_path(&stdlib_path(&stdlib_root, &["facade.nepl"]));
        let types_path = canonicalize_path(&stdlib_path(&stdlib_root, &["types.nepl"]));
        let mut sources = BTreeMap::new();
        sources.insert(
            facade_path.clone(),
            String::from("#import pub \"types\" as *\n"),
        );
        let mut session_cache = LoaderSessionCache::new("test-stdlib");

        for (src, expected_arity) in [
            ("pub struct Box<.T>:\n    value %.T\n", 1),
            ("pub struct Box<.T,.U>:\n    first %.T\n    second %.U\n", 2),
        ] {
            sources.insert(types_path.clone(), String::from(src));
            let mut provider = |path: &PathBuf| {
                sources
                    .get(path)
                    .cloned()
                    .ok_or_else(|| LoaderError::Io(format!("missing test source: {:?}", path)))
            };
            let mut visited = BTreeSet::new();
            let mut shallow_type_arity_cache = ShallowTypeArityHintCache::new();
            let hints = loader
                .shallow_type_arity_hints_from_file_with(
                    &facade_path,
                    FileId(0),
                    &mut visited,
                    &mut shallow_type_arity_cache,
                    &mut provider,
                    Some(&mut session_cache),
                )
                .expect("shallow public reexport arity discovery should read provider sources");
            assert!(
                hints
                    .hints
                    .iter()
                    .any(|(name, arity)| name == "Box" && *arity == expected_arity),
                "dependency source hash changes must be observed even when the facade surface is cached",
            );
        }

        let stats = session_cache.stats();
        assert!(
            stats.arity_surface_hits >= 1,
            "the unchanged facade should hit the arity surface cache on the second pass",
        );
        assert!(
            stats.arity_surface_stores >= 3,
            "the facade plus both dependency source versions should be stored under separate surface keys",
        );
    }

    #[test]
    fn raw_memory_boundary_uses_configured_stdlib_root_and_source_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "raw_boundary.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn i32 i32 \\ptr:\n    load_i32 ptr\n",
        );
        assert!(
            capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "compiler-owned stdlib source with raw operation evidence must receive operation capability without a module allowlist"
        );
        assert!(
            !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Store),
            "raw operation evidence for load must not authorize store"
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary(),
            "raw operation evidence must not authorize restricted raw structure manipulation"
        );
    }

    #[test]
    fn collection_slot_lifecycle_boundary_uses_typed_source_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "slot_boundary.nepl"],
        ));
        let src = concat!(
            "fn helper <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    #intrinsic \"collection_slot_initialize_empty\" <.T> ptr offset\n",
        );
        let capabilities = load_source_capabilities(&loader, path, src);
        let intrinsic_start = src
            .find("\"collection_slot_initialize_empty\"")
            .expect("collection slot lifecycle intrinsic") as u32;
        let intrinsic_span = Span::new(
            FileId(0),
            intrinsic_start,
            intrinsic_start + "\"collection_slot_initialize_empty\"".len() as u32,
        );
        let unrelated_span = Span::new(FileId(0), 0, "fn".len() as u32);

        assert!(capabilities.allows_collection_slot_lifecycle_boundary(
            CollectionSlotLifecyclePrimitive::InitializeEmpty
        ));
        assert!(
            capabilities.allows_collection_slot_lifecycle_boundary_at(
                CollectionSlotLifecyclePrimitive::InitializeEmpty,
                intrinsic_span
            ),
            "collection slot lifecycle authority must attach to the exact intrinsic use site"
        );
        assert!(
            !capabilities.allows_collection_slot_lifecycle_boundary_at(
                CollectionSlotLifecyclePrimitive::InitializeEmpty,
                unrelated_span
            ),
            "collection slot lifecycle authority must not become file-wide"
        );
        assert!(
            !capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::StorageDealloc
            ),
            "one collection slot lifecycle primitive must not authorize another"
        );

        let user_capabilities = load_source_capabilities(
            &loader,
            canonicalize_path(&path_from_segments(
                "C:/nepl-test/user",
                &["slot_boundary.nepl"],
            )),
            src,
        );
        assert!(
            !user_capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::InitializeEmpty
            ),
            "matching source text outside configured stdlib must not receive collection slot lifecycle authority"
        );
    }

    #[test]
    fn collection_slot_borrow_boundary_uses_typed_source_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "borrow_boundary.nepl"],
        ));
        let src = concat!(
            "fn helper <.T> %fn &RegionToken .T fn i32 &.T \\storage\\offset:\n",
            "    #intrinsic \"collection_slot_borrow_ref\" <.T> storage offset\n",
        );
        let capabilities = load_source_capabilities(&loader, path, src);

        assert!(
            capabilities
                .allows_collection_slot_borrow_boundary(CollectionSlotBorrowPrimitive::BorrowRef),
            "private compiler-owned slot borrow helpers must receive exact borrow-ref authority"
        );
        assert!(
            !capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::BorrowRead
            ),
            "borrow-ref materialization authority must not silently authorize unit BorrowRead intrinsics"
        );

        let user_capabilities = load_source_capabilities(
            &loader,
            canonicalize_path(&path_from_segments(
                "C:/nepl-test/user",
                &["borrow_boundary.nepl"],
            )),
            src,
        );
        assert!(
            !user_capabilities
                .allows_collection_slot_borrow_boundary(CollectionSlotBorrowPrimitive::BorrowRef),
            "matching source text outside configured stdlib must not receive slot borrow authority"
        );
    }

    #[test]
    fn private_cache_boundary_uses_configured_stdlib_source_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "memo", "private_cache_boundary.nepl"],
        ));
        let src = concat!(
            "fn helper %fn void unit \\void:\n",
            "    #intrinsic \"private_cache_lookup\"\n",
        );
        let capabilities = load_source_capabilities(&loader, path, src);
        let intrinsic_name_start = src
            .find("\"private_cache_lookup\"")
            .expect("private cache intrinsic") as u32;
        let intrinsic_name_span = Span::new(
            FileId(0),
            intrinsic_name_start,
            intrinsic_name_start + "\"private_cache_lookup\"".len() as u32,
        );
        let intrinsic_start = src.find("#intrinsic").expect("private cache intrinsic") as u32;
        let intrinsic_end = src.trim_end().len() as u32;
        let intrinsic_span = Span::new(FileId(0), intrinsic_start, intrinsic_end);
        let unrelated_span = Span::new(FileId(0), 0, "fn".len() as u32);

        assert!(capabilities.allows_private_cache_boundary(PrivateCacheOp::Lookup));
        assert!(
            capabilities.allows_private_cache_boundary_at(PrivateCacheOp::Lookup, intrinsic_span),
            "private cache authority must attach to the exact compiler-owned intrinsic use site"
        );
        assert!(
            !capabilities
                .allows_private_cache_boundary_at(PrivateCacheOp::Lookup, intrinsic_name_span),
            "private cache authority must use the Resource IR effect expression span, not the intrinsic-name token span"
        );
        assert!(
            !capabilities.allows_private_cache_boundary_at(PrivateCacheOp::Lookup, unrelated_span),
            "private cache authority must not become file-wide"
        );
        assert!(
            !capabilities.allows_private_cache_boundary(PrivateCacheOp::Insert),
            "one private cache operation must not authorize another"
        );

        let user_capabilities = load_source_capabilities(
            &loader,
            canonicalize_path(&path_from_segments(
                "C:/nepl-test/user",
                &["private_cache_boundary.nepl"],
            )),
            src,
        );
        assert!(
            !user_capabilities.allows_private_cache_boundary(PrivateCacheOp::Lookup),
            "matching source text outside configured stdlib must not receive private cache authority"
        );
    }

    #[test]
    fn collection_slot_lifecycle_boundary_is_internal_not_public_surface() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "slot_boundary.nepl"],
        ));
        let internal_src = concat!(
            "fn internal_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    #intrinsic \"collection_slot_initialize_empty\" <.T> ptr offset\n",
        );
        let public_src = concat!(
            "pub fn public_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    #intrinsic \"collection_slot_initialize_empty\" <.T> ptr offset\n",
        );
        let public_alias_src = concat!(
            "fn internal_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    #intrinsic \"collection_slot_initialize_empty\" <.T> ptr offset\n",
            "pub fn public_slot internal_slot;\n",
        );
        let public_alias_chain_src = concat!(
            "fn internal_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    #intrinsic \"collection_slot_initialize_empty\" <.T> ptr offset\n",
            "fn alias_slot internal_slot;\n",
            "pub fn public_slot alias_slot;\n",
        );
        let public_wrapper_src = concat!(
            "fn internal_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    #intrinsic \"collection_slot_initialize_empty\" <.T> ptr offset\n",
            "pub fn public_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    internal_slot ptr offset\n",
        );
        let public_wrapper_chain_src = concat!(
            "fn internal_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    #intrinsic \"collection_slot_initialize_empty\" <.T> ptr offset\n",
            "fn wrapper_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    internal_slot ptr offset\n",
            "pub fn public_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    wrapper_slot ptr offset\n",
        );
        let public_raw_adapter_src = concat!(
            "fn internal_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    #intrinsic \"collection_slot_initialize_empty\" <.T> ptr offset\n",
            "pub fn public_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    let copied_offset offset\n",
            "    internal_slot ptr copied_offset\n",
        );
        let encapsulated_public_api_src = concat!(
            "pub struct CollectionOwner<.T>:\n",
            "    raw %i32\n",
            "fn internal_slot <.T> %fn MemPtr .T fn i32 unit \\ptr\\offset:\n",
            "    #intrinsic \"collection_slot_initialize_empty\" <.T> ptr offset\n",
            "pub fn push_like <.T> %fn CollectionOwner .T CollectionOwner .T \\owner:\n",
            "    let ptr owner\n",
            "    internal_slot ptr 0\n",
            "    owner\n",
        );

        let internal_capabilities = load_source_capabilities(&loader, path.clone(), internal_src);
        assert!(
            internal_capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::InitializeEmpty
            ),
            "private compiler-owned lowering helpers may carry collection slot lifecycle authority"
        );

        let public_capabilities = load_source_capabilities(&loader, path.clone(), public_src);
        assert!(
            !public_capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::InitializeEmpty
            ),
            "public stdlib functions must not expose collection slot lifecycle intrinsic authority"
        );

        let alias_capabilities = load_source_capabilities(&loader, path.clone(), public_alias_src);
        assert!(
            !alias_capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::InitializeEmpty
            ),
            "public aliases must not re-export internal collection slot lifecycle lowering helpers"
        );

        let alias_chain_capabilities =
            load_source_capabilities(&loader, path.clone(), public_alias_chain_src);
        assert!(
            !alias_chain_capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::InitializeEmpty
            ),
            "public alias chains must not re-export internal collection slot lifecycle lowering helpers"
        );

        let wrapper_capabilities =
            load_source_capabilities(&loader, path.clone(), public_wrapper_src);
        assert!(
            !wrapper_capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::InitializeEmpty
            ),
            "public wrappers must not indirectly expose collection slot lifecycle lowering helpers"
        );

        let wrapper_chain_capabilities =
            load_source_capabilities(&loader, path.clone(), public_wrapper_chain_src);
        assert!(
            !wrapper_chain_capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::InitializeEmpty
            ),
            "public wrapper chains must not indirectly expose collection slot lifecycle lowering helpers"
        );

        let raw_adapter_capabilities =
            load_source_capabilities(&loader, path.clone(), public_raw_adapter_src);
        assert!(
            !raw_adapter_capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::InitializeEmpty
            ),
            "public raw-pointer APIs must not expose collection slot lifecycle helpers through local adapters"
        );

        let encapsulated_public_api_capabilities =
            load_source_capabilities(&loader, path, encapsulated_public_api_src);
        assert!(
            encapsulated_public_api_capabilities.allows_collection_slot_lifecycle_boundary(
                CollectionSlotLifecyclePrimitive::InitializeEmpty
            ),
            "public collection APIs may use private lifecycle helpers internally when they do not re-export the raw marker boundary"
        );
    }

    #[test]
    fn raw_memory_boundary_requires_source_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "raw.nepl"],
        ));

        let safe =
            load_source_capabilities(&loader, path.clone(), "fn helper %fn void i32 \\void:\n    1\n");
        assert!(
            !safe.allows_raw_memory_structural_boundary()
                && !safe.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "configured raw boundary candidate without raw evidence must not receive capability"
        );

        let raw = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn i32 i32 \\ptr:\n    load_i32 ptr\n",
        );
        assert!(
            raw.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "configured raw boundary candidate with raw helper evidence must receive matching operation capability"
        );
        assert!(!raw.allows_raw_memory_operation_boundary(RawMemoryOp::Store));
    }

    #[test]
    fn raw_memory_function_boundary_requires_matching_direct_operation_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "raw_operation_mismatch.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!("fn load_i32 %fn i32 i32 \\ptr:\n", "    store_i32 ptr 1\n",),
        );

        assert!(
            !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "a load-named raw boundary must not be proven by store-only source evidence"
        );
        assert!(
            capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Store),
            "the observed store operation itself remains a precise use-site proof"
        );
    }

    #[test]
    fn raw_memory_function_boundary_accepts_compatible_loop_operation_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "raw_fill_loop.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "fn memset_u8 %fn i32 fn i32 fn i32 unit \\ptr\\len\\value:\n",
                "    store_u8 ptr value\n",
            ),
        );

        assert!(
            capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::FillBytes),
            "byte-fill boundaries may be proven by byte-store source evidence"
        );
        assert!(
            !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Fill),
            "byte-store evidence must not prove typed i32 fill authority"
        );
    }

    #[test]
    fn raw_memory_function_boundary_requires_matching_raw_body_operation_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "raw_body_operation_mismatch.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "fn load_i32 %fn i32 i32 \\ptr:\n",
                "    #wasm:\n",
                "        local.get $ptr\n",
                "        i32.store\n",
            ),
        );

        assert!(
            capabilities.allows_raw_body_memory_operation_boundary(RawBodyMemoryOp::Wasm(
                WasmRawBodyMemoryOp::Store
            )),
            "the raw-body memory operation must still be recorded as typed evidence"
        );
        assert!(
            !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "a load-named raw boundary must not be proven by store-only raw-body evidence"
        );
    }

    #[test]
    fn raw_memory_function_boundary_accepts_matching_raw_body_operation_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "raw_body_operation_match.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "fn store_i32 %fn i32 fn i32 unit \\ptr\\value:\n",
                "    #wasm:\n",
                "        local.get $ptr\n",
                "        local.get $value\n",
                "        i32.store\n",
            ),
        );

        assert!(
            capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Store),
            "store raw-body evidence must prove a store boundary"
        );
        assert!(
            !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "store raw-body evidence must not prove unrelated load authority"
        );
    }

    #[test]
    fn owner_aggregate_boundaries_require_matching_source_evidence() {
        let loader = real_test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "types.nepl"],
        ));

        let safe =
            load_source_capabilities(&loader, path.clone(), "fn helper %fn void i32 \\void:\n    1\n");
        assert!(
            !safe.allows_owner_aggregate_constructor_boundary("Vec"),
            "configured stdlib source without constructor evidence must not receive owner aggregate constructor capability"
        );
        assert!(
            !safe.allows_owner_aggregate_field_boundary(),
            "configured stdlib source without field evidence must not receive owner aggregate field capability"
        );

        let aggregate = load_source_capabilities(
            &loader,
            path,
            concat!(
                "#import \"core/field\" as field\n\n",
                "fn helper %fn OwnerBox i32 i32 \\v:\n",
                "    field::get v \"owner\"\n",
            ),
        );
        assert!(
            !aggregate.allows_owner_aggregate_constructor_boundary("Vec"),
            "field accessor evidence must not grant owner aggregate constructor capability"
        );
        assert!(
            aggregate.allows_owner_aggregate_field_boundary(),
            "configured stdlib source with field accessor evidence must receive owner aggregate field capability"
        );
        assert!(
            !aggregate.allows_compiler_memory_field_boundary(CompilerMemoryField::Raw)
                && !aggregate.allows_compiler_memory_field_boundary(CompilerMemoryField::Size),
            "ordinary owner aggregate field access must not prove compiler memory representation-field authority"
        );
        assert!(
            !aggregate.allows_raw_memory_structural_boundary()
                && !aggregate.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "owner aggregate manipulation is not raw memory operation authority"
        );
    }

    #[test]
    fn owner_aggregate_boundary_accepts_intrinsic_field_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "types.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "fn helper <.T> %fn &RegionToken .T &i32 \\token:\n",
                "    #intrinsic \"get_field_ref\" token \"raw\"\n",
            ),
        );
        assert!(
            capabilities.allows_owner_aggregate_field_boundary(),
            "compiler-owned intrinsic field reference must be owner aggregate field evidence"
        );
        assert!(
            capabilities.allows_compiler_memory_field_boundary(CompilerMemoryField::Raw),
            "compiler-owned intrinsic raw field reference must prove the exact compiler memory field"
        );
        assert!(
            !capabilities.allows_compiler_memory_field_boundary(CompilerMemoryField::Size),
            "compiler memory field source proof must remain tied to the observed field selector"
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("RegionToken"),
            "intrinsic field evidence must not grant owner aggregate constructor capability"
        );
    }

    #[test]
    fn owner_aggregate_boundary_rejects_set_field_intrinsic_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "types.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "fn helper <.T> %fn &RegionToken .T fn i32 unit \\token\\value:\n",
                "    #intrinsic \"set_field\" token \"raw\" value\n",
            ),
        );
        assert!(
            !capabilities.allows_owner_aggregate_field_boundary(),
            "write intrinsics must not prove owner aggregate field read/reference boundary"
        );
        assert!(
            !capabilities.allows_compiler_memory_field_boundary(CompilerMemoryField::Raw),
            "write intrinsics must not prove compiler memory field read/reference boundary"
        );
    }

    #[test]
    fn compiler_memory_field_boundary_requires_representation_field_selector() {
        let loader = real_test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "compiler_memory_field.nepl"],
        ));
        let raw_capabilities = load_source_capabilities(
            &loader,
            path.clone(),
            concat!(
                "#import \"core/field\" as *\n\n",
                "fn helper <.T> %fn MemPtr .T i32 \\ptr:\n",
                "    get ptr \"raw\"\n",
            ),
        );
        assert!(raw_capabilities.allows_owner_aggregate_field_boundary());
        assert!(raw_capabilities.allows_compiler_memory_field_boundary(CompilerMemoryField::Raw));
        assert!(!raw_capabilities.allows_compiler_memory_field_boundary(CompilerMemoryField::Size));

        let ordinary_capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "#import \"core/field\" as *\n\n",
                "fn helper <.T> %fn PtrHolder .T MemPtr .T \\holder:\n",
                "    get holder \"ptr\"\n",
            ),
        );
        assert!(ordinary_capabilities.allows_owner_aggregate_field_boundary());
        assert!(
            !ordinary_capabilities.allows_compiler_memory_field_boundary(CompilerMemoryField::Raw)
                && !ordinary_capabilities
                    .allows_compiler_memory_field_boundary(CompilerMemoryField::Size),
            "field accessors whose selector is not a compiler memory representation field must not gain compiler memory field proof"
        );
    }

    #[test]
    fn owner_aggregate_boundary_accepts_constructor_syntax_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "owner_box", "construct.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "fn helper %fn RegionToken i32 OwnerBox i32 \\region:\n",
                "    OwnerBox<i32> region\n",
            ),
        );
        assert!(
            capabilities.allows_owner_aggregate_constructor_boundary("OwnerBox"),
            "compiler-owned aggregate constructor syntax is constructor boundary evidence"
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("Diag"),
            "constructor evidence for one aggregate name must not authorize another constructor"
        );
        assert!(
            !capabilities.allows_owner_aggregate_field_boundary(),
            "constructor evidence must not grant owner token field projection capability"
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "aggregate constructor syntax does not grant raw memory boundary capability"
        );
    }

    #[test]
    fn owner_aggregate_boundary_accepts_constructor_initializer_call_head() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "owner_box", "init.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "fn helper %fn RegionToken i32 OwnerBox i32 \\region:\n",
                "    let boxed %OwnerBox i32 OwnerBox<i32> region;\n",
                "    boxed\n",
            ),
        );
        assert!(
            capabilities.allows_owner_aggregate_constructor_boundary("OwnerBox"),
            "constructor after let/type annotation is still prefix call-head evidence"
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("RegionToken"),
            "initializer constructor evidence remains tied to the constructed aggregate name"
        );
    }

    #[test]
    fn owner_aggregate_boundary_accepts_nested_explicit_constructor_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "storage", "alloc.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "fn helper <.T> %fn RegionToken .T Result Vec .T StdErrorKind \\region:\n",
                "    Result::Ok<Vec<.T>, StdErrorKind> Vec<.T> OwnedBuffer<.T> 0 0 1 VecStorage<.T>::Owned region\n",
            ),
        );
        assert!(
            capabilities.allows_owner_aggregate_constructor_boundary("Vec"),
            "explicit generic constructor nested as a Result payload must be owner aggregate constructor evidence"
        );
        assert!(
            capabilities.allows_owner_aggregate_constructor_boundary("OwnedBuffer"),
            "explicit generic constructor nested inside another constructor must also be evidence"
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("Ok"),
            "qualified enum variant wrappers must not become owner aggregate constructor evidence"
        );
    }

    #[test]
    fn owner_aggregate_boundary_accepts_nested_nongeneric_constructor_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &[
                "alloc",
                "collections",
                "adjacency_matrix",
                "api",
                "create.nepl",
            ],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "fn helper %fn i32 fn i32 fn Bits Result AdjacencyMatrix Diag \\nverts\\nbytes\\bits:\n",
                "    ok<AdjacencyMatrix, Diag> AdjacencyMatrix nverts nbytes bits\n",
            ),
        );
        assert!(
            capabilities.allows_owner_aggregate_constructor_boundary("AdjacencyMatrix"),
            "nested non-generic owner aggregate constructors must be source evidence"
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("Ok"),
            "qualified enum variant wrappers remain outside owner aggregate constructor evidence"
        );
    }

    #[test]
    fn owner_aggregate_boundary_accepts_field_initializer_call_head() {
        let loader = real_test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "access.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "#import \"core/field\" as *\n\n",
                "fn helper %fn OwnerBox i32 i32 \\v:\n",
                "    let owner %i32 get v \"owner\";\n",
                "    owner\n",
            ),
        );
        assert!(
            capabilities.allows_owner_aggregate_field_boundary(),
            "field accessor after let/type annotation is still prefix call-head evidence"
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("OwnerBox"),
            "field initializer evidence must not grant owner aggregate constructor capability"
        );
    }

    #[test]
    fn owner_aggregate_boundary_rejects_unrelated_get_call_head() {
        let loader = real_test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "query.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "#import \"alloc/collections/vec/query/get\" as *\n\n",
                "fn helper %fn void i32 \\void:\n",
                "    get items 0\n",
            ),
        );
        assert!(
            !capabilities.allows_owner_aggregate_field_boundary(),
            "ordinary get helpers imported from non-field modules are not owner field evidence"
        );
    }

    #[test]
    fn owner_aggregate_boundary_accepts_field_alias_import_call_head() {
        let loader = real_test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "storage.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "#import \"core/field\" as f\n\n",
                "fn helper %fn OwnerBox i32 i32 \\v:\n",
                "    f::get v \"owner\"\n",
            ),
        );
        assert!(
            capabilities.allows_owner_aggregate_field_boundary(),
            "core/field alias calls are owner aggregate field source evidence"
        );
    }

    #[test]
    fn owner_aggregate_boundary_accepts_field_merge_import_call_head() {
        let loader = real_test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "mutation.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "#import \"core/field\" as @merge\n\n",
                "fn helper %fn OwnerBox i32 i32 \\v:\n",
                "    get v \"owner\"\n",
            ),
        );
        assert!(
            capabilities.allows_owner_aggregate_field_boundary(),
            "core/field merge imports expose field accessors as source evidence"
        );
    }

    #[test]
    fn owner_aggregate_boundary_accepts_same_module_struct_constructor_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "mutation", "push.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "pub struct VecReallocRegionError<.T>:\n",
                "    region %RegionToken .T\n",
                "    kind %StdErrorKind\n\n",
                "fn helper <.T> %fn RegionToken .T VecReallocRegionError .T \\region:\n",
                "    VecReallocRegionError<.T> region StdErrorKind::OutOfMemory\n",
            ),
        );
        assert!(
            capabilities.allows_owner_aggregate_constructor_boundary("VecReallocRegionError"),
            "same-module struct definitions must not shadow their constructor evidence"
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("RegionToken"),
            "owner aggregate constructor evidence remains tied to the constructed aggregate name"
        );
    }

    #[test]
    fn owner_aggregate_boundary_does_not_share_unrelated_constructor_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "diag", "safe_constructor_user.nepl"],
        ));
        let capabilities =
            load_source_capabilities(&loader, path, "fn helper %fn void Diag \\void:\n    Diag 1\n");
        assert!(
            capabilities.allows_owner_aggregate_constructor_boundary("Diag"),
            "compiler-owned constructor evidence must be attached to the observed constructor name"
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("Vec"),
            "unrelated constructor evidence must not authorize owner-backed aggregate constructors"
        );
    }

    #[test]
    fn owner_aggregate_boundary_requires_constructor_call_head() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "diag", "argument_value_user.nepl"],
        ));
        let capabilities =
            load_source_capabilities(&loader, path, "fn helper %fn void i32 \\void:\n    consume Diag\n");
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("Diag"),
            "uppercase values used as arguments are not constructor boundary evidence"
        );
    }

    #[test]
    fn owner_aggregate_boundary_ignores_qualified_enum_variant_constructors() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "result_user.nepl"],
        ));
        let capabilities =
            load_source_capabilities(&loader, path, "fn helper %fn void i32 \\void:\n    Result::Ok 1\n");
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("Ok"),
            "qualified enum variants are not owner-backed aggregate constructor evidence"
        );
        assert!(
            !capabilities.allows_owner_aggregate_field_boundary(),
            "qualified enum variants are not owner-token field projection evidence"
        );
    }

    #[test]
    fn owner_aggregate_boundary_ignores_same_module_enum_variant_constructors() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "result_local_user.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "enum LocalResult:\n",
                "    Ok %i32\n\n",
                "fn helper %fn void LocalResult \\void:\n",
                "    Ok 1\n",
            ),
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("Ok"),
            "same-module enum variants are not owner-backed aggregate constructor evidence"
        );
        assert!(
            !capabilities.allows_owner_aggregate_field_boundary(),
            "same-module enum variants are not owner-token field projection evidence"
        );
    }

    #[test]
    fn owner_aggregate_boundary_rejects_user_source_even_with_evidence() {
        let loader = real_test_loader();
        let path = canonicalize_path(&path_from_segments("C:/nepl-test/user", &["vec_like.nepl"]));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "#import \"core/field\" as field\n\n",
                "fn helper %fn OwnerBox i32 i32 \\v:\n",
                "    field::get v \"owner\"\n",
            ),
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("Vec"),
            "aggregate constructor evidence outside configured stdlib must not grant capability"
        );
        assert!(
            !capabilities.allows_owner_aggregate_field_boundary(),
            "field accessor evidence outside configured stdlib must not grant capability"
        );
    }

    #[test]
    fn owner_aggregate_boundary_ignores_shadowed_helper_names() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "collections", "vec", "safe_shadow.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn get %fn void i32 \\void:\n    1\n\nfn helper %fn void i32 \\void:\n    get\n",
        );
        assert!(
            !capabilities.allows_owner_aggregate_constructor_boundary("Get"),
            "same-module safe helper names are not owner aggregate boundary evidence"
        );
        assert!(
            !capabilities.allows_owner_aggregate_field_boundary(),
            "same-module safe helper names are not owner field boundary evidence"
        );
    }

    #[test]
    fn compiler_memory_type_definitions_use_source_shape_not_raw_boundary_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "types.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "pub struct MemPtr<.T>:\n",
                "    raw %i32\n\n",
                "pub struct RegionToken<.T>:\n",
                "    raw %i32\n",
                "    size %i32\n",
            ),
        );

        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "compiler-owned memory type definitions are not raw operation authority"
        );
        assert!(capabilities.allows_compiler_memory_type_definition(
            crate::source_map::CompilerMemoryType::RawPointer
        ));
        assert!(capabilities.allows_compiler_memory_type_definition(
            crate::source_map::CompilerMemoryType::OwnerToken
        ));
    }

    #[test]
    fn cached_memory_type_capabilities_follow_the_current_stdlib_root() {
        let outer = test_loader();
        let inner = Loader::new(outer.stdlib_root.join("nested"));
        let path = canonicalize_path(&inner.stdlib_root.join("core/mem/types.nepl"));
        let source = LoaderSource::new(concat!(
            "#no_prelude\n",
            "pub struct MemPtr<.T>:\n    raw %i32\n",
            "pub struct RegionToken<.T>:\n    raw %i32\n    size %i32\n",
        ));
        let read = |loader: &Loader, cache: &mut LoaderSessionCache, file| {
            loader
                .parse_provider_module_with_session_cache(
                    &path, file, &source, Vec::new(), Some(cache),
                )
                .unwrap()
        };
        for loaders in [[&outer, &inner, &outer], [&inner, &outer, &inner]] {
            let mut cache = LoaderSessionCache::new("shared");
            for (i, loader) in loaders.into_iter().enumerate() {
                let file = FileId(11 + i as u32);
                let (module, capabilities) = read(loader, &mut cache, file);
                let fresh = read(loader, &mut LoaderSessionCache::new("shared"), file);
                assert_eq!(module, fresh.0);
                assert_eq!(capabilities, fresh.1);
                for ty in [CompilerMemoryType::RawPointer, CompilerMemoryType::OwnerToken] {
                    assert_eq!(
                        capabilities.allows_compiler_memory_type_definition(ty),
                        loader.stdlib_root == inner.stdlib_root,
                    );
                }
            }
            assert_eq!(cache.stats().parsed_module_hits, 2);
            assert_eq!(cache.stats().parsed_module_stores, 1);
        }
    }

    #[test]
    fn compiler_memory_type_definition_requires_canonical_core_mem_types_path() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "fake_types.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "pub struct MemPtr<.T>:\n",
                "    raw %i32\n\n",
                "pub struct RegionToken<.T>:\n",
                "    raw %i32\n",
                "    size %i32\n",
            ),
        );

        assert!(!capabilities.allows_compiler_memory_type_definition(
            crate::source_map::CompilerMemoryType::RawPointer
        ));
        assert!(!capabilities.allows_compiler_memory_type_definition(
            crate::source_map::CompilerMemoryType::OwnerToken
        ));
    }

    #[test]
    fn actual_core_mem_types_expose_both_compiler_memory_type_capabilities() {
        let loader = real_test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "types.nepl"],
        ));
        let src = read_file_to_string(&path).expect("read core/mem/types.nepl");
        let capabilities = load_source_capabilities(&loader, path, &src);

        assert!(capabilities.allows_compiler_memory_type_definition(
            crate::source_map::CompilerMemoryType::RawPointer
        ));
        assert!(capabilities.allows_compiler_memory_type_definition(
            crate::source_map::CompilerMemoryType::OwnerToken
        ));
    }

    #[test]
    fn imported_region_token_span_keeps_owner_token_capability() {
        let mut loader = real_test_loader();
        let loaded = loader
            .load_inline(
                PathBuf::from("region_token_span_probe.nepl"),
                String::from("#import \"core/mem\" as *\n"),
            )
            .expect("load core/mem import");
        let region_token = loaded
            .module
            .root
            .items
            .iter()
            .find_map(|stmt| match stmt {
                Stmt::StructDef(def) if def.name.name == "RegionToken" => Some(def),
                _ => None,
            })
            .expect("RegionToken struct is imported");

        assert!(loaded
            .source_map
            .compiler_memory_type_definition_allowed_at(
                region_token.name.span,
                crate::source_map::CompilerMemoryType::OwnerToken,
            ));
    }

    #[test]
    fn compiler_memory_type_definition_requires_configured_stdlib_source_path() {
        let loader = test_loader();
        let path = canonicalize_path(&PathBuf::from("C:/nepl-user/types.nepl"));
        let capabilities =
            load_source_capabilities(&loader, path, "pub struct MemPtr<.T>:\n    raw %i32\n");

        assert!(!capabilities.allows_compiler_memory_type_definition(
            crate::source_map::CompilerMemoryType::RawPointer
        ));
    }

    #[test]
    fn compiler_memory_type_definition_requires_exact_struct_shape() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "future_types.nepl"],
        ));
        let capabilities =
            load_source_capabilities(&loader, path, "pub struct MemPtr<.T>:\n    raw %u8\n");

        assert!(!capabilities.allows_compiler_memory_type_definition(
            crate::source_map::CompilerMemoryType::RawPointer
        ));
    }

    #[test]
    fn raw_memory_boundary_ignores_shadowed_parameter_names() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "safe_shadow.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn i32 i32 \\mem_ptr_addr:\n    mem_ptr_addr\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "parameter names that match raw helpers are not source evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_ignores_shadowed_qualified_parameter_names() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "safe_qualified_shadow.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn i32 i32 \\raw:\n    raw::load_i32 1\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "qualified raw helper-looking symbols with a shadowed qualifier are not source evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_ignores_shadowed_local_names() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "safe_local_shadow.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn void i32 \\void:\n    let alloc_raw %i32 1;\n    alloc_raw\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Alloc),
            "local names that match raw owner helpers are not source evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_ignores_same_module_safe_helper_names() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "safe_module_shadow.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn load_i32 %fn void i32 \\void:\n    1\n\nfn helper %fn void i32 \\void:\n    load_i32\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "same-module safe definitions with raw helper names are not source evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_ignores_impl_method_raw_helper_names() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "safe_impl_method_shadow.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "impl i32:\n",
                "    fn load_i32 %fn void i32 \\void:\n",
                "        load_i32\n",
            ),
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "impl method names that match raw helpers are not source evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_accepts_same_name_raw_helper_wrapper_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "pointer", "scalar.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "pub fn load_u8 %fn MemPtr u8 Option i32 \\p:\n    load_u8 mem_ptr_addr p\n",
        );
        assert!(
            capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::LoadU8),
            "a raw helper wrapper must be allowed to prove its own raw primitive call"
        );
        assert!(
            !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "load_u8 evidence must not grant generic typed load authority"
        );
    }

    #[test]
    fn raw_memory_boundary_accepts_raw_helper_call_in_constructor_payload() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "pointer", "scalar.nepl"],
        ));
        let src = "pub fn load_u8 %fn MemPtr u8 Option i32 \\p:\n    let raw %i32 mem_ptr_addr p;\n    Option<i32>::Some load_u8 raw\n";
        let capabilities = load_source_capabilities(&loader, path, src);
        let call_start = src.rfind("load_u8 raw").expect("raw helper call") as u32;
        let call_span = Span::new(FileId(0), call_start, call_start + "load_u8".len() as u32);
        let unrelated_span = Span::new(FileId(0), call_span.end + 1, call_span.end + 8);
        assert!(
            capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::LoadU8),
            "a raw primitive call used as a constructor payload must remain source evidence"
        );
        assert!(
            capabilities.allows_raw_memory_operation_boundary_at(RawMemoryOp::LoadU8, call_span),
            "source proof must attach raw operation authority to the raw helper call site"
        );
        assert!(
            !capabilities
                .allows_raw_memory_operation_boundary_at(RawMemoryOp::LoadU8, unrelated_span),
            "raw operation authority must not spread to another span in the same file"
        );
        assert!(
            !capabilities.allows_raw_memory_operation_boundary_at(RawMemoryOp::Load, call_span),
            "load_u8 call-site evidence must stay distinct from generic typed load evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_accepts_proven_top_level_raw_helper_call_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "allocator.nepl"],
        ));
        let src = concat!(
            "pub fn alloc_raw %fn i32 i32 \\size:\n",
            "    mem_grow size\n",
            "\n",
            "pub fn __nepl_rt_alloc %fn i32 i32 \\size:\n",
            "    alloc_raw size\n",
        );
        let capabilities = load_source_capabilities(&loader, path, src);
        let call_start = src.rfind("alloc_raw size").expect("raw helper call") as u32;
        let call_span = Span::new(FileId(0), call_start, call_start + "alloc_raw".len() as u32);
        assert!(
            capabilities.allows_raw_memory_operation_boundary_at(RawMemoryOp::Alloc, call_span),
            "a top-level raw helper call is evidence only after the target helper has source evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_rejects_unproven_top_level_raw_helper_call_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "allocator.nepl"],
        ));
        let src = concat!(
            "pub fn alloc_raw %fn i32 i32 \\_size:\n",
            "    0\n",
            "\n",
            "pub fn __nepl_rt_alloc %fn i32 i32 \\size:\n",
            "    alloc_raw size\n",
        );
        let capabilities = load_source_capabilities(&loader, path, src);
        let call_start = src.rfind("alloc_raw size").expect("raw helper call") as u32;
        let call_span = Span::new(FileId(0), call_start, call_start + "alloc_raw".len() as u32);
        assert!(
            !capabilities.allows_raw_memory_operation_boundary_at(RawMemoryOp::Alloc, call_span),
            "a top-level raw helper name without source evidence must not prove a raw call site"
        );
    }

    #[test]
    fn raw_memory_boundary_rejects_local_shadow_inside_same_name_raw_helper() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "pointer", "scalar.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "pub fn load_u8 %fn void i32 \\void:\n    let load_u8 %i32 1;\n    load_u8 0\n",
        );
        assert!(
            !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "local shadowing inside a same-name raw helper must still reject raw evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_requires_raw_operation_call_head() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "raw_operation_argument.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn void i32 \\void:\n    consume load_i32\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "raw helper values used as non-call arguments are not raw operation evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_requires_raw_structural_call_head() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["future", "raw_structural_argument.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn void i32 \\void:\n    consume mem_ptr_addr\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "raw address helper values used as non-call arguments are not structural boundary evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_accepts_raw_helper_definition_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "allocator.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "pub fn alloc_raw %fn i32 i32 \\size:\n",
                "    mem_grow size\n",
            ),
        );
        assert!(
            capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Alloc),
            "allocator growth evidence must grant allocation boundary capability"
        );
        assert!(
            capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::MemoryGrow),
            "raw helper implementation keeps exact operation evidence from its body"
        );
        assert!(!capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Store));
    }

    #[test]
    fn raw_memory_boundary_requires_composite_realloc_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "allocator.nepl"],
        ));
        let incomplete = load_source_capabilities(
            &loader,
            path.clone(),
            concat!(
                "pub fn alloc_raw %fn i32 i32 \\size:\n",
                "    mem_grow size\n",
                "\n",
                "pub fn realloc_raw %fn i32 fn i32 fn i32 i32 \\_ptr\\_old_size\\new_size:\n",
                "    alloc_raw new_size\n",
            ),
        );
        assert!(
            !incomplete.allows_raw_memory_operation_boundary(RawMemoryOp::Realloc),
            "realloc boundary must not be proven by allocation-only source evidence"
        );

        let complete = load_source_capabilities(
            &loader,
            path,
            concat!(
                "pub fn alloc_raw %fn i32 i32 \\size:\n",
                "    mem_grow size\n",
                "\n",
                "pub fn dealloc_raw %fn i32 fn i32 unit \\ptr\\size:\n",
                "    store_i32 ptr size\n",
                "\n",
                "pub fn realloc_raw %fn i32 fn i32 fn i32 i32 \\ptr\\old_size\\new_size:\n",
                "    let next %i32 alloc_raw new_size\n",
                "    dealloc_raw ptr old_size\n",
                "    next\n",
            ),
        );
        assert!(
            complete.allows_raw_memory_operation_boundary(RawMemoryOp::Realloc),
            "realloc boundary requires both allocation and deallocation source evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_keeps_raw_helper_body_evidence_function_scoped() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "allocator.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            concat!(
                "pub fn alloc_raw %fn i32 i32 \\size:\n",
                "    fn nested %fn i32 i32 \\ptr:\n",
                "        load_i32 ptr\n",
                "    size\n",
            ),
        );
        assert!(
            !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Alloc),
            "raw evidence in a nested function must not grant the outer raw helper name operation"
        );
        assert!(
            capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "nested raw helper body still contributes exact module-level operation evidence"
        );
        assert!(!capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Store));
    }

    #[test]
    fn raw_memory_boundary_does_not_promote_address_view_helper_to_operation_definition() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "pointer", "scalar.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn load_i32 %fn MemPtr i32 i32 \\ptr:\n    mem_ptr_addr ptr\n",
        );
        assert!(
            capabilities.allows_raw_address_view_boundary(),
            "raw address helper evidence must still prove address-view use"
        );
        assert!(
            !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "raw address view evidence alone must not prove a raw memory load helper body"
        );
    }

    #[test]
    fn raw_memory_boundary_rejects_owner_constructor_helper_as_address_view_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "pointer", "region.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn MemPtr i32 RegionToken i32 \\ptr:\n    region_new ptr 4\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_address_view_boundary()
                && !capabilities.allows_raw_address_alias_boundary()
                && capabilities.allows_owner_token_construct_boundary(),
            "owner-token helper calls prove owner-token construction authority, not representation, raw-address-view, or generic alias authority"
        );
    }

    #[test]
    fn raw_memory_boundary_accepts_restricted_constructor_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "internal.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn i32 MemPtr i32 \\raw:\n    MemPtr raw\n",
        );
        assert!(
            capabilities.allows_raw_memory_structural_boundary(),
            "compiler-owned restricted constructors are raw boundary evidence"
        );
        assert!(!capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load));
    }

    #[test]
    fn raw_memory_boundary_accepts_raw_address_helper_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "internal.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn MemPtr i32 i32 \\ptr:\n    mem_ptr_addr ptr\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && capabilities.allows_raw_address_view_boundary(),
            "raw address helper calls prove raw-address-view use, not representation access"
        );
        assert!(!capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load));
    }

    #[test]
    fn raw_memory_boundary_accepts_raw_address_alias_helper_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "internal.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn i32 MemPtr i32 \\raw:\n    mem_ptr_wrap raw\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_address_view_boundary()
                && capabilities.allows_raw_address_alias_boundary(),
            "raw address alias helpers prove alias authority, not view or representation access"
        );
        assert!(!capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load));
    }

    #[test]
    fn raw_memory_boundary_rejects_checked_owner_helper_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "string", "builder", "reserve.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn i32 Result RegionToken u8 str \\n:\n    alloc_region<u8> n\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_address_view_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Alloc),
            "checked owner helper calls are safe API usage, not raw boundary evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_accepts_raw_address_intrinsic_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["alloc", "string", "storage.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn i32 str \\raw:\n    #intrinsic \"str_from_addr_unchecked\" raw\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && capabilities.allows_raw_address_view_boundary(),
            "compiler-owned raw address intrinsics are raw-address-view evidence"
        );
    }

    #[test]
    fn raw_memory_boundary_rejects_user_source_even_with_raw_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&path_from_segments(
            "C:/nepl-test/user",
            &["core", "mem", "raw.nepl"],
        ));
        let capabilities = load_source_capabilities(
            &loader,
            path,
            "fn helper %fn i32 i32 \\ptr:\n    load_i32 ptr\n",
        );
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "raw helper evidence outside configured stdlib must not grant capability"
        );
    }

    #[test]
    fn raw_memory_boundary_rejects_candidate_suffix_without_evidence() {
        let loader = test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &["core", "mem", "raw.nepl"],
        ));
        let capabilities =
            load_source_capabilities(&loader, path, "fn helper %fn void i32 \\void:\n    1\n");
        assert!(
            !capabilities.allows_raw_memory_structural_boundary()
                && !capabilities.allows_raw_memory_operation_boundary(RawMemoryOp::Load),
            "configured stdlib source without source evidence must not receive capability"
        );
    }

    #[test]
    fn raw_memory_boundary_rejects_same_suffix_outside_configured_stdlib() {
        let loader = test_loader();
        let path = canonicalize_path(&path_from_segments(
            "C:/nepl-test/stdlib2",
            &["core", "mem", "raw.nepl"],
        ));
        assert!(
            !loader.configured_stdlib_source_path(&path),
            "raw memory boundary must not be granted by prefix-like path text: {:?}",
            path
        );
    }

    #[cfg(windows)]
    #[test]
    fn configured_stdlib_source_path_accepts_virtual_child_under_existing_windows_root() {
        let loader = real_test_loader();
        let path = canonicalize_path(&stdlib_path(
            &loader.stdlib_root,
            &[
                "alloc",
                "collections",
                "owner_box",
                "virtual_field_alias.nepl",
            ],
        ));
        assert!(
            !path.exists(),
            "this regression must use a virtual child path under an existing stdlib root"
        );
        assert!(
            loader.configured_stdlib_source_path(&path),
            "virtual stdlib child paths must compare equal to the configured stdlib root prefix: {:?}",
            path
        );
    }
}
