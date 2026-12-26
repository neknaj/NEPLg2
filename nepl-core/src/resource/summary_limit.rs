//! 関数間の解析が収束しない場合に、未確定の要約を後続の検査へ渡さない。

use alloc::string::String;

use crate::span::Span;

use super::model::ResourceModule;
use super::summary_worklist::SummaryWorklist;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceSummaryKind {
    ScalarReturn,
    Initialization,
    CollectionSlot,
    OwnerReturn,
    PointerReturn,
    IdentityReturn,
}

impl ResourceSummaryKind {
    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::ScalarReturn => "integer values returned by",
            Self::Initialization => "memory initialized by",
            Self::CollectionSlot => "collection elements affected by",
            Self::OwnerReturn => "ownership transferred by",
            Self::PointerReturn => "pointer aliases returned by",
            Self::IdentityReturn => "allocation origins returned by",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceSummaryLimit {
    pub kind: ResourceSummaryKind,
    pub function: String,
    pub span: Span,
    pub recomputations: usize,
}

impl SummaryWorklist<'_> {
    /// 解析の上限は待ち行列が空になる前に達した場合だけ報告する。
    pub(super) fn pop_for(
        &mut self,
        module: &ResourceModule,
        kind: ResourceSummaryKind,
    ) -> Result<Option<usize>, ResourceSummaryLimit> {
        #[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
        if FORCED_LIMIT.get() == Some(kind) {
            self.set_max_recomputations_for_test(0);
        }
        self.try_pop().map_err(|limit| {
            let function = &module.functions[limit.function_index];
            ResourceSummaryLimit {
                kind,
                function: function.origin_name.clone(),
                span: function.span,
                recomputations: limit.recomputations,
            }
        })
    }
}

#[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
std::thread_local! {
    static FORCED_LIMIT: core::cell::Cell<Option<ResourceSummaryKind>> = const { core::cell::Cell::new(None) };
}

#[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
pub(crate) fn with_forced_limit<T>(kind: ResourceSummaryKind, run: impl FnOnce() -> T) -> T {
    struct Restore(Option<ResourceSummaryKind>);
    impl Drop for Restore {
        fn drop(&mut self) {
            FORCED_LIMIT.set(self.0);
        }
    }
    let _restore = Restore(FORCED_LIMIT.replace(Some(kind)));
    run()
}

#[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
#[path = "summary_limit_tests.rs"]
mod tests;
