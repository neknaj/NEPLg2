//! 型検査で選択した関数の定義を、現在の HIR と型表から調べる。
//! 索引は同じ HIR と型表を借用する間だけ有効である。変換後の命令、
//! 局所変数の状態、操作の件数、診断は含めない。

use crate::hir::selected_definitions::SelectedDefinitions;
use crate::hir::HirModule;
use crate::types::TypeCtx;

use super::drop_call_identity::DropCallIdentityIndex;
use super::lower_raw_memory::CalleeEffects;
use super::memory_definition::MemoryDefinitions;
use super::scalar_definition::ScalarDefinitions;

pub(crate) struct HirDefinitionIndex<'a> {
    pub(super) module: &'a HirModule,
    pub(super) types: &'a TypeCtx,
    pub(super) functions: SelectedDefinitions<'a>,
    pub(super) drop_calls: DropCallIdentityIndex,
    pub(super) callee_effects: CalleeEffects<'a>,
    pub(super) scalars: ScalarDefinitions<'a>,
    pub(super) memory: MemoryDefinitions<'a>,
}

#[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
std::thread_local! {
    pub(super) static INDEX_BUILDS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

impl<'a> HirDefinitionIndex<'a> {
    pub(crate) fn new(module: &'a HirModule, types: &'a TypeCtx) -> Self {
        #[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
        INDEX_BUILDS.with(|count| count.set(count.get() + 1));
        let functions = SelectedDefinitions::new(module);
        let scalars = ScalarDefinitions::new(&functions, types);
        let memory = MemoryDefinitions::new(module, &functions, types, &scalars);
        Self {
            module,
            types,
            functions,
            drop_calls: DropCallIdentityIndex::new(module),
            callee_effects: CalleeEffects::new(module),
            scalars,
            memory,
        }
    }
}
