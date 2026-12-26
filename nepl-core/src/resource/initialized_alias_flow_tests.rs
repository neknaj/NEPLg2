use alloc::string::{String, ToString};
use alloc::vec;

use crate::ast::Effect;
use crate::span::{FileId, Span};
use crate::types::{NominalStableTypeIdentity, NominalStableTypeKind, TypeCtx, TypeId, TypeKind};

use super::*;
use crate::resource::model::{
    EffectOp, Place, PlaceProjection, RawAddressViewKind, ResourceBlock, ResourceBlockId,
    ResourceCallTarget, ResourceFunction, ResourceLocal, ResourceModule, ResourceOffset,
    ResourceOp, ResourceTerminator,
};
use crate::resource::summary_dependency::ResourceSummaryDependencyGraph;
use crate::resource::{ResourceSummaryValueCache, ResourceSummaryValueCacheContext};
use crate::source_map::CompilerMemoryType;

#[test]
fn raw_alias_return_summaries_revisit_dependents_when_callee_changes() {
    let mut types = TypeCtx::new();
    let ty = mem_ptr_type(&mut types);
    let module = ResourceModule {
        functions: vec![
            wrapper_function("wrapper", "id", ty),
            identity_function("id", ty),
        ],
        entry: None,
        string_literals: vec![],
    };

    let summaries = compute_raw_cell_address_return_summaries(&module, &types);

    let id = summary(&summaries, "id");
    assert_eq!(id.aliases.len(), 1);
    assert_eq!(id.aliases[0].parameter_index, 0);
    let wrapper = summary(&summaries, "wrapper");
    assert_eq!(wrapper.aliases.len(), 1);
    assert_eq!(wrapper.aliases[0].parameter_index, 0);
}

#[test]
fn raw_alias_return_summaries_do_not_seed_plain_scalar_parameters() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let module = ResourceModule {
        functions: vec![identity_function("id_i32", ty)],
        entry: None,
        string_literals: vec![],
    };

    let summaries = compute_raw_cell_address_return_summaries(&module, &types);

    assert!(summaries.is_empty());
}

#[test]
fn raw_alias_return_summary_relevance_skips_scalar_only_functions() {
    let mut types = TypeCtx::new();
    let raw_ty = mem_ptr_type(&mut types);
    let scalar_ty = types.i32();
    let module = ResourceModule {
        functions: vec![
            wrapper_function("wrapper", "id", raw_ty),
            identity_function("id", raw_ty),
            identity_function("id_i32", scalar_ty),
        ],
        entry: None,
        string_literals: vec![],
    };

    let relevant = raw_alias_summary_relevant_functions(&module, &types);
    let dependency_graph = ResourceSummaryDependencyGraph::build(&module);
    let (summaries, recomputations) = compute_raw_cell_address_return_summaries_with_recomputations(
        &module,
        &types,
        &dependency_graph,
        None,
        None,
    ).expect("the alias analysis should converge");

    assert_eq!(relevant, vec![true, true, false]);
    assert_eq!(recomputations, 2);
    assert!(summaries.iter().all(|summary| summary.function != "id_i32"));
    assert_eq!(summary(&summaries, "wrapper").aliases.len(), 1);
    assert_eq!(summary(&summaries, "id").aliases.len(), 1);
}

#[test]
fn raw_alias_return_summary_value_cache_preseeds_non_empty_and_empty_functions() {
    let mut types = TypeCtx::new();
    let ty = mem_ptr_type(&mut types);
    types.mark_compiler_memory_type(ty, CompilerMemoryType::RawPointer);
    let module = ResourceModule {
        functions: vec![
            wrapper_function("wrapper", "id", ty),
            identity_function("id", ty),
            identity_function("bool_id", types.bool()),
        ],
        entry: None,
        string_literals: vec![],
    };
    let mut cache = ResourceSummaryValueCache::new();
    let mut context = ResourceSummaryValueCacheContext::new(7);
    context.insert_source_policy_hash(FileId(0), 100);
    let dependency_graph = ResourceSummaryDependencyGraph::build(&module);

    let (first_summaries, first_recomputations) =
        compute_raw_cell_address_return_summaries_with_recomputations(
            &module,
            &types,
            &dependency_graph,
            Some(&mut cache),
            Some(&context),
        ).expect("the alias analysis should converge");
    let (second_summaries, second_recomputations) =
        compute_raw_cell_address_return_summaries_with_recomputations(
            &module,
            &types,
            &dependency_graph,
            Some(&mut cache),
            Some(&context),
        ).expect("the alias analysis should converge");

    assert_eq!(first_recomputations, 2);
    assert_eq!(second_recomputations, 0);
    assert_eq!(
        summary(&first_summaries, "id"),
        summary(&second_summaries, "id")
    );
    assert_eq!(
        summary(&first_summaries, "wrapper"),
        summary(&second_summaries, "wrapper")
    );
    assert!(summary(&second_summaries, "id").aliases.len() == 1);
    assert!(second_summaries
        .iter()
        .all(|summary| summary.function != "bool_id"));

    let stats = cache.stats();
    assert_eq!(stats.resource_summary_value_raw_alias_return_entry_hits, 0);
    assert_eq!(stats.resource_summary_value_replay_hits, 2);
    assert_eq!(
        stats.resource_summary_value_raw_alias_return_entry_recomputed_ops,
        2
    );
}

#[test]
fn raw_alias_return_summaries_widen_recursive_storage_offsets() {
    let mut types = TypeCtx::new();
    let ty = mem_ptr_type(&mut types);
    types.mark_compiler_memory_type(ty, CompilerMemoryType::RawPointer);
    let module = ResourceModule {
        functions: vec![recursive_offset_function(
            "recursive_offset",
            ty,
            types.i32(),
        )],
        entry: None,
        string_literals: vec![],
    };

    let summaries = compute_raw_cell_address_return_summaries(&module, &types);

    let summary = summary(&summaries, "recursive_offset");
    assert!(summary
        .aliases
        .iter()
        .any(|alias| alias.parameter_projection
            == vec![PlaceProjection::StorageOffset(ResourceOffset::Unknown)]
            && alias.return_projection.is_empty()));
    assert!(summary.aliases.iter().all(|alias| alias
        .parameter_projection
        .len()
        .max(alias.return_projection.len())
        <= 2));
}

fn alias_path(
    ty: TypeId,
    parameter_projection: Vec<PlaceProjection>,
    return_projection: Vec<PlaceProjection>,
) -> RawCellAddressReturnAlias {
    RawCellAddressReturnAlias {
        conditional: false,
        parameter_index: 0,
        parameter_projection,
        parameter_ty: ty,
        return_projection,
        return_ty: ty,
    }
}

#[test]
fn raw_alias_updates_compare_the_relation_independently_of_branch_order() {
    let mut summaries = Vec::new();
    let mut names = SummaryNameIndex::new();
    let ty = TypeCtx::new().i32();
    let mut candidate = RawCellAddressReturnSummary {
        function: String::from("choose"),
        parameters: vec![place("x", ty)],
        aliases: vec![
            alias_path(
                ty,
                vec![],
                vec![PlaceProjection::EnumPayload {
                    variant: String::from("Ok"),
                }],
            ),
            alias_path(
                ty,
                vec![],
                vec![PlaceProjection::EnumPayload {
                    variant: String::from("Err"),
                }],
            ),
        ],
    };
    assert!(update_raw_cell_address_return_summary(
        &mut summaries,
        &mut names,
        candidate.clone()
    ));
    candidate.aliases.reverse();
    assert!(!update_raw_cell_address_return_summary(
        &mut summaries,
        &mut names,
        candidate
    ));
    assert_eq!(summaries[0].aliases.len(), 2);
}

#[test]
fn raw_alias_subsumption_keeps_cross_field_and_unknown_offset_relations() {
    let mut types = TypeCtx::new();
    let ty = mem_ptr_type(&mut types);
    let ptr = types.i32();
    let wrapped = PlaceProjection::EnumPayload {
        variant: String::from("Ok"),
    };
    let first = PlaceProjection::Field {
        index: 0,
        offset_bytes: 0,
    };
    let other = PlaceProjection::Field {
        index: 1,
        offset_bytes: 4,
    };
    let unknown = PlaceProjection::StorageOffset(ResourceOffset::Unknown);
    let parent = alias_path(ty, vec![], vec![wrapped.clone()]);
    let child = alias_path(
        ptr,
        vec![first.clone()],
        vec![wrapped.clone(), first.clone()],
    );
    let sibling = alias_path(ptr, vec![first.clone()], vec![wrapped.clone(), other]);
    let uncertain = alias_path(
        ptr,
        vec![first.clone(), unknown.clone()],
        vec![wrapped, first, unknown],
    );
    for (left, right) in [
        (parent.clone(), child.clone()),
        (child.clone(), parent.clone()),
    ] {
        let mut aliases = vec![];
        for alias in [left, right, sibling.clone(), uncertain.clone()] {
            push_unique_return_alias(&mut aliases, alias);
        }
        assert_eq!(
            aliases,
            vec![parent.clone(), sibling.clone(), uncertain.clone()]
        );
    }
    let mut different_argument = child;
    different_argument.parameter_index = 1;
    assert!(!raw_alias_subsumes(&parent, &different_argument));
}

#[test]
fn instantiated_return_mappings_preserve_only_consistent_aliases() {
    use crate::resource::initialized_alias_flow_apply::direct_return_mappings;

    let mut types = TypeCtx::new();
    let int = types.i32();
    let input = types.tuple(vec![int, int]);
    let result = types.tuple(vec![int, int]);
    let project = |index| PlaceProjection::TupleField {
        index,
        offset_bytes: index * 4,
    };
    let whole = alias_path(input, vec![], vec![]);
    let mut conditional = alias_path(result, vec![], vec![]);
    conditional.conditional = true;
    let target = ResourceCallTarget::User {
        name: String::from("forward"),
        type_args: vec![],
    };
    let map = |aliases| {
        let summaries = [RawCellAddressReturnSummary {
            function: String::from("forward"),
            parameters: vec![place("x", input)],
            aliases,
        }];
        direct_return_mappings(
            None,
            &place("out", result),
            &target,
            &[place("input", input)],
            &RawCellAddressReturnSummaryIndex::new(&summaries),
            &types,
        )
    };
    let duplicate = map(vec![conditional.clone(), whole.clone()]);
    assert_eq!(duplicate.len(), 1);
    assert!(!duplicate[0].conditional);
    assert!(map(vec![conditional])[0].conditional);

    for (source, destination, uncertain) in [
        (project(0), project(0), false),
        (project(0), project(1), true),
        (
            PlaceProjection::StorageOffset(ResourceOffset::Unknown),
            PlaceProjection::StorageOffset(ResourceOffset::Unknown),
            true,
        ),
    ] {
        let field = alias_path(int, vec![source], vec![destination]);
        let mappings = map(vec![whole.clone(), field]);
        assert_eq!(mappings.len(), 2);
        assert!(mappings.iter().all(|mapping| mapping.conditional == uncertain));
    }
}

#[test]
fn raw_alias_offsets_never_capture_a_caller_temporary_with_the_same_number() {
    use crate::resource::initialized_alias::RawCellAddressAliases;
    use crate::resource::initialized_alias_flow_projection::substitute_summary_projection_offsets;
    use crate::resource::model::ResourceId;
    use alloc::boxed::Box;

    let ty = TypeCtx::new().i32();
    let callee_local = Place::temporary(ResourceId(53), ty);
    let formal = place("index", ty);
    let summary = RawCellAddressReturnSummary {
        function: String::from("select"),
        parameters: vec![formal.clone()],
        aliases: vec![],
    };
    let offsets = [
        ResourceOffset::Symbolic {
            place: Box::new(callee_local.clone()),
        },
        ResourceOffset::ScaledSymbolic {
            place: Box::new(callee_local.clone()),
            scale: 4,
        },
        ResourceOffset::Symbolic {
            place: Box::new(formal.clone()),
        },
        ResourceOffset::ScaledSymbolic {
            place: Box::new(formal.clone()),
            scale: 4,
        },
        ResourceOffset::Offset {
            place: Box::new(formal.clone()),
            offset: -3,
        },
        ResourceOffset::ScaledOffset {
            place: Box::new(formal),
            scale: 4,
            offset: 1,
        },
    ]
    .map(PlaceProjection::StorageOffset);
    let mut caller = RawCellAddressAliases::default();
    caller.set_i32_value(&callee_local, 17);
    let projected = substitute_summary_projection_offsets(
        Some(&caller),
        &offsets,
        &summary,
        &[Place::i32_constant(2, ty)],
    );
    assert_eq!(
        projected,
        [
            ResourceOffset::Unknown,
            ResourceOffset::Unknown,
            ResourceOffset::Known(2),
            ResourceOffset::Known(8),
            ResourceOffset::Unknown,
            ResourceOffset::Known(12),
        ]
        .map(PlaceProjection::StorageOffset)
    );
}

#[test]
fn a_conditional_return_cannot_prove_that_either_input_is_the_output() {
    use crate::resource::initialized_alias::RawCellAddressAliases;
    let mut types = TypeCtx::new();
    let ty = mem_ptr_type(&mut types);
    types.mark_compiler_memory_type(ty, CompilerMemoryType::RawPointer);
    let out = place("out", ty);
    let choose = function(
        "choose",
        vec![local("left", ty), local("right", ty)],
        vec![ResourceOp::Branch {
            output: out.clone(),
            condition: place("cond", types.bool()),
            condition_fact: None,
            then_ops: vec![],
            then_value: place("left", ty),
            else_ops: vec![],
            else_value: place("right", ty),
            span: Span::dummy(),
        }],
        ResourceTerminator::Return {
            value: Some(out),
            span: Span::dummy(),
        },
        ty,
    );
    let module = ResourceModule {
        functions: vec![choose],
        entry: None,
        string_literals: vec![],
    };
    let summaries = compute_raw_cell_address_return_summaries(&module, &types);
    assert_eq!(summary(&summaries, "choose").aliases.len(), 2);
    let summary_index = RawCellAddressReturnSummaryIndex::new(&summaries);
    let target = ResourceCallTarget::User {
        name: String::from("choose"),
        type_args: vec![],
    };
    let actual = [place("a", ty), place("b", ty)];
    let output = place("result", ty);
    let mut aliases = RawCellAddressAliases::default();
    for input in &actual {
        aliases.mark(input);
    }
    assert!(apply_direct_call_raw_alias_summary(
        &mut aliases,
        &output,
        &target,
        &actual,
        &summary_index,
        &types,
    ));
    assert_eq!(aliases.aliases_for(&output), vec![output.clone()]);
    let candidates = aliases.possible_aliases_for(&output);
    for input in &actual {
        assert!(candidates.contains(input));
    }
}

#[test]
fn only_an_input_returned_along_every_path_is_a_definite_alias_through_a_wrapper() {
    use crate::resource::initialized_alias::RawCellAddressAliases;
    use crate::resource::model::RawMemoryOp;

    let mut types = TypeCtx::new();
    let ty = mem_ptr_type(&mut types);
    types.mark_compiler_memory_type(ty, CompilerMemoryType::RawPointer);
    for allocate in [false, true] {
        let out = place("out", ty);
        let fresh = place("fresh", ty);
        let input = place("x", ty);
        let choose = function(
            "choose",
            vec![local("x", ty)],
            vec![ResourceOp::Branch {
                output: out.clone(),
                condition: place("cond", types.bool()),
                condition_fact: None,
                then_ops: vec![],
                then_value: input.clone(),
                else_ops: if allocate {
                    vec![ResourceOp::RawMemory {
                        operation: RawMemoryOp::Alloc,
                        output: fresh.clone(),
                        args: vec![Place::i32_constant(4, types.i32())],
                        span: Span::dummy(),
                    }]
                } else {
                    vec![]
                },
                else_value: if allocate { fresh } else { input },
                span: Span::dummy(),
            }],
            ResourceTerminator::Return {
                value: Some(out),
                span: Span::dummy(),
            },
            ty,
        );
        let module = ResourceModule {
            functions: vec![wrapper_function("forward", "choose", ty), choose],
            entry: None,
            string_literals: vec![],
        };
        let summaries = compute_raw_cell_address_return_summaries(&module, &types);
        let index = RawCellAddressReturnSummaryIndex::new(&summaries);
        for name in ["choose", "forward"] {
            let target = ResourceCallTarget::User {
                name: String::from(name),
                type_args: vec![],
            };
            let actual = place("argument", ty);
            let output = place("result", ty);
            let mut aliases = RawCellAddressAliases::default();
            aliases.mark(&actual);
            assert!(apply_direct_call_raw_alias_summary(
                &mut aliases,
                &output,
                &target,
                core::slice::from_ref(&actual),
                &index,
                &types,
            ));
            assert!(aliases.possible_aliases_for(&output).contains(&actual));
            assert_eq!(
                aliases.aliases_for(&output).contains(&actual),
                !allocate,
                "{name}"
            );
        }
    }
}

#[test]
fn payload_alias_requires_agreement_only_on_paths_that_can_return_its_tag() {
    use crate::resource::initialized_alias::RawCellAddressAliases;

    let types = TypeCtx::new();
    let ty = types.i32();
    let output = place("view", ty);
    let payload = output.clone().with_projection(
        PlaceProjection::EnumPayload {
            variant: String::from("Data"),
        },
        ty,
    );
    let argument = place("ptr", ty);
    let mut data = RawCellAddressAliases::default();
    data.mark(&argument);
    data.copy_alias_if_tracked(&argument, &payload);
    let mut other = RawCellAddressAliases::default();
    other.mark(&argument);
    for (tag, definite) in [
        (Some("View::Empty"), true),
        (Some("View::Data"), false),
        (None, false),
    ] {
        for reversed in [false, true] {
            let mut paths = [data.clone(), other.clone()];
            let mut variants = [Some("View::Data"), tag];
            if reversed {
                paths.reverse();
                variants.reverse();
            }
            let joined = RawCellAddressAliases::merge_return_paths(&paths, &output, &variants);
            assert_eq!(joined.aliases_for(&payload).contains(&argument), definite);
            assert!(joined.possible_aliases_for(&payload).contains(&argument));
        }
    }
}

fn summary<'a>(
    summaries: &'a [RawCellAddressReturnSummary],
    function: &str,
) -> &'a RawCellAddressReturnSummary {
    summaries
        .iter()
        .find(|summary| summary.function == function)
        .expect("summary should exist")
}

fn identity_function(name: &str, ty: TypeId) -> ResourceFunction {
    let input = place("x", ty);
    function(
        name,
        vec![local("x", ty)],
        vec![],
        ResourceTerminator::Return {
            value: Some(input),
            span: Span::dummy(),
        },
        ty,
    )
}

fn wrapper_function(name: &str, callee: &str, ty: TypeId) -> ResourceFunction {
    let input = place("x", ty);
    let output = place("out", ty);
    function(
        name,
        vec![local("x", ty)],
        vec![ResourceOp::Call {
            output: output.clone(),
            target: ResourceCallTarget::User {
                name: callee.to_string(),
                type_args: vec![],
            },
            args: vec![input],
            effect: EffectOp::Pure,
            span: Span::dummy(),
        }],
        ResourceTerminator::Return {
            value: Some(output),
            span: Span::dummy(),
        },
        ty,
    )
}

fn recursive_offset_function(name: &str, ty: TypeId, bool_ty: TypeId) -> ResourceFunction {
    let input = place("x", ty);
    let next = place("next", ty);
    let recursive = place("recursive", ty);
    let output = place("out", ty);
    let offset_input = input
        .clone()
        .with_projection(PlaceProjection::StorageOffset(ResourceOffset::Known(1)), ty);
    function(
        name,
        vec![local("x", ty)],
        vec![ResourceOp::Branch {
            output: output.clone(),
            condition: place("cond", bool_ty),
            condition_fact: None,
            then_ops: vec![ResourceOp::RawAddressView {
                source: offset_input.clone(),
                target: next.clone(),
                kind: RawAddressViewKind::Offset,
                span: Span::dummy(),
            }],
            then_value: next,
            else_ops: vec![
                ResourceOp::RawAddressView {
                    source: offset_input,
                    target: recursive.clone(),
                    kind: RawAddressViewKind::Offset,
                    span: Span::dummy(),
                },
                ResourceOp::Call {
                    output: recursive.clone(),
                    target: ResourceCallTarget::User {
                        name: name.to_string(),
                        type_args: vec![],
                    },
                    args: vec![recursive.clone()],
                    effect: EffectOp::Pure,
                    span: Span::dummy(),
                },
            ],
            else_value: recursive,
            span: Span::dummy(),
        }],
        ResourceTerminator::Return {
            value: Some(output),
            span: Span::dummy(),
        },
        ty,
    )
}

fn function(
    name: &str,
    params: Vec<ResourceLocal>,
    ops: Vec<ResourceOp>,
    terminator: ResourceTerminator,
    result: TypeId,
) -> ResourceFunction {
    ResourceFunction {
        name: name.to_string(),
        origin_name: name.to_string(),
        type_params: Vec::new(),
        params,
        result,
        effect: Effect::Pure,
        entry_block: ResourceBlockId(0),
        blocks: vec![ResourceBlock {
            id: ResourceBlockId(0),
            ops,
            terminator,
            span: Span::new(FileId(0), 0, 1),
        }],
        span: Span::new(FileId(0), 0, 1),
    }
}

fn local(name: &str, ty: TypeId) -> ResourceLocal {
    ResourceLocal {
        name: name.to_string(),
        ty,
        mutable: false,
        place: place(name, ty),
    }
}

fn place(name: &str, ty: TypeId) -> Place {
    Place::local(String::from(name), ty)
}

fn mem_ptr_type(types: &mut TypeCtx) -> TypeId {
    let raw = types.i32();
    types.register_named_with_stable_identity(
        String::from("MemPtr"),
        TypeKind::Struct {
            name: String::from("MemPtr"),
            type_params: vec![],
            fields: vec![raw],
            field_names: vec![String::from("raw")],
        },
        NominalStableTypeIdentity::new(
            NominalStableTypeKind::Struct,
            String::from("/test/mem.nepl"),
            String::from("MemPtr"),
            0,
            1,
        ),
    )
}
