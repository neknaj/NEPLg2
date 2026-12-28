use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::ast::Ident;
use crate::ast::Visibility;
use crate::resolve::ImportResolution;
use crate::span::Span;
use crate::types::TypeCtx;

use super::env::{same_callable_signature_and_bounds, Binding, BindingKind, Env};
use super::syntax_helpers::split_qualified_name;
use super::BlockChecker;

pub(super) fn visible_unqualified(
    imports: &ImportResolution,
    id: &Ident,
    binding: &Binding,
) -> bool {
    visible_name(imports, id, &binding.name, binding.span, binding.visibility)
}

pub(super) fn visible_name(
    imports: &ImportResolution,
    id: &Ident,
    name: &str,
    span: Span,
    visibility: Visibility,
) -> bool {
    let from = id.span.file_id.0;
    let origin = span.file_id.0;
    (visibility == Visibility::Pub || imports.same_module(origin, from))
        && imports.binding_is_visible_unqualified(from, &id.name, origin, name)
}

/// 有効な定義が見つからなかった場合だけ、既に報告した宣言のエラーを参照する。
pub(super) fn unavailable_callable(env: &Env, imports: &ImportResolution, id: &Ident) -> bool {
    let from = id.span.file_id.0;
    if let Some((alias, member)) = split_qualified_name(&id.name) {
        let Some(targets) = imports.qualified_lookup_names(from, alias, member) else {
            return false;
        };
        return env.scopes.first().is_some_and(|scope| {
            scope.unavailable.iter().any(|(name, visibility)| {
                *visibility == Visibility::Pub && targets.iter().any(|(file, original)| {
                    *file == name.span.file_id.0 && *original == name.name
                })
            })
        });
    }
    env.scopes.iter().rev().any(|scope| scope.unavailable.iter().any(|(name, visibility)| {
        imports.iter_unqualified_lookup_names(from, &id.name).any(|key| key == name.name)
            && visible_name(imports, id, &name.name, name.span, *visibility)
    }))
}

/// 通常の呼び出し、関数の別名、起動関数に同じ名前解決規則を適用する。
pub(super) fn visible_callables<'a>(
    env: &'a Env,
    imports: &ImportResolution,
    ctx: &TypeCtx,
    id: &Ident,
) -> Vec<&'a Binding> {
    let names = imports.iter_unqualified_lookup_names(id.span.file_id.0, &id.name);
    for scope in env.scopes.iter().rev() {
        let mut local_items = Vec::new();
        let mut import_items = Vec::new();
        for name in names.clone() {
            for binding in scope
                .callables_named(name)
                .filter(|b| b.defined && visible_unqualified(imports, id, b))
            {
                if imports.same_module(binding.span.file_id.0, id.span.file_id.0) {
                    local_items.push(binding);
                } else {
                    import_items.push(binding);
                }
            }
        }
        if !local_items.is_empty() {
            import_items.retain(|imported| {
                // この時点で全候補が同じ名前から見える。選択的 import で改名した場合も、
                // 同じシグネチャと型制約を持つローカル定義だけが元の候補を隠す。
                let BindingKind::Func { type_param_bounds, .. } = &imported.kind else {
                    return true;
                };
                !local_items.iter().any(|local| {
                    same_callable_signature_and_bounds(ctx, local, imported.ty, type_param_bounds)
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

    pub(super) fn binding_is_visible_unqualified(&self, id: &Ident, binding: &Binding) -> bool {
        visible_unqualified(self.import_resolution, id, binding)
    }

    fn binding_is_local_to_lookup_file(&self, id: &Ident, binding: &Binding) -> bool {
        self.import_resolution
            .same_module(binding.span.file_id.0, id.span.file_id.0)
    }

    pub(super) fn lookup_all_unqualified_any_defined(&self, id: &Ident) -> Vec<&Binding> {
        let names = self.import_resolution.iter_unqualified_lookup_names(id.span.file_id.0, &id.name);
        for scope in self.env.scopes.iter().rev() {
            let mut local_items = Vec::new();
            let mut import_items = Vec::new();
            for name in names.clone() {
                for binding in scope
                    .values
                    .iter()
                    .filter(|b| b.name == name)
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
        visible_callables(self.env, self.import_resolution, self.ctx, id)
    }

    pub(super) fn lookup_unqualified_callable_any(&self, id: &Ident) -> Option<&Binding> {
        let names = self.import_resolution.iter_unqualified_lookup_names(id.span.file_id.0, &id.name);
        for scope in self.env.scopes.iter().rev() {
            let mut imported = None;
            for name in names.clone() {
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

    /// 現在の位置で参照できる定義を先に探す。後続の let で導入する名前を
    /// 前方参照するのは、可視な値と関数のどちらにも解決できない場合に限る。
    pub(super) fn lookup_unqualified_value_for_read(
        &self,
        id: &Ident,
        allow_undefined_nonmut: bool,
    ) -> Option<&Binding> {
        let names = self.import_resolution.iter_unqualified_lookup_names(id.span.file_id.0, &id.name);
        let mut forward = None;
        for scope in self.env.scopes.iter().rev() {
            let mut imported = None;
            for name in names.clone() {
                for binding in scope.values.iter().rev().filter(|b| {
                    b.name == name && self.binding_is_visible_unqualified(id, b)
                }) {
                    if !binding.defined {
                        if allow_undefined_nonmut && !binding.mutable
                            && scope.initializing != Some(binding.span)
                        {
                            forward.get_or_insert(binding);
                        }
                        continue;
                    }
                    if self.binding_is_local_to_lookup_file(id, binding) {
                        return Some(binding);
                    }
                    imported.get_or_insert(binding);
                    break;
                }
            }
            if imported.is_some() {
                return imported;
            }
        }
        forward.filter(|_| self.lookup_unqualified_callable_any(id).is_none())
    }
}
