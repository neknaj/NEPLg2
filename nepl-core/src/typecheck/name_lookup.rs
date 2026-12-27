use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::ast::Ident;
use crate::ast::Visibility;

use super::env::Binding;
use super::signature::same_function_signature;
use super::syntax_helpers::split_qualified_name;
use super::BlockChecker;

pub(super) fn visible_unqualified(
    imports: &crate::resolve::ImportResolution,
    id: &Ident,
    binding: &Binding,
) -> bool {
    if binding.visibility != Visibility::Pub
        && !imports.same_module(binding.span.file_id.0, id.span.file_id.0)
    {
        return false;
    }
    imports.binding_is_visible_unqualified(
        id.span.file_id.0,
        &id.name,
        binding.span.file_id.0,
        &binding.name,
    )
}

impl<'a> BlockChecker<'a> {
    pub(super) fn lookup_qualified_bindings(&self, id: &Ident) -> Option<(String, Vec<Binding>)> {
        let (ns, member) = split_qualified_name(&id.name)?;
        if let Some((visible, variant)) = id.name.rsplit_once("::") {
            if let Some(owner) = self.labels.imported_type(visible, id.span) {
                if let Some(info) = self.enums.get(owner) {
                    let canonical = alloc::format!("{owner}::{variant}");
                    let bindings = self
                        .env
                        .lookup_all_callables(&canonical)
                        .into_iter()
                        .filter(|b| {
                            b.kind.is_enum_variant()
                                && (b.visibility == Visibility::Pub
                                    || self.import_resolution.same_module(id.span.file_id.0, b.span.file_id.0))
                                && b.span.file_id == info.span.file_id
                        })
                        .cloned()
                        .collect();
                    return Some((canonical, bindings));
                }
            }
        }
        if self.enums.contains_key(ns) || self.traits.contains_key(ns) {
            return None;
        }
        let lookup_targets =
            self.import_resolution
                .qualified_lookup_names(id.span.file_id.0, ns, member)?;
        let mut seen = BTreeSet::new();
        let mut bindings = Vec::new();
        for (target_file, target_name) in lookup_targets {
            let global = self.env.scopes.first()?;
            for binding in global
                .values
                .iter()
                .filter(|value| value.name == target_name)
                .chain(global.callables_named(&target_name))
                .filter(|binding| binding.defined)
            {
                if binding.span.file_id.0 != target_file {
                    continue;
                }
                if binding.visibility != Visibility::Pub {
                    continue;
                }
                let key = (
                    binding.span.file_id.0,
                    binding.span.start,
                    binding.span.end,
                    binding.name.clone(),
                );
                if seen.insert(key) {
                    bindings.push(binding.clone());
                }
            }
        }
        Some((member.to_string(), bindings))
    }

    pub(super) fn unqualified_lookup_names(&self, id: &Ident) -> Vec<String> {
        self.import_resolution
            .unqualified_lookup_names(id.span.file_id.0, &id.name)
    }

    pub(super) fn binding_is_visible_unqualified(&self, id: &Ident, binding: &Binding) -> bool {
        visible_unqualified(self.import_resolution, id, binding)
    }

    fn binding_is_local_to_lookup_file(&self, id: &Ident, binding: &Binding) -> bool {
        self.import_resolution
            .same_module(binding.span.file_id.0, id.span.file_id.0)
    }

    pub(super) fn lookup_all_unqualified_any_defined(&self, id: &Ident) -> Vec<&Binding> {
        let names = self.unqualified_lookup_names(id);
        for scope in self.env.scopes.iter().rev() {
            let mut local_items = Vec::new();
            let mut import_items = Vec::new();
            for name in &names {
                for binding in scope
                    .values
                    .iter()
                    .filter(|b| b.name == *name)
                    .chain(scope.callables_named(name))
                    .filter(|b| b.defined && self.binding_is_visible_unqualified(id, b))
                {
                    if self.binding_is_local_to_lookup_file(id, binding) {
                        local_items.push(binding);
                    } else {
                        import_items.push(binding);
                    }
                }
            }
            if !local_items.is_empty() {
                return local_items;
            }
            if !import_items.is_empty() {
                return import_items;
            }
        }
        Vec::new()
    }

    pub(super) fn lookup_all_unqualified_callables(&self, id: &Ident) -> Vec<&Binding> {
        let names = self.unqualified_lookup_names(id);
        for scope in self.env.scopes.iter().rev() {
            let mut local_items = Vec::new();
            let mut import_items = Vec::new();
            for name in &names {
                for binding in scope
                    .callables_named(name)
                    .filter(|b| b.defined && self.binding_is_visible_unqualified(id, b))
                {
                    if self.binding_is_local_to_lookup_file(id, binding) {
                        local_items.push(binding);
                    } else {
                        import_items.push(binding);
                    }
                }
            }
            if !local_items.is_empty() {
                import_items.retain(|imported| {
                    !local_items.iter().any(|local| {
                        local.name == imported.name
                            && same_function_signature(self.ctx, local.ty, imported.ty)
                    })
                });
                local_items.extend(import_items);
                return local_items;
            }
            if !import_items.is_empty() {
                return import_items;
            }
        }
        Vec::new()
    }

    pub(super) fn lookup_unqualified_callable_any(&self, id: &Ident) -> Option<&Binding> {
        let names = self.unqualified_lookup_names(id);
        for scope in self.env.scopes.iter().rev() {
            let mut imported = None;
            for name in &names {
                if let Some(binding) = scope
                    .callables_named(name)
                    .rev()
                    .find(|b| b.defined && self.binding_is_visible_unqualified(id, b))
                {
                    if self.binding_is_local_to_lookup_file(id, binding) {
                        return Some(binding);
                    }
                    if imported.is_none() {
                        imported = Some(binding);
                    }
                }
            }
            if imported.is_some() {
                return imported;
            }
        }
        None
    }

    pub(super) fn lookup_unqualified_value_any(&self, id: &Ident) -> Option<&Binding> {
        let names = self.unqualified_lookup_names(id);
        for scope in self.env.scopes.iter().rev() {
            let mut imported = None;
            for name in &names {
                if let Some(binding) = scope
                    .values
                    .iter()
                    .rev()
                    .find(|b| b.name == *name && self.binding_is_visible_unqualified(id, b))
                {
                    if self.binding_is_local_to_lookup_file(id, binding) {
                        return Some(binding);
                    }
                    if imported.is_none() {
                        imported = Some(binding);
                    }
                }
            }
            if imported.is_some() {
                return imported;
            }
        }
        None
    }

    pub(super) fn lookup_unqualified_value_for_read(
        &self,
        id: &Ident,
        allow_undefined_nonmut: bool,
    ) -> Option<&Binding> {
        let names = self.unqualified_lookup_names(id);
        for scope in self.env.scopes.iter().rev() {
            let mut imported = None;
            for name in &names {
                if let Some(binding) = scope.values.iter().rev().find(|b| {
                    if b.name != *name || !self.binding_is_visible_unqualified(id, b) {
                        return false;
                    }
                    b.defined || (allow_undefined_nonmut && !b.mutable && scope.initializing != Some(b.span))
                }) {
                    if self.binding_is_local_to_lookup_file(id, binding) {
                        return Some(binding);
                    }
                    if imported.is_none() {
                        imported = Some(binding);
                    }
                }
            }
            if imported.is_some() {
                return imported;
            }
        }
        None
    }
}
