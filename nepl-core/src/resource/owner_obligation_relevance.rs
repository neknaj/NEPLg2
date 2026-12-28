extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::model::{ResourceFunction, ResourceModule, ResourceOp};
use super::owner_summary_leaf::type_has_owner_leaf_projection;
use super::summary_dependency::ResourceSummaryDependencyGraph;

/// 所有権の検査結果が呼び出し先に依存する場合は、呼び出し元にも検査を適用する。
/// 関数内のメモリ操作と所有権を持つ値に加え、引数と戻り値を介した移動を考慮する。
pub(super) fn owner_obligation_relevant_functions(
    module: &ResourceModule,
    types: &TypeCtx,
    dependency_graph: &ResourceSummaryDependencyGraph,
) -> Vec<bool> {
    let mut leaves = OwnerLeafPresence {
        types,
        by_type: BTreeMap::new(),
    };
    let direct = module
        .functions
        .iter()
        .enumerate()
        .map(|(function_index, function)| {
            owner_obligation_relevant_function(&mut leaves, function, dependency_graph, function_index)
        })
        .collect();
    dependency_graph.include_owner_callers(direct)
}

fn owner_obligation_relevant_function(
    leaves: &mut OwnerLeafPresence<'_>,
    function: &ResourceFunction,
    dependency_graph: &ResourceSummaryDependencyGraph,
    function_index: usize,
) -> bool {
    function.params.iter().any(|param| leaves.has(param.place.ty))
        || leaves.has(function.result)
        || dependency_graph.has_direct_owner_summary_op(function_index)
        || function
            .blocks
            .iter()
            .any(|block| ops_have_owner_obligation_relevance(leaves, &block.ops))
}

fn ops_have_owner_obligation_relevance(
    leaves: &mut OwnerLeafPresence<'_>,
    ops: &[ResourceOp],
) -> bool {
    ops.iter()
        .any(|op| op_has_owner_obligation_relevance(leaves, op))
}

fn op_has_owner_obligation_relevance(leaves: &mut OwnerLeafPresence<'_>, op: &ResourceOp) -> bool {
    match op {
        ResourceOp::DeclareLocal {
            place, initializer, ..
        } => {
            leaves.has(place.ty) || initializer.as_ref().is_some_and(|place| leaves.has(place.ty))
        }
        ResourceOp::Read { source, output, .. }
        | ResourceOp::Move { source, output, .. }
        | ResourceOp::Borrow { source, output, .. } => {
            leaves.has(source.ty) || leaves.has(output.ty)
        }
        ResourceOp::Assign { target, value, .. } => {
            leaves.has(target.ty) || leaves.has(value.ty)
        }
        ResourceOp::Drop { place, .. } => leaves.has(place.ty),
        ResourceOp::EndScope { locals, result, .. } => {
            locals.iter().any(|place| leaves.has(place.ty))
                || result.as_ref().is_some_and(|place| leaves.has(place.ty))
        }
        ResourceOp::FunctionValue { output, .. } | ResourceOp::Expr { output, .. } => {
            leaves.has(output.ty)
        }
        ResourceOp::Call {
            output,
            args,
            effect,
            ..
        } => {
            !effect.is_proof_pure()
                || leaves.has(output.ty)
                || args.iter().any(|arg| leaves.has(arg.ty))
        }
        ResourceOp::IndirectCall { .. }
        | ResourceOp::RawMemory { .. }
        | ResourceOp::RawAddressAlias { .. }
        | ResourceOp::RawAddressView { .. }
        | ResourceOp::StorageOrigin { .. } => true,
        ResourceOp::Construct { output, inputs, .. } => {
            leaves.has(output.ty) || inputs.iter().any(|input| leaves.has(input.ty))
        }
        ResourceOp::Branch {
            output,
            condition,
            then_ops,
            then_value,
            else_ops,
            else_value,
            ..
        } => {
            leaves.has(output.ty)
                || leaves.has(condition.ty)
                || leaves.has(then_value.ty)
                || leaves.has(else_value.ty)
                || ops_have_owner_obligation_relevance(leaves, then_ops)
                || ops_have_owner_obligation_relevance(leaves, else_ops)
        }
        ResourceOp::Loop {
            condition_ops,
            condition,
            body_ops,
            ..
        } => {
            leaves.has(condition.ty)
                || ops_have_owner_obligation_relevance(leaves, condition_ops)
                || ops_have_owner_obligation_relevance(leaves, body_ops)
        }
        ResourceOp::Match {
            output,
            scrutinee,
            arms,
            ..
        } => {
            leaves.has(output.ty)
                || leaves.has(scrutinee.ty)
                || arms.iter().any(|arm| {
                    arm.bind_local
                        .as_ref()
                        .is_some_and(|place| leaves.has(place.ty))
                        || leaves.has(arm.value.ty)
                        || ops_have_owner_obligation_relevance(leaves, &arm.ops)
                })
        }
        ResourceOp::CallEffect { .. }
        | ResourceOp::CollectionSlotLifecycle { .. }
        | ResourceOp::CollectionStorageRelocate { .. }
        | ResourceOp::CollectionSlotDropTraversal { .. }
        | ResourceOp::CollectionSlotTransformRange { .. } => false,
    }
}

/// 所有者を含むかどうかは根の型だけで決まり、値の格納場所に依存しない。
/// 対象関数の選別では、射影そのものを保持せず判定結果のみを共有する。
struct OwnerLeafPresence<'a> {
    types: &'a TypeCtx,
    by_type: BTreeMap<TypeId, bool>,
}

impl OwnerLeafPresence<'_> {
    fn has(&mut self, ty: TypeId) -> bool {
        let types = self.types;
        *self
            .by_type
            .entry(ty)
            .or_insert_with(|| type_has_owner_leaf_projection(types, ty))
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;
    use alloc::vec;
    use alloc::vec::Vec;

    use crate::ast::Effect;
    use crate::span::Span;
    use crate::types::TypeCtx;

    use super::*;
    use crate::resource::model::{
        EffectOp, Place, RawAddressAliasKind, ResourceBlock, ResourceBlockId, ResourceCallTarget,
        ResourceLocal, ResourceTerminator,
    };

    #[test]
    fn owner_relevance_is_local_to_the_current_type_context() {
        let mut scalar_types = TypeCtx::new();
        let mut owner_types = TypeCtx::new();
        let scalar_ty = scalar_types.tuple(vec![scalar_types.i32(), scalar_types.i32()]);
        let owner_ty = owner_types.tuple(vec![owner_types.i32(), owner_types.str()]);
        assert_eq!(scalar_ty, owner_ty);
        let module = ResourceModule {
            functions: vec![function(
                "identity",
                vec![local("x", scalar_ty)],
                vec![ResourceOp::Read {
                    source: place("x", scalar_ty),
                    output: place("result", scalar_ty),
                    span: Span::dummy(),
                }],
                ResourceTerminator::Return {
                    value: Some(place("result", scalar_ty)),
                    span: Span::dummy(),
                },
                scalar_ty,
            )],
            entry: None,
            string_literals: Vec::new(),
        };
        let graph = ResourceSummaryDependencyGraph::build(&module);
        for (types, expected) in [
            (&scalar_types, false),
            (&owner_types, true),
            (&scalar_types, false),
        ] {
            assert_eq!(
                owner_obligation_relevant_functions(&module, types, &graph),
                vec![expected]
            );
        }
    }

    #[test]
    fn owner_obligation_relevance_skips_scalar_pure_function() {
        let types = TypeCtx::new();
        let i32_ty = types.i32();
        let module = ResourceModule {
            functions: vec![function(
                "scalar",
                vec![local("value", i32_ty)],
                vec![ResourceOp::Read {
                    source: place("value", i32_ty),
                    output: place("out", i32_ty),
                    span: Span::dummy(),
                }],
                ResourceTerminator::Return {
                    value: Some(place("out", i32_ty)),
                    span: Span::dummy(),
                },
                i32_ty,
            )],
            entry: None,
            string_literals: Vec::new(),
        };
        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(
            owner_obligation_relevant_functions(&module, &types, &graph),
            vec![false]
        );
    }

    #[test]
    fn owner_obligation_relevance_keeps_owner_signature_and_non_pure_call() {
        let types = TypeCtx::new();
        let str_ty = types.str();
        let i32_ty = types.i32();
        let module = ResourceModule {
            functions: vec![
                function(
                    "str_identity",
                    vec![local("value", str_ty)],
                    Vec::new(),
                    ResourceTerminator::Return {
                        value: Some(place("value", str_ty)),
                        span: Span::dummy(),
                    },
                    str_ty,
                ),
                function(
                    "impure_scalar_call",
                    Vec::new(),
                    vec![ResourceOp::Call {
                        output: place("out", i32_ty),
                        target: ResourceCallTarget::User {
                            name: "callee".into(),
                            scalar: None,
                            non_owning_address_view: false,
                            type_args: Vec::new(),
                        },
                        args: Vec::new(),
                        effect: EffectOp::UserCall {
                            name: "callee".into(),
                            effect: Effect::Impure,
                        },
                        span: Span::dummy(),
                    }],
                    ResourceTerminator::Return {
                        value: Some(place("out", i32_ty)),
                        span: Span::dummy(),
                    },
                    i32_ty,
                ),
            ],
            entry: None,
            string_literals: Vec::new(),
        };
        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(
            owner_obligation_relevant_functions(&module, &types, &graph),
            vec![true, true]
        );
    }

    #[test]
    fn owner_obligation_relevance_keeps_raw_address_alias_without_owner_type_leaf() {
        let types = TypeCtx::new();
        let i32_ty = types.i32();
        let module = ResourceModule {
            functions: vec![function(
                "raw_i32_alias",
                vec![local("raw", i32_ty)],
                vec![ResourceOp::RawAddressAlias {
                    source: place("raw", i32_ty),
                    target: place("raw_alias", i32_ty),
                    kind: RawAddressAliasKind::Transparent,
                    span: Span::dummy(),
                }],
                ResourceTerminator::Return {
                    value: None,
                    span: Span::dummy(),
                },
                types.unit(),
            )],
            entry: None,
            string_literals: Vec::new(),
        };
        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(
            owner_obligation_relevant_functions(&module, &types, &graph),
            vec![true]
        );
    }

    #[test]
    fn owner_obligation_relevance_distinguishes_pure_builtin_and_pure_user_calls() {
        let types = TypeCtx::new();
        let i32_ty = types.i32();
        let str_ty = types.str();
        let module = ResourceModule {
            functions: vec![
                function(
                    "pure_builtin_scalar_call",
                    Vec::new(),
                    vec![ResourceOp::Call {
                        output: place("out", i32_ty),
                        target: ResourceCallTarget::Builtin {
                            name: "scalar_builtin".into(),
                        },
                        args: Vec::new(),
                        effect: EffectOp::Pure,
                        span: Span::dummy(),
                    }],
                    ResourceTerminator::Return {
                        value: Some(place("out", i32_ty)),
                        span: Span::dummy(),
                    },
                    i32_ty,
                ),
                function(
                    "pure_user_scalar_call",
                    Vec::new(),
                    vec![ResourceOp::Call {
                        output: place("out", i32_ty),
                        target: ResourceCallTarget::User {
                            name: "callee".into(),
                            scalar: None,
                            non_owning_address_view: false,
                            type_args: Vec::new(),
                        },
                        args: Vec::new(),
                        effect: EffectOp::UserCall {
                            name: "callee".into(),
                            effect: Effect::Pure,
                        },
                        span: Span::dummy(),
                    }],
                    ResourceTerminator::Return {
                        value: Some(place("out", i32_ty)),
                        span: Span::dummy(),
                    },
                    i32_ty,
                ),
                function(
                    "pure_user_owner_call",
                    Vec::new(),
                    vec![ResourceOp::Call {
                        output: place("out", str_ty),
                        target: ResourceCallTarget::User {
                            name: "callee".into(),
                            scalar: None,
                            non_owning_address_view: false,
                            type_args: Vec::new(),
                        },
                        args: Vec::new(),
                        effect: EffectOp::UserCall {
                            name: "callee".into(),
                            effect: Effect::Pure,
                        },
                        span: Span::dummy(),
                    }],
                    ResourceTerminator::Return {
                        value: None,
                        span: Span::dummy(),
                    },
                    i32_ty,
                ),
            ],
            entry: None,
            string_literals: Vec::new(),
        };
        let graph = ResourceSummaryDependencyGraph::build(&module);

        assert_eq!(
            owner_obligation_relevant_functions(&module, &types, &graph),
            vec![false, false, true]
        );
    }

    fn function(
        name: &str,
        params: Vec<ResourceLocal>,
        ops: Vec<ResourceOp>,
        terminator: ResourceTerminator,
        result: crate::types::TypeId,
    ) -> ResourceFunction {
        ResourceFunction {
            name: name.into(),
            origin_name: name.into(),
            type_params: Vec::new(),
            params,
            result,
            effect: Effect::Pure,
            entry_block: ResourceBlockId(0),
            blocks: vec![ResourceBlock {
                id: ResourceBlockId(0),
                ops,
                terminator,
                span: Span::dummy(),
            }],
            span: Span::dummy(),
        }
    }

    fn local(name: &str, ty: crate::types::TypeId) -> ResourceLocal {
        ResourceLocal {
            name: name.into(),
            ty,
            mutable: false,
            place: place(name, ty),
        }
    }

    fn place(name: &str, ty: crate::types::TypeId) -> Place {
        Place::local(String::from(name), ty)
    }
}
