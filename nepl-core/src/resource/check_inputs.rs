//! 一回の静的検査で初期化、effect、所有権の各検査が参照する入力。
//!
//! 依存グラフと fingerprint の有効範囲を、同一の Resource IR、型表、
//! ソース権限を借用する期間に限る。診断と検査結果は各検査が独立に決める。

use crate::types::TypeCtx;

use super::effect::{check_resource_effect_boundaries_typed_with_graph, ResourceEffectBoundaryReport};
use super::initialized::check_resource_initialized_moves_inner;
use super::model::ResourceModule;
use super::owner_entry::check_resource_owner_obligations_inner;
use super::report::{ResourceCheckReport, ResourceOwnerCheckReport};
use super::resource_summary_value_cache::{
    OwnerFingerprintInput, ResourceSummaryValueCache, ResourceSummaryValueCacheContext,
};
use super::summary_dependency::ResourceSummaryDependencyGraph;

pub(crate) struct ResourceCheckInputs<'a> {
    module: &'a ResourceModule,
    types: &'a TypeCtx,
    context: Option<&'a ResourceSummaryValueCacheContext>,
    graph: ResourceSummaryDependencyGraph,
    owner_fingerprints: OwnerFingerprintInput,
}

impl<'a> ResourceCheckInputs<'a> {
    #[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
    pub(crate) fn dependency_inventory_builds() -> usize {
        super::summary_dependency::INVENTORY_BUILDS.get()
    }

    pub(crate) fn new(
        module: &'a ResourceModule,
        types: &'a TypeCtx,
        context: Option<&'a ResourceSummaryValueCacheContext>,
    ) -> Self {
        Self {
            module,
            types,
            context,
            graph: ResourceSummaryDependencyGraph::build(module),
            owner_fingerprints: OwnerFingerprintInput::Compute,
        }
    }

    #[cfg(test)]
    pub(crate) fn initialized(
        &mut self,
        cache: Option<&mut ResourceSummaryValueCache>,
    ) -> ResourceCheckReport {
        self.initialized_with_stages(cache, &mut |_| {})
    }

    pub(crate) fn initialized_with_stages(
        &mut self,
        cache: Option<&mut ResourceSummaryValueCache>,
        checkpoint: &mut dyn FnMut(&'static str),
    ) -> ResourceCheckReport {
        check_resource_initialized_moves_inner(
            self.module,
            self.types,
            &self.graph,
            cache.filter(|_| self.context.is_some()),
            self.context,
            Some(&mut self.owner_fingerprints),
            checkpoint,
        )
    }

    pub(crate) fn effects(&self) -> ResourceEffectBoundaryReport {
        check_resource_effect_boundaries_typed_with_graph(self.module, self.types, &self.graph)
    }

    pub(crate) fn owners(
        self,
        cache: Option<&mut ResourceSummaryValueCache>,
    ) -> ResourceOwnerCheckReport {
        check_resource_owner_obligations_inner(
            self.module,
            self.types,
            &self.graph,
            cache.filter(|_| self.context.is_some()),
            self.context,
            self.owner_fingerprints,
        )
    }
}
