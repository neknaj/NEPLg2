extern crate alloc;

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use crate::hir::{FuncRef, HirFunction};

use super::hir_definition_index::HirDefinitionIndex;
use super::lower_raw_memory::CalleeEffects;
use super::memory_definition::MemoryDefinitions;
use super::scalar_definition::ScalarDefinitions;

pub(super) struct HirCoverageModuleIndex<'a> {
    definitions: &'a HirDefinitionIndex<'a>,
    callable_names: BTreeSet<&'a str>,
}

impl<'a> HirCoverageModuleIndex<'a> {
    pub(super) fn new(definitions: &'a HirDefinitionIndex<'a>) -> Self {
        let module = definitions.module;
        let mut callable_names = BTreeSet::new();
        for function in &module.functions {
            callable_names.insert(function.name.as_str());
            callable_names.insert(function.origin_name.as_str());
        }
        for extern_fn in &module.externs {
            callable_names.insert(extern_fn.local_name.as_str());
        }

        Self {
            definitions,
            callable_names,
        }
    }
}

pub(super) struct HirCoverageContext<'a> {
    module_index: &'a HirCoverageModuleIndex<'a>,
    local_scopes: Vec<BTreeSet<String>>,
}

impl<'a> HirCoverageContext<'a> {
    pub(super) fn new(
        function: &HirFunction,
        module_index: &'a HirCoverageModuleIndex<'a>,
    ) -> Self {
        let mut root_scope = BTreeSet::new();
        for param in &function.params {
            root_scope.insert(param.name.clone());
        }

        Self {
            module_index,
            local_scopes: alloc::vec![root_scope],
        }
    }

    pub(super) fn callee_effects(&self) -> &CalleeEffects<'a> {
        &self.module_index.definitions.callee_effects
    }

    pub(super) fn scalars(&self) -> &ScalarDefinitions<'a> {
        &self.module_index.definitions.scalars
    }

    pub(super) fn memory(&self) -> &MemoryDefinitions<'a> {
        &self.module_index.definitions.memory
    }

    pub(super) fn push_scope(&mut self) {
        self.local_scopes.push(BTreeSet::new());
    }

    pub(super) fn pop_scope(&mut self) {
        self.local_scopes.pop();
    }

    pub(super) fn declare_local(&mut self, name: &str) {
        if let Some(scope) = self.local_scopes.last_mut() {
            scope.insert(String::from(name));
        }
    }

    pub(super) fn var_is_callable_value_reference(&self, name: &str) -> bool {
        !self.local_defined(name) && self.module_index.callable_names.contains(name)
    }

    pub(super) fn function(&self, callee: &FuncRef) -> Option<&'a HirFunction> {
        self.module_index.definitions.functions.function(callee)
    }

    pub(super) fn call_is_explicit_drop(&self, callee: &FuncRef) -> bool {
        self.module_index.definitions.drop_calls.call_is_explicit_drop(callee)
    }

    fn local_defined(&self, name: &str) -> bool {
        self.local_scopes
            .iter()
            .rev()
            .any(|scope| scope.contains(name))
    }
}
