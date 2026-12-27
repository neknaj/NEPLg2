use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use super::Monomorphizer;
use crate::hir::{HirModule, HirTraitApplication, HirTraitMethodId};
use crate::types::TypeId;

pub(crate) type DropCallees = BTreeMap<String, BTreeSet<String>>;

/// 破棄対象の型ごとに、明示的な trait 呼び出しと同じ規則で実装を選択する。
/// 到達性の検査では各関数に対応する呼び出し先だけをたどる。
pub(super) struct ImplicitDrops {
    application: HirTraitApplication,
    method: HirTraitMethodId,
    by_type: BTreeMap<TypeId, Vec<String>>,
    pub(super) calls: DropCallees,
}

impl ImplicitDrops {
    pub(super) fn new(module: &HirModule) -> Option<Self> {
        let (application, method) = crate::passes::drop_insertion::drop_method(module)?;
        if !module
            .impls
            .iter()
            .any(|imp| imp.trait_application == application)
        {
            return None;
        }
        Some(Self {
            application,
            method,
            by_type: BTreeMap::new(),
            calls: BTreeMap::new(),
        })
    }

    pub(super) fn register(
        &mut self,
        mono: &mut Monomorphizer<'_>,
        function: &str,
        bindings: BTreeSet<TypeId>,
    ) {
        let callees = self.calls.entry(String::from(function)).or_default();
        for ty in bindings {
            let ty = mono.ctx.resolve_id(ty);
            let symbols = self.by_type.entry(ty).or_insert_with(|| {
                let mut symbols = Vec::new();
                for target in crate::resource::potential_drop_targets(mono.ctx, ty) {
                    if let Some(resolution) =
                        mono.resolve_trait_impl(&self.application, &self.method, target)
                    {
                        symbols.push(
                            mono.request_instantiation(resolution.func_name, resolution.type_args),
                        );
                    }
                }
                symbols
            });
            callees.extend(symbols.iter().cloned());
        }
    }
}
