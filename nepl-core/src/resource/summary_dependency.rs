extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use super::model::{EffectOp, ResourceCallTarget, ResourceFunction, ResourceModule, ResourceOp};
use super::summary_worklist_order::summary_order_from_dependencies;

mod callback;

/// Resource summary の固定点計算で共有する関数依存グラフ。
///
/// 初期化、effect、所有権の各検査が同一の ResourceModule の呼び出し関係を参照する。
/// 依存辺、逆辺、処理順を一回の静的検査で共有する。要約ごとに必要な辺を選び、
/// 検査対象と再計算の通知は個々の worklist で管理する。
pub(super) struct ResourceSummaryDependencyGraph {
    dependencies: Vec<Vec<usize>>,
    dependents: Vec<Vec<usize>>,
    initial_order: Vec<usize>,
    direct_call_dependencies: Vec<Vec<usize>>,
    direct_call_dependents: Vec<Vec<usize>>,
    direct_call_initial_order: Vec<usize>,
    raw_alias_dependencies: Vec<Vec<usize>>,
    raw_alias_dependents: Vec<Vec<usize>>,
    raw_alias_initial_order: Vec<usize>,
    owner_dependencies: Vec<Vec<usize>>,
    owner_dependents: Vec<Vec<usize>>,
    owner_initial_order: Vec<usize>,
    owner_components: Vec<usize>,
    direct_raw_initialization_summary_ops: Vec<bool>,
    direct_owner_summary_ops: Vec<bool>,
}

#[derive(Default)]
struct ResourceFunctionOpInventory {
    summary_dependency_names: BTreeSet<String>,
    direct_call_dependency_names: BTreeSet<String>,
    owner_call_dependency_names: BTreeSet<String>,
    function_value_candidate_names: BTreeSet<String>,
    has_indirect_call: bool,
    has_direct_raw_initialization_summary_op: bool,
    has_direct_owner_summary_op: bool,
}

impl ResourceSummaryDependencyGraph {
    /// `ResourceModule` から summary kind 非依存の依存関係 view を構築する。
    ///
    /// `dependencies` は caller から callee、`dependents` は callee から caller への
    /// 逆辺である。`initial_order` は callee 側を先に評価しやすい順序で、各
    /// `SummaryWorklist` が同じ初期条件から開始できるように保持する。
    pub(super) fn build(module: &ResourceModule) -> Self {
        let function_indices = build_function_indices(module);
        let inventories = build_function_op_inventories(module);
        let dependencies = summary_dependency_names_to_indices(
            module.functions.len(),
            &function_indices,
            &inventories,
        );
        let dependents =
            invert_function_summary_dependencies(module.functions.len(), &dependencies);
        let initial_order = summary_order_from_dependencies(module.functions.len(), &dependencies);
        let direct_call_dependencies = direct_call_dependency_names_to_indices(
            module.functions.len(),
            &function_indices,
            &inventories,
        );
        let direct_call_dependents =
            invert_function_summary_dependencies(module.functions.len(), &direct_call_dependencies);
        let direct_call_initial_order =
            summary_order_from_dependencies(module.functions.len(), &direct_call_dependencies);
        let raw_alias_dependencies = function_value_call_dependency_names_to_indices(
            module.functions.len(),
            &function_indices,
            &inventories,
        );
        let raw_alias_dependents =
            invert_function_summary_dependencies(module.functions.len(), &raw_alias_dependencies);
        let raw_alias_initial_order =
            summary_order_from_dependencies(module.functions.len(), &raw_alias_dependencies);
        let owner_dependencies = owner_call_dependency_names_to_indices(
            module.functions.len(),
            &function_indices,
            &inventories,
        );
        let owner_dependents =
            invert_function_summary_dependencies(module.functions.len(), &owner_dependencies);
        let owner_initial_order =
            summary_order_from_dependencies(module.functions.len(), &owner_dependencies);
        let direct_raw_initialization_summary_ops = inventories
            .iter()
            .map(|inventory| inventory.has_direct_raw_initialization_summary_op)
            .collect();
        let direct_owner_summary_ops = inventories
            .iter()
            .map(|inventory| inventory.has_direct_owner_summary_op)
            .collect();
        Self {
            dependencies,
            dependents,
            initial_order,
            direct_call_dependencies,
            direct_call_dependents,
            direct_call_initial_order,
            raw_alias_dependencies,
            raw_alias_dependents,
            raw_alias_initial_order,
            owner_dependencies,
            owner_components: super::summary_recursion::recursive_components(
                &owner_initial_order,
                &owner_dependents,
            ),
            owner_dependents,
            owner_initial_order,
            direct_raw_initialization_summary_ops,
            direct_owner_summary_ops,
        }
    }

    /// caller index から、その関数が直接参照する callee index の一覧を返す。
    pub(super) fn dependencies(&self) -> &[Vec<usize>] {
        &self.dependencies
    }

    /// callee index から、その関数の summary 更新で再投入が必要な caller index を返す。
    pub(super) fn dependents(&self) -> &[Vec<usize>] {
        &self.dependents
    }

    /// 固定点計算を開始するときの関数順序を返す。
    ///
    /// この順序は正しさの前提ではないが、callee の summary を先に安定させることで
    /// 不要な再投入を減らすための性能上の入力である。
    pub(super) fn initial_order(&self) -> &[usize] {
        &self.initial_order
    }

    /// direct call だけで読まれる summary 用の依存辺を返す。
    ///
    /// i32 scalar summary は現在 direct call の output / arg 境界でだけ適用される。
    /// function value を生成するだけの helper や indirect call の候補はこの summary を
    /// 消費しないため、固定点探索と dependency closure hash へ入れない。
    pub(super) fn direct_call_dependencies(&self) -> &[Vec<usize>] {
        &self.direct_call_dependencies
    }

    /// direct-call summary 専用依存辺の逆辺を返す。
    pub(super) fn direct_call_dependents(&self) -> &[Vec<usize>] {
        &self.direct_call_dependents
    }

    /// direct-call summary 専用依存辺から作った初期評価順序を返す。
    pub(super) fn direct_call_initial_order(&self) -> &[usize] {
        &self.direct_call_initial_order
    }

    /// raw-address alias summary が実際に読む callee summary 用の依存辺を返す。
    ///
    /// raw-address alias summary は direct call と、同じ関数内で indirect call へ流れ得る
    /// function value だけから callee summary を読む。単に function value を作るだけの
    /// facade や constructor helper は raw alias summary を消費しないため、shared graph
    /// から分離した view で固定点探索と dependency closure hash の両方を小さく保つ。
    pub(super) fn raw_alias_dependencies(&self) -> &[Vec<usize>] {
        &self.raw_alias_dependencies
    }

    /// raw-address alias summary 専用依存辺の逆辺を返す。
    pub(super) fn raw_alias_dependents(&self) -> &[Vec<usize>] {
        &self.raw_alias_dependents
    }

    /// raw-address alias summary 専用依存辺から作った初期評価順序を返す。
    pub(super) fn raw_alias_initial_order(&self) -> &[usize] {
        &self.raw_alias_initial_order
    }

    /// 初期化と所有権の検査は、MemPtr を受け取る関数の呼び出し先を共有する。
    /// 例えば load_i32 は Some を返す経路で読み出し元の初期化を要求する。
    /// 整数の値を追跡する解析が省く UnsafeMemory の辺も、ここでは保持する。
    pub(super) fn raw_init_dependencies(&self) -> &[Vec<usize>] {
        &self.owner_dependencies
    }

    /// 初期化と所有権の解析は同じ依存辺を用いる。再帰する直接の呼び出し先を返す。
    pub(super) fn recursive_targets<'a>(
        &self,
        module: &'a ResourceModule,
        caller: usize,
    ) -> Vec<&'a str> {
        self.owner_dependencies[caller]
            .iter()
            .copied()
            .filter(|&target| self.owner_components[caller] == self.owner_components[target])
            .map(|target| module.functions[target].name.as_str())
            .collect()
    }

    /// owner return summary が読む caller から callee への依存辺を返す。
    #[cfg(test)]
    pub(super) fn owner_dependencies(&self) -> &[Vec<usize>] {
        &self.owner_dependencies
    }

    /// 初期化の解析結果を参照する呼び出し元を返す。
    pub(super) fn raw_init_dependents(&self) -> &[Vec<usize>] {
        &self.owner_dependents
    }

    /// 初期化の解析で呼び出し先を優先する順序を返す。
    pub(super) fn raw_init_initial_order(&self) -> &[usize] {
        &self.owner_initial_order
    }

    /// owner return summary 専用依存辺の逆辺を返す。
    ///
    /// owner summary は通常の direct call と checked memory pointer wrapper になり得る
    /// unsafe-memory call の owner return / consume summary を読む。indirect call がある
    /// 場合だけ同じ関数内の function value 候補も読むため、専用依存辺から逆辺を構築する。
    pub(super) fn owner_dependents(&self) -> &[Vec<usize>] {
        &self.owner_dependents
    }

    /// owner return summary 専用依存辺から作った初期評価順序を返す。
    pub(super) fn owner_initial_order(&self) -> &[usize] {
        &self.owner_initial_order
    }

    /// 関数内に raw initialization summary の起点になる operation があるかを返す。
    ///
    /// raw-init relevance は signature / raw alias summary / callee 伝播とは別に、
    /// 関数自身が raw memory、collection slot、indirect call などの summary 起点を
    /// 持つかを見る。依存辺構築時に同じ op tree を既に走査しているため、この結果を
    /// graph に保持し、summary kind ごとの再走査を避ける。
    pub(super) fn has_direct_raw_initialization_summary_op(&self, function_index: usize) -> bool {
        self.direct_raw_initialization_summary_ops
            .get(function_index)
            .copied()
            .unwrap_or(false)
    }

    /// 純粋な関数も i32 の格納位置を経由して領域の所有権を返し得る。
    /// 所有権の情報が伝播する呼び出し辺を逆向きにたどり、呼び出し元も検査に含める。
    pub(super) fn include_owner_callers(&self, mut relevant: Vec<bool>) -> Vec<bool> {
        let mut pending = relevant
            .iter()
            .enumerate()
            .filter_map(|(index, &needed)| needed.then_some(index))
            .collect::<Vec<_>>();
        while let Some(callee) = pending.pop() {
            for &caller in &self.owner_dependents[callee] {
                if !relevant[caller] {
                    relevant[caller] = true;
                    pending.push(caller);
                }
            }
        }
        relevant
    }

    /// 関数内の操作から所有権の要約を直接生成するかを返す。
    pub(super) fn has_direct_owner_summary_op(&self, function_index: usize) -> bool {
        self.direct_owner_summary_ops
            .get(function_index)
            .copied()
            .unwrap_or(false)
    }
}

#[cfg(test)]
pub(super) fn build_function_summary_dependents(module: &ResourceModule) -> Vec<Vec<usize>> {
    let dependencies = build_function_summary_dependencies(module);
    invert_function_summary_dependencies(module.functions.len(), &dependencies)
}

#[cfg(test)]
pub(super) fn build_function_summary_dependencies(module: &ResourceModule) -> Vec<Vec<usize>> {
    let function_indices = build_function_indices(module);
    let inventories = build_function_op_inventories(module);
    summary_dependency_names_to_indices(module.functions.len(), &function_indices, &inventories)
}

fn build_function_indices(module: &ResourceModule) -> BTreeMap<&str, usize> {
    let mut function_indices = BTreeMap::new();
    for (index, function) in module.functions.iter().enumerate() {
        function_indices.insert(function.name.as_str(), index);
    }
    function_indices
}

#[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
std::thread_local! {
    pub(super) static INVENTORY_BUILDS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

fn build_function_op_inventories(module: &ResourceModule) -> Vec<ResourceFunctionOpInventory> {
    #[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
    INVENTORY_BUILDS.with(|count| count.set(count.get() + 1));
    module
        .functions
        .iter()
        .map(collect_function_op_inventory)
        .collect()
}

fn summary_dependency_names_to_indices(
    function_count: usize,
    function_indices: &BTreeMap<&str, usize>,
    inventories: &[ResourceFunctionOpInventory],
) -> Vec<Vec<usize>> {
    let mut dependencies = vec![Vec::new(); function_count];
    for (caller_index, inventory) in inventories.iter().enumerate() {
        push_dependency_indices(
            &mut dependencies[caller_index],
            function_indices,
            inventory
                .summary_dependency_names
                .iter()
                .map(String::as_str),
        );
    }
    dependencies
}

fn function_value_call_dependency_names_to_indices(
    function_count: usize,
    function_indices: &BTreeMap<&str, usize>,
    inventories: &[ResourceFunctionOpInventory],
) -> Vec<Vec<usize>> {
    let mut dependencies = vec![Vec::new(); function_count];
    for (caller_index, inventory) in inventories.iter().enumerate() {
        push_dependency_indices(
            &mut dependencies[caller_index],
            function_indices,
            inventory
                .direct_call_dependency_names
                .iter()
                .map(String::as_str),
        );
        if inventory.has_indirect_call {
            push_dependency_indices(
                &mut dependencies[caller_index],
                function_indices,
                inventory
                    .function_value_candidate_names
                    .iter()
                    .map(String::as_str),
            );
        }
        dependencies[caller_index].sort_unstable();
        dependencies[caller_index].dedup();
    }
    dependencies
}

fn direct_call_dependency_names_to_indices(
    function_count: usize,
    function_indices: &BTreeMap<&str, usize>,
    inventories: &[ResourceFunctionOpInventory],
) -> Vec<Vec<usize>> {
    let mut dependencies = vec![Vec::new(); function_count];
    for (caller_index, inventory) in inventories.iter().enumerate() {
        push_dependency_indices(
            &mut dependencies[caller_index],
            function_indices,
            inventory
                .direct_call_dependency_names
                .iter()
                .map(String::as_str),
        );
    }
    dependencies
}

fn owner_call_dependency_names_to_indices(
    function_count: usize,
    function_indices: &BTreeMap<&str, usize>,
    inventories: &[ResourceFunctionOpInventory],
) -> Vec<Vec<usize>> {
    let mut dependencies = vec![Vec::new(); function_count];
    for (caller_index, inventory) in inventories.iter().enumerate() {
        push_dependency_indices(
            &mut dependencies[caller_index],
            function_indices,
            inventory
                .owner_call_dependency_names
                .iter()
                .map(String::as_str),
        );
        if inventory.has_indirect_call {
            push_dependency_indices(
                &mut dependencies[caller_index],
                function_indices,
                inventory
                    .function_value_candidate_names
                    .iter()
                    .map(String::as_str),
            );
        }
        dependencies[caller_index].sort_unstable();
        dependencies[caller_index].dedup();
    }
    dependencies
}

fn push_dependency_indices<'a>(
    out: &mut Vec<usize>,
    function_indices: &BTreeMap<&str, usize>,
    names: impl Iterator<Item = &'a str>,
) {
    for dependency in names {
        if let Some(dependency_index) = function_indices.get(dependency) {
            out.push(*dependency_index);
        }
    }
}

fn collect_function_op_inventory(function: &ResourceFunction) -> ResourceFunctionOpInventory {
    let mut inventory = ResourceFunctionOpInventory::default();
    for block in &function.blocks {
        collect_ops_op_inventory(&block.ops, &mut inventory);
    }
    if !inventory.has_indirect_call
        && !inventory.function_value_candidate_names.is_empty()
        && !inventory.owner_call_dependency_names.is_empty()
    {
        callback::argument_targets(function, &mut inventory.owner_call_dependency_names);
    }
    inventory
}

fn invert_function_summary_dependencies(
    function_count: usize,
    dependencies: &[Vec<usize>],
) -> Vec<Vec<usize>> {
    let mut dependents = vec![Vec::new(); function_count];
    for (caller_index, function_dependencies) in dependencies.iter().enumerate() {
        for dependency_index in function_dependencies {
            if let Some(function_dependents) = dependents.get_mut(*dependency_index) {
                function_dependents.push(caller_index);
            }
        }
    }
    dependents
}

fn collect_ops_op_inventory(ops: &[ResourceOp], inventory: &mut ResourceFunctionOpInventory) {
    for op in ops {
        collect_op_inventory(op, inventory);
    }
}

fn collect_op_inventory(op: &ResourceOp, inventory: &mut ResourceFunctionOpInventory) {
    match op {
        ResourceOp::Call {
            target: ResourceCallTarget::User { name, .. },
            effect,
            ..
        } => {
            inventory.summary_dependency_names.insert(name.clone());
            if owner_call_reads_owner_summary(effect) {
                inventory.owner_call_dependency_names.insert(name.clone());
            }
            if direct_call_reads_i32_scalar_summary(effect) {
                inventory.direct_call_dependency_names.insert(name.clone());
            }
            if call_directly_affects_owner_summary(effect) {
                inventory.has_direct_owner_summary_op = true;
            }
        }
        ResourceOp::Call { effect, .. } => {
            if call_directly_affects_owner_summary(effect) {
                inventory.has_direct_owner_summary_op = true;
            }
        }
        ResourceOp::FunctionValue { identity, .. } => {
            let symbol = identity.symbol().to_string();
            inventory.summary_dependency_names.insert(symbol.clone());
            inventory.function_value_candidate_names.insert(symbol);
        }
        ResourceOp::IndirectCall { .. } => {
            inventory.has_indirect_call = true;
            inventory.has_direct_raw_initialization_summary_op = true;
            inventory.has_direct_owner_summary_op = true;
        }
        ResourceOp::RawMemory { .. }
        | ResourceOp::RawAddressAlias { .. }
        | ResourceOp::RawAddressView { .. }
        | ResourceOp::StorageOrigin { .. } => {
            inventory.has_direct_raw_initialization_summary_op = true;
            inventory.has_direct_owner_summary_op = true;
        }
        ResourceOp::CollectionSlotLifecycle { .. }
        | ResourceOp::CollectionStorageRelocate { .. }
        | ResourceOp::CollectionSlotDropTraversal { .. }
        | ResourceOp::CollectionSlotTransformRange { .. } => {
            inventory.has_direct_raw_initialization_summary_op = true;
        }
        ResourceOp::Branch {
            then_ops, else_ops, ..
        } => {
            collect_ops_op_inventory(then_ops, inventory);
            collect_ops_op_inventory(else_ops, inventory);
        }
        ResourceOp::Loop {
            condition_ops,
            body_ops,
            ..
        } => {
            collect_ops_op_inventory(condition_ops, inventory);
            collect_ops_op_inventory(body_ops, inventory);
        }
        ResourceOp::Match { arms, .. } => {
            for arm in arms {
                collect_ops_op_inventory(&arm.ops, inventory);
            }
        }
        ResourceOp::Expr { .. }
        | ResourceOp::DeclareLocal { .. }
        | ResourceOp::Read { .. }
        | ResourceOp::Assign { .. }
        | ResourceOp::Borrow { .. }
        | ResourceOp::Move { .. }
        | ResourceOp::Drop { .. }
        | ResourceOp::EndScope { .. }
        | ResourceOp::CallEffect { .. }
        | ResourceOp::Construct { .. } => {}
    }
}

fn direct_call_reads_i32_scalar_summary(effect: &EffectOp) -> bool {
    // The i32 scalar summary propagator intentionally does not replay callee scalar facts across
    // raw-memory helper calls. Keeping those calls in the i32 dependency graph makes the fixed
    // point walk functions whose summaries can never be consumed at that call boundary.
    !matches!(
        effect,
        EffectOp::InternalAlloc { .. } | EffectOp::UnsafeMemory { .. }
    )
}

fn owner_call_reads_owner_summary(effect: &EffectOp) -> bool {
    // Internal allocation helpers bypass owner return summary application. Unsafe-memory calls can
    // wrap checked memory pointers, but argument types are not part of this inventory, so retain
    // those dependency edges conservatively.
    !matches!(effect, EffectOp::InternalAlloc { .. })
}

fn call_directly_affects_owner_summary(effect: &EffectOp) -> bool {
    !effect.is_proof_pure()
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;
    use alloc::vec;

    use crate::ast::Effect;
    use crate::function_identity::FunctionValueIdentity;
    use crate::span::Span;
    use crate::types::TypeId;

    use super::*;
    use crate::resource::model::{
        Place, PlaceRoot, RawMemoryOp, ResourceBlock, ResourceBlockId, ResourceTerminator,
    };

    #[test]
    fn summary_dependents_cover_nested_calls_function_values_and_self_recursion() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops(
                    "caller",
                    vec![
                        call("callee"),
                        ResourceOp::Branch {
                            output: place("branch_out"),
                            condition: place("cond"),
                            condition_fact: None,
                            then_ops: vec![function_value("callback")],
                            then_value: place("then_value"),
                            else_ops: vec![],
                            else_value: place("else_value"),
                            span: Span::dummy(),
                        },
                    ],
                ),
                function_with_ops("callee", vec![]),
                function_with_ops("callback", vec![]),
                function_with_ops("recursive", vec![call("recursive")]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let dependents = build_function_summary_dependents(&module);
        let graph = ResourceSummaryDependencyGraph::build(&module);
        let order = super::super::summary_worklist_order::initial_summary_order(&module);
        assert_eq!(graph.dependents(), dependents.as_slice());
        assert_eq!(graph.initial_order(), order.as_slice());

        assert_eq!(dependents[0], Vec::<usize>::new());
        assert_eq!(dependents[1], vec![0]);
        assert_eq!(dependents[2], vec![0]);
        assert_eq!(dependents[3], vec![3]);
    }

    #[test]
    fn dependency_graph_reuses_dependency_dependent_and_order_views() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops("caller", vec![call("callee")]),
                function_with_ops("callee", vec![call("leaf")]),
                function_with_ops("leaf", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.dependencies(), &[vec![1], vec![2], vec![]]);
        assert_eq!(graph.dependents(), &[vec![], vec![0], vec![1]]);
        assert_eq!(graph.initial_order(), &[2, 1, 0]);
    }

    #[test]
    fn direct_call_dependency_graph_keeps_direct_calls() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops("caller", vec![call("callee")]),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.direct_call_dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.direct_call_dependents(), &[vec![], vec![0]]);
    }

    #[test]
    fn direct_call_dependency_graph_ignores_calls_that_cannot_read_i32_scalar_summaries() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops(
                    "caller",
                    vec![call_with_effect(
                        "alloc_raw",
                        EffectOp::InternalAlloc {
                            operation: RawMemoryOp::Alloc,
                        },
                    )],
                ),
                function_with_ops("alloc_raw", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.direct_call_dependencies(), &[vec![], vec![]]);
        assert_eq!(graph.owner_dependencies(), &[vec![], vec![]]);
        assert_eq!(graph.owner_dependents(), &[vec![], vec![]]);
    }

    #[test]
    fn initialization_and_owner_checks_depend_on_checked_memory_wrappers() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops(
                    "caller",
                    vec![call_with_effect(
                        "checked_memory_wrapper",
                        EffectOp::UnsafeMemory {
                            operation: RawMemoryOp::Load,
                        },
                    )],
                ),
                function_with_ops("checked_memory_wrapper", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.direct_call_dependencies(), &[vec![], vec![]]);
        assert_eq!(graph.raw_alias_dependencies(), &[vec![], vec![]]);
        assert_eq!(graph.raw_init_dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.raw_init_dependents(), &[vec![], vec![0]]);
        assert_eq!(graph.owner_dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.owner_dependents(), &[vec![], vec![0]]);
    }

    #[test]
    fn owner_summary_inventory_treats_pure_user_calls_as_proof_pure() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops(
                    "pure_caller",
                    vec![call_with_effect(
                        "callee",
                        EffectOp::UserCall {
                            name: "callee".into(),
                            effect: Effect::Pure,
                        },
                    )],
                ),
                function_with_ops(
                    "impure_caller",
                    vec![call_with_effect(
                        "callee",
                        EffectOp::UserCall {
                            name: "callee".into(),
                            effect: Effect::Impure,
                        },
                    )],
                ),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert!(!graph.has_direct_owner_summary_op(0));
        assert!(graph.has_direct_owner_summary_op(1));
        assert!(!graph.has_direct_owner_summary_op(2));
    }

    #[test]
    fn raw_init_dependency_graph_keeps_direct_calls() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops("caller", vec![call("callee")]),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.raw_init_dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.raw_init_dependents(), &[vec![], vec![0]]);
        assert_eq!(graph.owner_dependents(), &[vec![], vec![0]]);
    }

    #[test]
    fn raw_alias_dependency_graph_keeps_direct_calls() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops("caller", vec![call("callee")]),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.raw_alias_dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.raw_alias_dependents(), &[vec![], vec![0]]);
    }

    #[test]
    fn raw_init_tracks_a_callback_passed_to_another_function() {
        for (arg, expected) in [("forwarded", vec![1, 2]), ("unrelated", vec![1])] {
            let mut invoke = call("invoke");
            let ResourceOp::Call { args, .. } = &mut invoke else { unreachable!() };
            args.push(place(arg));
            let forward = ResourceOp::Read {
                source: place("function_value"),
                output: place("forwarded"),
                span: Span::dummy(),
            };
            let module = ResourceModule {
                functions: vec![
                    function_with_ops("caller", vec![function_value("read"), forward, invoke]),
                    function_with_ops("invoke", vec![indirect_call("parameter")]),
                    function_with_ops("read", vec![]),
                ],
                entry: None,
                string_literals: vec![],
            };
            let graph = ResourceSummaryDependencyGraph::build(&module);
            assert_eq!(graph.raw_init_dependencies()[0], expected);
            assert_eq!(graph.direct_call_dependencies()[0], vec![1]);
        }
    }

    #[test]
    fn raw_init_dependency_graph_ignores_function_value_without_indirect_call() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops("factory", vec![function_value("callee")]),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.raw_init_dependencies(), &[vec![], vec![]]);
        assert_eq!(graph.owner_dependents(), &[vec![], vec![]]);
    }

    #[test]
    fn direct_call_dependency_graph_ignores_function_value_without_call() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops("factory", vec![function_value("callee")]),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.direct_call_dependencies(), &[vec![], vec![]]);
    }

    #[test]
    fn raw_alias_dependency_graph_ignores_function_value_without_indirect_call() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops("factory", vec![function_value("callee")]),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.raw_alias_dependencies(), &[vec![], vec![]]);
    }

    #[test]
    fn raw_init_dependency_graph_keeps_function_value_candidates_when_indirect_call_exists() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops(
                    "caller",
                    vec![function_value("callee"), indirect_call("callback")],
                ),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.raw_init_dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.owner_dependents(), &[vec![], vec![0]]);
    }

    #[test]
    fn owner_dependency_graph_deduplicates_direct_and_indirect_candidate_edges() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops(
                    "caller",
                    vec![
                        call("callee"),
                        function_value("callee"),
                        indirect_call("callback"),
                    ],
                ),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.owner_dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.owner_dependents(), &[vec![], vec![0]]);
    }

    #[test]
    fn raw_alias_dependency_graph_keeps_function_value_candidates_when_indirect_call_exists() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops(
                    "caller",
                    vec![function_value("callee"), indirect_call("callback")],
                ),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.raw_alias_dependencies(), &[vec![1], vec![]]);
    }

    #[test]
    fn direct_call_dependency_graph_ignores_indirect_function_value_candidates() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops(
                    "caller",
                    vec![function_value("callee"), indirect_call("callback")],
                ),
                function_with_ops("callee", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.raw_alias_dependencies(), &[vec![1], vec![]]);
        assert_eq!(graph.direct_call_dependencies(), &[vec![], vec![]]);
    }

    #[test]
    fn raw_init_dependency_graph_does_not_turn_unknown_indirect_call_into_all_edges() {
        let module = ResourceModule {
            functions: vec![
                function_with_ops("caller", vec![indirect_call("callback")]),
                function_with_ops("unrelated", vec![]),
            ],
            entry: None,
            string_literals: vec![],
        };

        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(graph.raw_init_dependencies(), &[vec![], vec![]]);
    }

    fn function_with_ops(name: &str, ops: Vec<ResourceOp>) -> ResourceFunction {
        ResourceFunction {
            name: name.to_string(),
            origin_name: name.to_string(),
            type_params: vec![],
            params: vec![],
            result: TypeId(0),
            effect: Effect::Pure,
            entry_block: ResourceBlockId(0),
            blocks: vec![ResourceBlock {
                id: ResourceBlockId(0),
                ops,
                terminator: ResourceTerminator::Return {
                    value: None,
                    span: Span::dummy(),
                },
                span: Span::dummy(),
            }],
            span: Span::dummy(),
        }
    }

    fn call(name: &str) -> ResourceOp {
        call_with_effect(name, super::super::model::EffectOp::Pure)
    }

    fn call_with_effect(name: &str, effect: EffectOp) -> ResourceOp {
        ResourceOp::Call {
            output: place("call_out"),
            target: ResourceCallTarget::User {
                name: name.to_string(),
                scalar: None,
                non_owning_address_view: false,
                type_args: vec![],
            },
            args: vec![],
            effect,
            span: Span::dummy(),
        }
    }

    fn function_value(name: &str) -> ResourceOp {
        ResourceOp::FunctionValue {
            output: place("function_value"),
            name: name.to_string(),
            identity: FunctionValueIdentity::new(
                name.to_string(),
                None,
                TypeId(0),
                Effect::Pure,
                vec![],
            ),
            value_kind: super::super::model::ResourceFunctionValueKind::Plain,
            effect: super::super::model::EffectOp::Pure,
            span: Span::dummy(),
        }
    }

    fn indirect_call(callee: &str) -> ResourceOp {
        ResourceOp::IndirectCall {
            output: place("indirect_out"),
            callee: place(callee),
            params: vec![],
            result: TypeId(0),
            args: vec![],
            effect: super::super::model::EffectOp::Pure,
            span: Span::dummy(),
        }
    }

    fn place(name: &str) -> Place {
        Place {
            root: PlaceRoot::Local(name.to_string()),
            projections: vec![],
            ty: TypeId(0),
        }
    }
}
