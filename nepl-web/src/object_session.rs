//! 同じコンパイラに同梱した標準ライブラリの再公開と定義元を対応付ける。

use std::collections::{BTreeMap, BTreeSet};

use nepl_core::artifact::{
    NeplObjDirectCallFragmentArtifact, NeplObjDirectCallFragmentExportRequest,
    NeplObjDirectCallFragmentLookupProbe, NeplObjDirectCallFragmentStore,
};
use nepl_core::loader::NeplMetaDependencyEdgePreTypecheckProbe as Edge;
use nepl_core::typecheck::{
    MaterializedPublicSurfaceInput, PublicSurfaceShape, TypedPublicSurfaceTable,
};
use nepl_core::{BuildProfile, CompileTarget};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Context {
    source: u64,
    dependencies: u64,
    policy: u64,
}

fn context(edge: &Edge) -> Option<Context> {
    Some(Context {
        source: edge.target_source_key_hash,
        dependencies: edge.dependency_public_surface_hash,
        policy: edge.target_source_capability_policy_set_hash?,
    })
}

#[derive(Debug, Default)]
pub(super) struct ObjectSession {
    pub(super) code: nepl_core::codegen_wasm::WasmCodeCache,
    pub(super) fragments: NeplObjDirectCallFragmentStore,
    // 再公開元を読み込むだけでは定義元の edge は得られない。ソースから全体を
    // 読み込んだ際の情報を、同一の読み出し専用の標準ライブラリに限って使う。
    bundle: Option<u64>,
    sources: BTreeMap<String, Context>,
    origins: BTreeMap<String, BTreeSet<String>>,
}

impl ObjectSession {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn store(&mut self, fragment: &NeplObjDirectCallFragmentArtifact) {
        if self.fragments.store(fragment.clone()).is_err() {
            return;
        }
        let key = fragment.key();
        self.sources.insert(
            key.link_symbol.source_path.clone(),
            Context {
                source: key.target_source_key_hash,
                dependencies: key.dependency_public_surface_hash,
                policy: key.source_capability_policy_hash,
            },
        );
    }

    pub(super) fn may_have_fragment(
        &self,
        edge: &Edge,
        profile: BuildProfile,
        bundle: Option<u64>,
    ) -> bool {
        let available = |key: Context| {
            self.fragments.may_have_fragment_for_probe_context(
                CompileTarget::Wasm,
                profile,
                bundle,
                key.source,
                Some(key.policy),
                key.dependencies,
            )
        };
        context(edge).is_some_and(available)
            || (bundle.is_some()
                && self.bundle == bundle
                && self
                    .origins
                    .get(&edge.target_module_path)
                    .is_some_and(|paths| {
                        paths
                            .iter()
                            .filter_map(|p| self.sources.get(p))
                            .copied()
                            .any(available)
                    }))
    }

    pub(super) fn export_requests(
        &mut self,
        edges: &[Edge],
        surfaces: &[MaterializedPublicSurfaceInput],
        bundle: Option<u64>,
    ) -> Vec<NeplObjDirectCallFragmentExportRequest> {
        let mut requests = Vec::new();
        if self.bundle != bundle {
            self.clear();
            self.bundle = bundle;
        }
        let definitions: BTreeMap<_, _> = edges
            .iter()
            .filter_map(|edge| Some((edge.target_module_path.as_str(), context(edge)?)))
            .collect();
        for surface in surfaces {
            for entry in &surface.table.entries {
                let PublicSurfaceShape::Callable(callable) = &entry.surface else {
                    continue;
                };
                let Some(symbol) = &callable.link_symbol else {
                    continue;
                };
                let Some(&key) = definitions.get(symbol.source_path.as_str()) else {
                    continue;
                };
                if symbol.source_path != surface.module_path {
                    if bundle.is_none() {
                        continue;
                    }
                    self.origins
                        .entry(surface.module_path.clone())
                        .or_default()
                        .insert(symbol.source_path.clone());
                }
                requests.push(NeplObjDirectCallFragmentExportRequest {
                    link_symbol: symbol.clone(),
                    target_source_key_hash: key.source,
                    dependency_public_surface_hash: key.dependencies,
                    source_capability_policy_hash: key.policy,
                });
            }
        }
        requests
    }

    pub(super) fn lookup(
        &mut self,
        edges: &[Edge],
        surfaces: &[MaterializedPublicSurfaceInput],
        profile: BuildProfile,
        bundle: Option<u64>,
    ) -> Vec<NeplObjDirectCallFragmentArtifact> {
        if surfaces.is_empty() || self.fragments.is_empty() {
            return Vec::new();
        }
        // 同じ関数が複数のモジュールを通じて公開される場合も、定義元の
        // ソース、依存関係、権限を用いて一度だけ照合する。
        let mut entries = BTreeMap::new();
        for surface in surfaces {
            for entry in &surface.table.entries {
                let PublicSurfaceShape::Callable(callable) = &entry.surface else {
                    continue;
                };
                let Some(symbol) = &callable.link_symbol else {
                    continue;
                };
                if !self.sources.contains_key(symbol.source_path.as_str()) {
                    continue;
                }
                entries
                    .entry(symbol.source_path.as_str())
                    .or_insert_with(Vec::new)
                    .push(entry.clone());
            }
        }
        let tables = entries
            .into_iter()
            .map(|(path, entries)| (path, TypedPublicSurfaceTable::new(entries)))
            .collect::<Vec<_>>();
        let probes = tables
            .iter()
            .filter_map(|(path, table)| {
                let key = match edges.iter().find(|edge| edge.target_module_path == *path) {
                    Some(edge) => context(edge)?,
                    None if bundle.is_some() && self.bundle == bundle => {
                        *self.sources.get(*path)?
                    }
                    None => return None,
                };
                Some(NeplObjDirectCallFragmentLookupProbe {
                    module_path: path,
                    target_source_key_hash: key.source,
                    source_capability_policy_hash: Some(key.policy),
                    dependency_public_surface_hash: key.dependencies,
                    surface: table,
                })
            })
            .collect::<Vec<_>>();
        self.fragments.matching_direct_call_fragments_for_probes(
            CompileTarget::Wasm,
            profile,
            bundle,
            &probes,
        )
    }
}
