use alloc::vec;
use alloc::vec::Vec;

use super::effect_summary_seed_alias::ParameterSeedAliases;
use super::model::{Place, ResourceCallTarget, ResourceOp};
use super::place_utils::match_bind_payload_place;

pub(super) fn collect_parameter_descendant_places(
    ops: &[ResourceOp],
    aliases: &mut ParameterSeedAliases<'_>,
    places: &mut Vec<Place>,
) {
    for op in ops {
        match op {
            ResourceOp::FunctionValue {
                output,
                identity,
                value_kind,
                ..
            } => {
                aliases
                    .functions
                    .set_alias(output, identity.clone(), *value_kind);
            }
            ResourceOp::Expr { output, .. } => {
                aliases.collect_sources(output, places);
            }
            ResourceOp::Construct {
                output,
                kind,
                inputs,
                ..
            } => {
                aliases.collect_sources(output, places);
                for input in inputs {
                    aliases.collect_sources(input, places);
                }
                aliases.record_construct(output, kind, inputs);
            }
            ResourceOp::DeclareLocal {
                place, initializer, ..
            } => {
                aliases.collect_sources(place, places);
                if let Some(initializer) = initializer {
                    aliases.collect_sources(initializer, places);
                    aliases.record_copy(initializer, place);
                }
            }
            ResourceOp::Read { source, output, .. }
            | ResourceOp::Assign {
                target: output,
                value: source,
                ..
            }
            | ResourceOp::Move { source, output, .. }
            | ResourceOp::RawAddressAlias {
                source,
                target: output,
                ..
            }
            | ResourceOp::RawAddressView {
                source,
                target: output,
                ..
            } => {
                aliases.collect_sources(source, places);
                aliases.collect_sources(output, places);
                aliases.record_copy(source, output);
            }
            ResourceOp::Borrow { source, output, .. } => {
                aliases.collect_sources(source, places);
                aliases.collect_sources(output, places);
                aliases.record_borrow(source, output);
            }
            ResourceOp::Drop { place, .. } => {
                aliases.collect_sources(place, places);
            }
            ResourceOp::EndScope { locals, result, .. } => {
                for local in locals {
                    aliases.collect_sources(local, places);
                }
                if let Some(result) = result {
                    aliases.collect_sources(result, places);
                }
            }
            ResourceOp::IndirectCall {
                output,
                callee,
                args,
                ..
            } => {
                aliases.collect_sources(output, places);
                aliases.collect_sources(callee, places);
                for arg in args {
                    aliases.collect_sources(arg, places);
                }
                aliases.record_indirect_call(callee, args, output, places);
            }
            ResourceOp::Call { output, args, .. } | ResourceOp::RawMemory { output, args, .. } => {
                aliases.collect_sources(output, places);
                for arg in args {
                    aliases.collect_sources(arg, places);
                }
                if let ResourceOp::Call {
                    target: ResourceCallTarget::User { name, .. },
                    ..
                } = op
                {
                    aliases.record_call(name, args, output, places);
                }
            }
            ResourceOp::StorageOrigin { target, .. } => {
                aliases.collect_sources(target, places);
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
                aliases.collect_sources(output, places);
                aliases.collect_sources(condition, places);
                let mut then_aliases = aliases.clone();
                collect_parameter_descendant_places(then_ops, &mut then_aliases, places);
                then_aliases.collect_sources(then_value, places);
                let mut else_aliases = aliases.clone();
                collect_parameter_descendant_places(else_ops, &mut else_aliases, places);
                else_aliases.collect_sources(else_value, places);
                then_aliases.record_copy(then_value, output);
                else_aliases.record_copy(else_value, output);
                aliases.merge_paths(vec![then_aliases, else_aliases]);
            }
            ResourceOp::Loop {
                condition_ops,
                condition,
                body_ops,
                ..
            } => {
                let mut condition_aliases = aliases.clone();
                collect_parameter_descendant_places(condition_ops, &mut condition_aliases, places);
                condition_aliases.collect_sources(condition, places);
                collect_parameter_descendant_places(body_ops, aliases, places);
            }
            ResourceOp::Match {
                output,
                scrutinee,
                arms,
                ..
            } => {
                aliases.collect_sources(output, places);
                aliases.collect_sources(scrutinee, places);
                let mut paths = Vec::with_capacity(arms.len());
                for arm in arms {
                    let mut arm_aliases = aliases.clone();
                    if let Some(bind_local) = &arm.bind_local {
                        // 値で束縛したペイロードの由来を、対応する分岐の中だけで追跡する。
                        // 参照による束縛は分岐先頭の Borrow が処理する。
                        if let Some(payload) = match_bind_payload_place(scrutinee, arm, bind_local)
                        {
                            arm_aliases.record_copy(&payload, bind_local);
                        }
                        arm_aliases.collect_sources(bind_local, places);
                    }
                    collect_parameter_descendant_places(&arm.ops, &mut arm_aliases, places);
                    arm_aliases.collect_sources(&arm.value, places);
                    arm_aliases.record_copy(&arm.value, output);
                    paths.push(arm_aliases);
                }
                aliases.merge_paths(paths);
            }
            ResourceOp::CollectionSlotLifecycle { target, .. } => {
                aliases.collect_sources(target, places);
            }
            ResourceOp::CollectionStorageRelocate {
                old_storage,
                new_storage,
                ..
            } => {
                aliases.collect_sources(old_storage, places);
                aliases.collect_sources(new_storage, places);
            }
            ResourceOp::CollectionSlotDropTraversal {
                storage,
                initialized_count,
                ..
            } => {
                aliases.collect_sources(storage, places);
                aliases.collect_sources(initialized_count, places);
            }
            ResourceOp::CollectionSlotTransformRange {
                source_storage,
                source_initialized_count,
                output_storage,
                output_initialized_count,
                ..
            } => {
                aliases.collect_sources(source_storage, places);
                aliases.collect_sources(source_initialized_count, places);
                aliases.collect_sources(output_storage, places);
                aliases.collect_sources(output_initialized_count, places);
            }
            ResourceOp::CallEffect { .. } => {}
        }
    }
}
