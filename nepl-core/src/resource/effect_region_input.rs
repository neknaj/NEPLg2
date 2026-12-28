use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::resource_primitives::type_is_owner_token;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::compiler_memory_place::region_token_raw_field_place;
use super::effect_identity::{
    raw_memory_op_produces_identity, RawIdentitySource, RawIdentityTable,
};
use super::lower_raw_address_place::reference_target_type;
use super::model::{Place, ResourceCallTarget, ResourceFunction, ResourceModule};
use super::owner_summary_owner_token_type::type_contains_owner_token;
use super::place_utils::reference_target_place;
use super::summary_dependency::ResourceSummaryDependencyGraph;

fn is_region_input(types: &TypeCtx, ty: TypeId) -> bool {
    type_is_owner_token(types, ty)
        || reference_target_type(types, ty).is_some_and(|inner| type_is_owner_token(types, inner))
}

/// 戻り値を通過する未証明の領域は、列挙型などで包んだ場合も保持する。
/// スカラー値には所有トークンが含まれないため、再帰的な型の照合を省く。
pub(super) fn may_return_region(types: &TypeCtx, ty: TypeId) -> bool {
    match types.get_ref(types.resolve_named_type_id(ty)) {
        TypeKind::Apply { .. }
        | TypeKind::Enum { .. }
        | TypeKind::Struct { .. }
        | TypeKind::Tuple { .. }
        | TypeKind::Box(_)
        | TypeKind::Reference(_, _) => type_contains_owner_token(types, ty),
        _ => false,
    }
}

/// 所有トークン自体と、その直接の借用に限り、領域のアドレスを取得する。
/// メタデータや同じ構造体の別フィールドをアドレスの証明に使用しない。
pub(super) fn region_input_raw(types: &TypeCtx, argument: &Place) -> Option<Place> {
    let token = match reference_target_type(types, argument.ty) {
        Some(target) if type_is_owner_token(types, target) => reference_target_place(argument, target),
        _ if type_is_owner_token(types, argument.ty) => argument.clone(),
        _ => return None,
    };
    Some(region_token_raw_field_place(types, &token, types.i32()))
}

struct RegionParameters {
    function: usize,
    // 関数内の引数番号と、モジュール全体での依存グラフの頂点番号。
    slots: Vec<(usize, usize)>,
}

#[derive(Default)]
struct RegionInput {
    allocated: bool,
    unproven: bool,
    forwarded_to: Vec<usize>,
}

#[derive(Default)]
pub(super) struct RegionInputs {
    parameters: BTreeMap<String, RegionParameters>,
    callers: Vec<bool>,
    inputs: Vec<RegionInput>,
}

impl RegionInputs {
    /// ポインタを使用する関数と、そこに所有トークンを渡す呼び出し元だけを追跡する。
    pub(super) fn new(
        module: &ResourceModule,
        types: Option<&TypeCtx>,
        graph: &ResourceSummaryDependencyGraph,
        tracked: &[bool],
    ) -> Self {
        let (Some(types), Some(entry)) = (types, module.entry.as_deref()) else {
            return Self::default();
        };
        let mut pending = tracked
            .iter()
            .enumerate()
            .filter_map(|(index, &needed)| needed.then_some(index))
            .collect::<Vec<_>>();
        let mut considered = vec![false; module.functions.len()];
        let mut graph_inputs = Self {
            parameters: BTreeMap::new(),
            callers: vec![false; module.functions.len()],
            inputs: Vec::new(),
        };
        while let Some(index) = pending.pop() {
            if considered[index] {
                continue;
            }
            considered[index] = true;
            let function = &module.functions[index];
            if function.name == entry || function.origin_name == entry {
                continue;
            }
            let mut slots = Vec::new();
            for (i, param) in function.params.iter().enumerate() {
                if is_region_input(types, param.place.ty) {
                    slots.push((i, graph_inputs.inputs.len()));
                    graph_inputs.inputs.push(RegionInput::default());
                }
            }
            if slots.is_empty() {
                continue;
            }
            graph_inputs.parameters.insert(
                function.name.clone(),
                RegionParameters {
                    function: index,
                    slots,
                },
            );
            for &caller in &graph.dependents()[index] {
                graph_inputs.callers[caller] = true;
                pending.push(caller);
            }
        }
        graph_inputs
    }

    pub(super) fn tracks_caller(&self, index: usize) -> bool {
        self.callers.get(index).copied().unwrap_or(false)
    }

    pub(super) fn record_call(
        &mut self,
        types: &TypeCtx,
        caller: &str,
        target: &ResourceCallTarget,
        args: &[Place],
        identities: &RawIdentityTable,
    ) {
        let ResourceCallTarget::User { name, .. } = target else {
            return;
        };
        let Some(parameters) = self.parameters.get(name) else {
            return;
        };
        for &(index, slot) in &parameters.slots {
            let Some(raw) = args.get(index).and_then(|p| region_input_raw(types, p)) else {
                self.inputs[slot].unproven = true;
                continue;
            };
            let origins = identities.origins(&raw);
            if identities.has_unproven_source(&raw) || origins.is_empty() {
                self.inputs[slot].unproven = true;
                continue;
            }
            for origin in origins {
                match origin.source {
                    RawIdentitySource::Operation(op) if raw_memory_op_produces_identity(&op) => {
                        self.inputs[slot].allocated = true;
                    }
                    RawIdentitySource::RegionParameter(i) => {
                        let source = self.parameters.get(caller).and_then(|p| {
                            p.slots.iter().find(|&&(argument, _)| argument == i)
                        });
                        if let Some(&(_, from)) = source {
                            self.inputs[from].forwarded_to.push(slot);
                        } else {
                            self.inputs[slot].unproven = true;
                        }
                    }
                    _ => self.inputs[slot].unproven = true,
                }
            }
        }
    }

    /// 関数値を渡した場合、全ての間接呼び出しの実引数が判明するまで保留する。
    pub(super) fn record_function_value(&mut self, name: &str) {
        if let Some(parameters) = self.parameters.get(name) {
            for &(_, slot) in &parameters.slots {
                self.inputs[slot].unproven = true;
            }
        }
    }

    pub(super) fn indices(&self, function: &ResourceFunction) -> Vec<usize> {
        let Some(parameters) = self.parameters.get(&function.name) else {
            return Vec::new();
        };
        parameters.slots.iter().map(|&(index, _)| index).collect()
    }

    /// 確保元から到達できる仮引数でも、未証明の経路が一つあれば拒否する。
    /// 自己再帰と相互再帰だけで形成される閉路は確保元を持たない。
    pub(super) fn resolve(&mut self) -> Vec<usize> {
        let allocated = self.reachable(self.inputs.iter().map(|p| p.allocated).collect());
        let denied = self.reachable(
            self.inputs
                .iter()
                .zip(allocated)
                .map(|(p, known)| p.unproven || !known)
                .collect(),
        );
        let mut recheck = Vec::new();
        for parameters in self.parameters.values_mut() {
            let before = parameters.slots.len();
            parameters.slots.retain(|&(_, slot)| !denied[slot]);
            if parameters.slots.len() != before {
                recheck.push(parameters.function);
            }
        }
        recheck
    }

    fn reachable(&self, mut reached: Vec<bool>) -> Vec<bool> {
        let mut pending = reached
            .iter()
            .enumerate()
            .filter_map(|(i, &present)| present.then_some(i))
            .collect::<Vec<_>>();
        while let Some(index) = pending.pop() {
            for &next in &self.inputs[index].forwarded_to {
                if !reached[next] {
                    reached[next] = true;
                    pending.push(next);
                }
            }
        }
        reached
    }
}
