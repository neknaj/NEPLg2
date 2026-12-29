//! 直前のコンパイルで検査した Resource IR と、その入力が確定した時点の型表。
//! セッションに閉じた位置と型番号を含むため、.neplproof との相互変換は行わない。

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use super::{
    BuildProfile, CompileStageRecorder, CompileTarget, CoreError, PublicInterfaceArtifactInputs,
    ResourceSummaryCacheNamespaceKey, ResourceSummaryProofArtifactCacheOptions,
    ResourceSummaryValueCacheActivation,
};
use crate::resource::{
    ResourceBorrowDiagnostic, ResourceCheckDiagnostic, ResourceDropElaborationPlan,
    ResourceEffectBoundaryDiagnostic, ResourceFunction, ResourceModule, ResourceOwnerDiagnostic,
    ResourceSummaryProofArtifactHeader, ResourceSummaryValueCache, ResourceSummaryValueCacheContext,
};
use crate::source_map::{SourceCapabilities, SourceMap, SourcePath};
use crate::span::FileId;
use crate::typecheck::{BodyPrefixStats, BodySession, CheckedBodies, TypedPublicSignatureTable};
use crate::types::TypeCtx;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResourceGenerationStats {
    pub cold: usize,
    pub hits: usize,
    pub misses: usize,
    pub checks: usize,
    pub stores: usize,
    pub bypasses: usize,
    pub failures: usize,
    pub invalidations: usize,
    /// 型検査と Resource IR の再利用前に、同じ依存関係であることを識別子で確認した回数。
    pub dependency_snapshot_hits: usize,
    /// 識別子を共有しない入力の照合で実際に調べたファイル数。
    pub file_comparisons: usize,
}

#[derive(Debug, Default)]
pub(crate) struct GenerationCache {
    current: Option<Box<Generation>>,
    pending_bodies: Option<Box<CheckedBodies>>,
    body_stats: BodyPrefixStats,
    phase: Phase,
    stats: ResourceGenerationStats,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Preparing,
    Checked,
    Reused,
}

impl ResourceSummaryValueCache {
    pub fn body_prefix_stats(&self) -> BodyPrefixStats {
        let mut stats = self.generation.body_stats;
        if let Some(bodies) = self.generation.current.as_ref().and_then(|g| g.bodies.as_ref()) {
            bodies.count_retained(&mut stats);
        }
        stats
    }

    pub fn resource_generation_stats(&self) -> ResourceGenerationStats {
        self.generation.stats
    }

    /// 別の入力から生成済みの出力を取得した場合や、検査に到達しなかった場合に使う。
    pub fn discard_resource_generation(&mut self) {
        self.generation.discard();
    }
}

/// 一度のコンパイルだけを対象にする。破棄計画の適用と Wasm の検証を経た後に公開する。
pub(super) fn in_session<T>(
    cache: Option<&mut ResourceSummaryValueCache>,
    compile: impl FnOnce(Option<&mut ResourceSummaryValueCache>) -> Result<T, CoreError>,
) -> Result<T, CoreError> {
    let Some(cache) = cache else { return compile(None) };
    if cache.stable_entry_collection_enabled() {
        return compile(Some(cache));
    }
    if cache.generation.phase != Phase::Idle {
        cache.generation.discard();
    }
    cache.generation.pending_bodies = None;
    cache.generation.phase = Phase::Preparing;
    let result = compile(Some(&mut *cache));
    let generation = &mut cache.generation;
    let candidate = generation.pending_bodies.take().filter(|bodies| bodies.complete());
    if result.is_err() {
        generation.stats.failures += 1;
        generation.discard();
    } else {
        if matches!(generation.phase, Phase::Checked | Phase::Reused) {
            if let Some(current) = generation.current.as_mut() {
                current.bodies = candidate;
                if let Some(bodies) = &current.bodies {
                    if bodies.reused {
                        generation.body_stats.hits += 1;
                    } else {
                        generation.body_stats.stores += 1;
                    }
                }
            }
        }
        match generation.phase {
            Phase::Checked => generation.stats.stores += 1,
            Phase::Reused => generation.stats.hits += 1,
            Phase::Preparing | Phase::Idle => generation.discard(),
        }
    }
    generation.phase = Phase::Idle;
    result
}

#[derive(Clone, Copy)]
pub(super) struct Scope<'a> {
    pub namespace: &'a ResourceSummaryCacheNamespaceKey,
    pub header: ResourceSummaryProofArtifactHeader,
    pub signatures: &'a TypedPublicSignatureTable,
    pub root: FileId,
    pub sources: &'a SourceMap,
}

#[derive(Debug)]
struct File {
    path: String,
    source: Option<String>,
    capabilities: SourceCapabilities,
    imports: BTreeMap<String, SourcePath>,
}

#[derive(Debug)]
struct Generation {
    bodies: Option<Box<CheckedBodies>>,
    namespace: ResourceSummaryCacheNamespaceKey,
    header: ResourceSummaryProofArtifactHeader,
    signatures: TypedPublicSignatureTable,
    root: FileId,
    #[cfg(target_has_atomic = "ptr")]
    edit_dependencies: Option<alloc::sync::Arc<FileId>>,
    files: Vec<File>,
    functions: Vec<ResourceFunction>,
    entry: Option<String>,
    types: TypeCtx,
    gates: Gates,
}

/// 各検査から得た診断列と、初期化検査から導いた破棄計画を保持する。
/// effect の診断は権限による除外を適用する前の列である。
#[derive(Debug)]
pub(super) struct Gates {
    pub cells: Vec<ResourceCheckDiagnostic>,
    pub drops: ResourceDropElaborationPlan,
    pub borrows: Vec<ResourceBorrowDiagnostic>,
    pub effects: Vec<ResourceEffectBoundaryDiagnostic>,
    pub owners: Vec<ResourceOwnerDiagnostic>,
}

impl Generation {
    fn matches(
        &mut self,
        scope: Scope<'_>,
        module: &ResourceModule,
        types: &TypeCtx,
        stats: &mut ResourceGenerationStats,
    ) -> bool {
        // lowering は文字列で指定したフィールドを位置に変換し、coverage が今回の HIR と照合する。
        // 以後の検査が参照するのは関数列と型表である。フィールドの追加時は依存性を再確認する。
        let ResourceModule { functions, entry, string_literals: _ } = module;
        if self.root != scope.root
            || &self.namespace != scope.namespace
            || self.header != scope.header
            || &self.signatures != scope.signatures
            || &self.entry != entry
            || &self.functions != functions
            || !types.same_codegen_types(&self.types)
        {
            return false;
        }
        self.same_files(scope.sources, stats)
    }

    fn same_files(&mut self, sources: &SourceMap, stats: &mut ResourceGenerationStats) -> bool {
        // 異なる構文木からも同じファイル集合を得られる。その場合は内容を直接照合する。
        #[cfg(target_has_atomic = "ptr")]
        if self.edit_dependencies.as_ref().zip(sources.edit_dependencies(self.root))
            .is_some_and(|(prior, current)| alloc::sync::Arc::ptr_eq(prior, current))
        {
            stats.dependency_snapshot_hits += 1;
            return true;
        }
        let mut files = sources.resource_files();
        let same = self.files.iter().all(|old| {
            files.next().is_some_and(|(path, text, capabilities, imports)| {
                stats.file_comparisons += 1;
                old.path == path && &old.capabilities == capabilities && &old.imports == imports
                    && old.source.as_deref().is_none_or(|source| source == text)
            })
        }) && files.next().is_none();
        // 入口の再読込で同じ依存先を得た場合、全件の一致を確かめてから
        // 新しい識別子を採用する。次の照合と以後の本文編集で再走査を省ける。
        #[cfg(target_has_atomic = "ptr")]
        if same {
            if let Some(id) = sources.edit_dependencies(self.root) {
                self.edit_dependencies = Some(id.clone());
            }
        }
        same
    }
}

impl GenerationCache {
    /// 前回の型検査結果を参照できるのは、同一条件のセッションでソースを直接処理する場合に限る。
    /// ルートの差分と宣言表は全宣言を登録した後で照合する。
    pub(super) fn body_session<'a>(
        &'a mut self,
        root: FileId,
        sources: &SourceMap,
        target: CompileTarget,
        profile: BuildProfile,
        test_mode: bool,
        interfaces: &PublicInterfaceArtifactInputs<'_>,
        proof: &ResourceSummaryProofArtifactCacheOptions<'_>,
        recorder: &'a mut CompileStageRecorder<'_>,
    ) -> Option<BodySession<'a>> {
        if !self.preparing()
            || proof.value_cache_activation != ResourceSummaryValueCacheActivation::Always
            || proof.preseed_artifact_bytes.is_some() || proof.stdlib_content_hash.is_none()
            || interfaces.dependency_public_surface_hash.is_none()
            || !interfaces.materialized_public_surfaces.is_empty()
            || !interfaces.neplobj_direct_call_fragments.is_empty()
            || !interfaces.neplobj_direct_call_export_requests.is_empty()
            || sources.capabilities(root) != SourceCapabilities::none()
        {
            return None;
        }
        if let Some(artifact) = proof.preseed_artifact {
            if artifact.counts().total_entries() != 0 || self.current.as_ref()?.header != artifact.header() {
                return None;
            }
        }
        let start = recorder.start();
        self.pending_bodies = self.current.as_mut().and_then(|prior| {
            let bodies = prior.bodies.take()?;
            (prior.root == root && prior.namespace.target == target
                && prior.namespace.profile == profile && prior.namespace.test_mode == test_mode
                && prior.namespace.dependency_public_surface_hash == interfaces.dependency_public_surface_hash
                && prior.header.stdlib_content_hash == proof.stdlib_content_hash
                && prior.same_files(sources, &mut self.stats)).then_some(bodies)
        });
        recorder.finish("typecheck_body_sources", start);
        Some(BodySession {
            slot: &mut self.pending_bodies,
            stats: &mut self.body_stats,
            timings: recorder.timings.as_deref_mut().zip(recorder.now_ms),
        })
    }

    pub(super) fn body_retention_target(
        &mut self,
    ) -> Option<(usize, &mut Vec<crate::hir::HirFunction>)> {
        self.pending_bodies.as_deref_mut().map(CheckedBodies::retention_target)
    }

    pub(super) fn preparing(&self) -> bool {
        self.phase == Phase::Preparing
    }

    fn discard(&mut self) {
        if self.current.take().is_some() {
            self.stats.invalidations += 1;
        }
    }

    pub(super) fn lookup(
        &mut self,
        scope: Option<Scope<'_>>,
        module: &ResourceModule,
        types: &TypeCtx,
    ) -> Option<&Gates> {
        if self.phase != Phase::Preparing {
            self.discard();
            return None;
        }
        match (scope, self.current.as_deref_mut()) {
            (None, _) => self.stats.bypasses += 1,
            (Some(_), None) => self.stats.cold += 1,
            (Some(scope), Some(prior)) => {
                if prior.matches(scope, module, types, &mut self.stats) {
                    self.phase = Phase::Reused;
                    return self.current.as_deref().map(|checked| &checked.gates);
                }
                self.stats.misses += 1;
            }
        }
        self.stats.checks += 1;
        self.discard();
        None
    }

    pub(super) fn stage(
        &mut self,
        scope: Scope<'_>,
        context: ResourceSummaryValueCacheContext,
        module: ResourceModule,
        types: &TypeCtx,
        gates: Gates,
    ) {
        if self.phase != Phase::Preparing {
            return;
        }
        let files = context.into_source_files().zip(scope.sources.resource_files())
            .map(|((id, path, source, capabilities), (_, _, _, imports))| {
                // 権限を証明するファイルでは本文も権限の一部となる。
                // 依存先と異なり、権限を持たない編集対象の本文は新しい IR と型表で検査する。
                let retain = id != scope.root || capabilities != SourceCapabilities::none();
                File { path, source: retain.then_some(source), capabilities, imports: imports.clone() }
            }).collect();
        let ResourceModule { functions, entry, string_literals: _ } = module;
        self.current = Some(Box::new(Generation {
            bodies: None,
            namespace: scope.namespace.clone(),
            header: scope.header,
            signatures: scope.signatures.clone(),
            root: scope.root,
            #[cfg(target_has_atomic = "ptr")]
            edit_dependencies: scope.sources.edit_dependencies(scope.root).cloned(),
            files,
            functions,
            entry,
            types: types.clone(),
            gates,
        }));
        self.phase = Phase::Checked;
    }
}
