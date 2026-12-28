#!/usr/bin/env node

const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');
const CORE_SRC_DIR = path.join(ROOT, 'nepl-core', 'src');
const RESOURCE_DIR = path.join(ROOT, 'nepl-core', 'src', 'resource');

const resourceFiles = fs.readdirSync(RESOURCE_DIR).filter((name) => name.endsWith('.rs'));
const resourceSources = new Map();

function readResource(name) {
    if (!resourceSources.has(name)) {
        const text = fs.readFileSync(path.join(RESOURCE_DIR, name), 'utf8');
        resourceSources.set(name, text.replace(/\r\n/g, '\n'));
    }
    return resourceSources.get(name);
}

function readCoreSrc(name) {
    return fs.readFileSync(path.join(CORE_SRC_DIR, name), 'utf8').replace(/\r\n/g, '\n');
}

function assert(condition, message) {
    if (!condition) {
        throw new Error(message);
    }
}

function assertFile(name) {
    const filePath = path.join(RESOURCE_DIR, name);
    assert(fs.existsSync(filePath), `missing resource module: ${name}`);
    return readResource(name);
}

function assertMissing(name) {
    const filePath = path.join(RESOURCE_DIR, name);
    assert(!fs.existsSync(filePath), `${name} must not be reintroduced as a monolithic checker`);
}

function assertContains(text, needle, source) {
    assert(text.includes(needle), `${source} must contain ${needle}`);
}

function assertNotContains(text, needle, source) {
    assert(!text.includes(needle), `${source} must not contain ${needle}`);
}

function assertMatches(text, pattern, source) {
    assert(pattern.test(text), `${source} must match ${pattern}`);
}

function braceBlock(text, signature, source) {
    const start = text.indexOf(signature);
    assert(start >= 0, `${source} must contain ${signature}`);
    const open = text.indexOf('{', start);
    assert(open >= 0, `${source} must contain ${signature} body`);
    let depth = 0;
    for (let i = open; i < text.length; i += 1) {
        const ch = text[i];
        if (ch === '{') {
            depth += 1;
        } else if (ch === '}') {
            depth -= 1;
            if (depth === 0) {
                return text.slice(open + 1, i);
            }
        }
    }
    throw new Error(`${source} has unterminated body for ${signature}`);
}

function escapeRegExp(text) {
    return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function declaredResourceFiles(modText) {
    const files = new Set();
    for (const match of modText.matchAll(/^[ \t]*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;/gm)) {
        files.add(`${match[1]}.rs`);
    }
    for (const name of resourceFiles) {
        const source = readResource(name);
        for (const match of source.matchAll(/^[ \t]*#\[path\s*=\s*"([^"]+\.rs)"\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*;/gm)) {
            files.add(match[1]);
        }
    }
    return files;
}

function assertUsesResourceModuleSymbol(text, moduleName, symbolName, source) {
    const directImport = `super::${moduleName}::${symbolName}`;
    const groupedImport = new RegExp(
        `super::${escapeRegExp(moduleName)}::\\{[^}]*\\b${escapeRegExp(symbolName)}\\b[^}]*\\}`,
    );
    assert(
        text.includes(directImport) || groupedImport.test(text),
        `${source} must import ${symbolName} from super::${moduleName}`,
    );
}

const mod = assertFile('mod.rs');
const resourcePrimitivesCompilerMemory = readCoreSrc(
    path.join('resource_primitives', 'compiler_memory.rs'),
);
const typeCtxSource = readCoreSrc('types.rs');
const typecheckDriver = readCoreSrc(path.join('typecheck', 'driver.rs'));
assertMissing('check.rs');

for (const moduleName of [
    'address_projection.rs',
    'initialized.rs',
    'borrow_check.rs',
    'borrow_summary.rs',
    'borrow_state.rs',
    'cell_state.rs',
    'cell_state_raw_copy.rs',
    'cell_state_raw_range.rs',
    'cell_state_raw_range_append.rs',
    'cell_state_raw_range_cover.rs',
    'cell_state_raw_range_cover_tests.rs',
    'cell_state_raw_range_count.rs',
    'cell_state_raw_range_merge.rs',
    'cell_state_raw_range_model.rs',
    'cell_state_raw_range_copy.rs',
    'cell_state_raw_range_offset.rs',
    'cell_state_raw_range_value.rs',
    'cell_state_raw_range_value_alias.rs',
    'cell_state_raw_range_value_alias_tests.rs',
    'cell_state_tests.rs',
    'collection_slot_drop_traversal_certified.rs',
    'collection_slot_drop_proof.rs',
    'collection_slot_drop_traversal.rs',
    'collection_slot_drop_traversal_known_range.rs',
    'collection_slot_drop_traversal_range.rs',
    'collection_slot_drop_traversal_slots.rs',
    'collection_slot_drop_traversal_summary.rs',
    'collection_slot_drop_traversal_symbolic_range.rs',
    'collection_slot_lifecycle.rs',
    'collection_slot_lifecycle_model.rs',
    'collection_slot_lifecycle_storage_tests.rs',
    'collection_slot_lifecycle_tests.rs',
    'collection_slot_lifecycle_transition.rs',
    'collection_slot_lifecycle_type_tests.rs',
    'collection_slot_owner_transfer.rs',
    'collection_slot_owner_transfer_proof.rs',
    'collection_slot_payload_tracking.rs',
    'collection_slot_state_alias.rs',
    'collection_slot_state_identity.rs',
    'collection_slot_summary_apply.rs',
    'collection_slot_summary_apply_return_path.rs',
    'collection_slot_summary_build.rs',
    'collection_slot_summary_build_drop_traversal.rs',
    'collection_slot_summary_build_event.rs',
    'collection_slot_summary_build_nested.rs',
    'collection_slot_summary_build_ops.rs',
    'collection_slot_summary_build_ops_tests.rs',
    'collection_slot_summary_build_range_bound.rs',
    'collection_slot_summary_build_range_certificate.rs',
    'collection_slot_summary_build_range_certificate_test_support.rs',
    'collection_slot_summary_build_range_certificate_tests.rs',
    'collection_slot_summary_build_range_lifetime.rs',
    'collection_slot_summary_build_range_lifetime_test_support.rs',
    'collection_slot_summary_build_range_lifetime_tests.rs',
    'collection_slot_summary_build_range_preserve.rs',
    'collection_slot_summary_build_range_preserve_op.rs',
    'collection_slot_summary_build_range_preserve_witness.rs',
    'collection_slot_summary_build_range_preserve_witness_op.rs',
    'collection_slot_summary_build_range_preserve_tests.rs',
    'collection_slot_summary_build_range_step.rs',
    'collection_slot_summary_build_range_step_expr.rs',
    'collection_slot_summary_build_tests.rs',
    'collection_slot_summary_build_value_cache.rs',
    'collection_slot_summary_build_range_witness.rs',
    'collection_slot_summary_build_range_witness_drop.rs',
    'collection_slot_summary_build_state.rs',
    'collection_slot_summary_event_apply_proof.rs',
    'collection_slot_summary_event_proof.rs',
    'collection_slot_summary_match_state.rs',
    'collection_slot_summary_model.rs',
    'collection_slot_summary_projection.rs',
    'collection_slot_summary_replay.rs',
    'collection_slot_summary_replay_drop_traversal.rs',
    'collection_slot_summary_replay_range_certificate_tests.rs',
    'collection_slot_summary_return.rs',
    'collection_slot_summary_return_build.rs',
    'collection_slot_summary_return_call.rs',
    'collection_slot_summary_return_collect.rs',
    'collection_slot_summary_return_model.rs',
    'collection_slot_summary_return_path.rs',
    'collection_slot_summary_return_path_call.rs',
    'collection_slot_summary_return_path_condition.rs',
    'collection_slot_summary_return_path_control.rs',
    'collection_slot_summary_return_path_model.rs',
    'collection_slot_summary_return_path_slots.rs',
    'collection_slot_summary_return_path_state.rs',
    'collection_slot_summary_return_path_value.rs',
    'collection_slot_summary_return_path_variant.rs',
    'collection_slot_summary_return_state.rs',
    'collection_slot_summary_target.rs',
    'collection_slot_summary_target_tests.rs',
    'collection_slot_summary_translate.rs',
    'collection_slot_summary_translate_drop.rs',
    'collection_slot_summary_relevance_tests.rs',
    'collection_slot_summary_return_unique.rs',
    'collection_slot_summary_return_value.rs',
    'collection_slot_storage_release_proof.rs',
    'collection_slot_state_merge.rs',
    'collection_slot_state_merge_tests.rs',
    'collection_slot_state_release.rs',
    'collection_slot_state_release_alias.rs',
    'collection_slot_state_release_alias_precondition.rs',
    'collection_slot_state_release_tests.rs',
    'collection_slot_state_relocate.rs',
    'collection_slot_state_relocate_tests.rs',
    'collection_slot_state_return.rs',
    'collection_slot_state_table.rs',
    'collection_slot_state_table_tests.rs',
    'collection_slot_state_transfer.rs',
    'collection_slot_state_transfer_tests.rs',
    'collection_slot_storage_carrier_tests.rs',
    'collection_slot_storage_carrier_walk.rs',
    'owner_check.rs',
    'owner_check_utils.rs',
    'owner_consumption.rs',
    'owner_consumption_extent.rs',
    'owner_drop.rs',
    'owner_expr.rs',
    'owner_external_io.rs',
    'owner_host_direct_span.rs',
    'owner_host_memory_span.rs',
    'owner_host_memory_summary.rs',
    'owner_extent.rs',
    'owner_extent_check.rs',
    'owner_extent_compare.rs',
    'owner_extent_coverage.rs',
    'owner_extent_coverage_place.rs',
    'owner_extent_expected.rs',
    'owner_extent_summary.rs',
    'owner_external_io_payload.rs',
    'owner_flow.rs',
    'owner_host_dependent_span.rs',
    'owner_host_iov_descriptor.rs',
    'owner_host_payload_extent.rs',
    'owner_host_size_outputs.rs',
    'owner_match_payload.rs',
    'owner_raw_view.rs',
    'owner_raw_memory.rs',
    'owner_raw_memory_cell.rs',
    'owner_raw_memory_span.rs',
    'owner_raw_view_model.rs',
    'owner_raw_view_table.rs',
    'owner_summary.rs',
    'owner_summary_canonicalize.rs',
    'owner_summary_consumed.rs',
    'owner_summary_host_size_return.rs',
    'owner_summary_i32_condition_leaf.rs',
    'owner_summary_i32_leaf.rs',
    'owner_summary_owner_token_leaf.rs',
    'owner_summary_owner_token_leaf_tests.rs',
    'owner_summary_owner_token_type.rs',
    'owner_summary_parameters.rs',
    'owner_summary_raw_alias.rs',
    'owner_summary_raw_alias_branch.rs',
    'owner_summary_raw_alias_walk.rs',
    'owner_summary_raw_i32_leaf.rs',
    'owner_summary_type_size_return.rs',
    'owner_summary_type_params.rs',
    'owner_summary_variant_build.rs',
    'owner_summary_variant_conditions.rs',
    'owner_summary_variant_construct.rs',
    'owner_summary_variant_i32_conditions.rs',
    'owner_summary_variant_path_conditions.rs',
    'owner_summary_variant_payload_conditions.rs',
    'owner_summary_variant_paths.rs',
    'owner_summary_variant_return.rs',
    'owner_summary_variant_return_sources.rs',
    'owner_summary_update.rs',
    'owner_summary_leaf.rs',
    'owner_summary_raw_consumption.rs',
    'owner_summary_raw_transfer_tests.rs',
    'owner_summary_raw_use.rs',
    'owner_summary_raw_use_branch.rs',
    'owner_summary_raw_use_call.rs',
    'owner_summary_raw_use_return.rs',
    'owner_summary_raw_use_walk.rs',
    'owner_summary_raw_view_return.rs',
    'owner_summary_update_tests.rs',
    'owner_summary_record.rs',
    'owner_summary_seed_leaf.rs',
    'owner_summary_size_return.rs',
    'owner_summary_storage_origin.rs',
    'owner_summary_variant_leaf.rs',
    'owner_summary_variant_projection.rs',
    'owner_return.rs',
    'owner_return_apply.rs',
    'owner_return_apply_consumption.rs',
    'owner_return_apply_extent.rs',
    'owner_return_unknown.rs',
    'owner_return_view.rs',
    'owner_variant.rs',
    'owner_variant_apply.rs',
    'owner_variant_condition_truth.rs',
    'owner_variant_lifecycle.rs',
    'owner_variant_record.rs',
    'owner_variant_source_list.rs',
    'owner_variant_unreachable.rs',
    'owner_variant_utils.rs',
    'owner_variant_value_condition.rs',
    'result_variant.rs',
    'variant_name.rs',
    'summary.rs',
    'summary_dependency.rs',
    'summary_index.rs',
    'summary_worklist.rs',
    'summary_worklist_order.rs',
    'summary_worklist_tests.rs',
    'timing.rs',
    'effect.rs',
    'effect_checked_memptr.rs',
    'effect_check.rs',
    'effect_counts.rs',
    'effect_counts_host.rs',
    'effect_counts_raw.rs',
    'effect_diagnostic.rs',
    'effect_summary.rs',
    'effect_summary_identity.rs',
    'effect_summary_identity_seed.rs',
    'effect_summary_identity_replay_tests.rs',
    'effect_summary_identity_tests.rs',
    'effect_summary_pointer.rs',
    'effect_summary_pointer_filter.rs',
    'effect_summary_pointer_seed.rs',
    'effect_summary_projection.rs',
    'effect_summary_seed.rs',
    'effect_summary_seed_alias.rs',
    'effect_summary_seed_walk.rs',
    'effect_identity.rs',
    'effect_match.rs',
    'effect_place_prefix.rs',
    'effect_pointer_alias.rs',
    'effect_raw_provenance.rs',
    'effect_raw_memory_identity.rs',
    'effect_return_escape.rs',
    'effect_return_escape_tests.rs',
    'effect_return_identity.rs',
    'effect_return_owner_type.rs',
    'effect_return_pointer.rs',
    'effect_return_protection.rs',
    'effect_return_summary_filter.rs',
    'effect_return_summary_filter_tests.rs',
    'coverage.rs',
    'hir_definition_index.rs',
    'coverage_hir.rs',
    'coverage_hir_projection.rs',
    'coverage_hir_projection_aggregate.rs',
    'coverage_hir_raw.rs',
    'coverage_hir_scope.rs',
    'coverage_hir_transparent.rs',
    'coverage_kind.rs',
    'coverage_operation.rs',
    'coverage_resource.rs',
    'coverage_resource_collection_slot.rs',
    'coverage_resource_place.rs',
    'dump.rs',
    'drop_call_identity.rs',
    'drop_elaboration.rs',
    'drop_elaboration_bindings.rs',
    'drop_elaboration_validate.rs',
    'drop_model.rs',
    'drop_plan.rs',
    'drop_plan_assignment.rs',
    'drop_point_path.rs',
    'drop_point_resolve.rs',
    'drop_point_resolve_assignment.rs',
    'drop_requirement.rs',
    'lower_collection_slot.rs',
    'lower_drop_call.rs',
    'lower_collection_slot_relocate_tests.rs',
    'lower_collection_slot_tests.rs',
    'lower_raw_address.rs',
    'lower_raw_address_offset.rs',
    'lower_raw_address_place.rs',
    'lower_raw_address_return.rs',
    'lower_raw_address_return_util.rs',
    'lower_raw_memory.rs',
    'lower_temporary_scope.rs',
    'lower_temporary_scope_op.rs',
    'report.rs',
    'shadow.rs',
    'initialized_alias.rs',
    'initialized_alias_difference.rs',
    'initialized_alias_difference_flow.rs',
    'initialized_alias_flow.rs',
    'initialized_alias_i32.rs',
    'initialized_alias_i32_bounds.rs',
    'initialized_alias_i32_condition.rs',
    'initialized_alias_i32_condition_context.rs',
    'initialized_alias_i32_condition_memo.rs',
    'initialized_alias_i32_condition_tests.rs',
    'initialized_alias_i32_facts.rs',
    'initialized_alias_i32_offset.rs',
    'initialized_alias_offset.rs',
    'initialized_alias_i32_relation_condition.rs',
    'initialized_alias_i32_scalar_alias.rs',
    'initialized_alias_origin.rs',
    'initialized_alias_origin_tests.rs',
    'initialized_alias_rank.rs',
    'initialized_alias_relation.rs',
    'initialized_alias_relation_flow.rs',
    'initialized_alias_relation_op.rs',
    'initialized_alias_scalar.rs',
    'initialized_alias_scalar_copy.rs',
    'initialized_alias_scale.rs',
    'initialized_alias_test_support.rs',
    'initialized_alias_utils.rs',
    'initialized_alias_tests.rs',
    'initialized_alias_raw_view_tests.rs',
    'initialized_call_args.rs',
    'initialized_call_effect.rs',
    'initialized_collection_slot_alias.rs',
    'initialized_collection_slot_apply.rs',
    'initialized_collection_slot_dispatch.rs',
    'initialized_collection_slot_proof.rs',
    'initialized_collection_slot_relocate.rs',
    'initialized_collection_slot_tests.rs',
    'initialized_collection_slot_transfer.rs',
    'initialized_control.rs',
    'initialized_control_slot_transfer.rs',
    'initialized_availability.rs',
    'initialized_availability_collection.rs',
    'initialized_availability_diagnostic.rs',
    'initialized_drop_assignment.rs',
    'initialized_drop_requirement.rs',
    'initialized_drop_scope.rs',
    'i32_call_facts.rs',
    'i32_call_facts_scale.rs',
    'i32_call_facts_scale_tests.rs',
    'i32_call_facts_tests.rs',
    'i32_extent_proof.rs',
    'i32_scalar_return_facts_tests.rs',
    'initialized_external_io.rs',
    'external_io_iov_layout.rs',
    'host_dependent_length.rs',
    'host_memory_address.rs',
    'host_memory_contract.rs',
    'host_memory_contract_tests.rs',
    'host_size_contract.rs',
    'initialized_external_io_effect.rs',
    'initialized_external_io_input.rs',
    'initialized_external_io_iov.rs',
    'initialized_external_io_payload.rs',
    'initialized_function_check_value_cache.rs',
    'initialized_host_dependent.rs',
    'initialized_op_dispatch.rs',
    'initialized_path_state.rs',
    'initialized_path_state_merge.rs',
    'initialized_path_state_tests.rs',
    'initialized_raw_fill.rs',
    'initialized_raw_memory.rs',
    'initialized_raw_memory_access.rs',
    'initialized_raw_memory_bulk.rs',
    'initialized_raw_memory_dealloc_collection.rs',
    'raw_cell_lifecycle.rs',
    'raw_cell_lifecycle_alias.rs',
    'raw_cell_lifecycle_alias_tests.rs',
    'raw_cell_value_flow.rs',
    'raw_cell_value_flow_alias.rs',
    'raw_cell_value_flow_alias_candidates.rs',
    'raw_cell_value_flow_cell.rs',
    'raw_cell_value_flow_proof.rs',
    'raw_cell_value_flow_alias_scaled_tests.rs',
    'raw_cell_value_flow_alias_tests.rs',
    'raw_cell_value_flow_tests.rs',
    'initialized_rekey.rs',
    'initialized_scalar_flow.rs',
    'initialized_scalar_flow_value_cache.rs',
    'initialized_scalar_flow_value_cache_tests.rs',
    'initialized_scalar_flow_return_facts.rs',
    'initialized_scalar_flow_ops.rs',
    'initialized_scalar_flow_variant.rs',
    'initialized_str_layout.rs',
    'initialized_summary.rs',
    'initialized_alias_flow_apply.rs',
    'initialized_alias_flow_projection.rs',
    'initialized_alias_flow_raw.rs',
    'initialized_alias_flow_value_projection.rs',
    'initialized_alias_host_size.rs',
    'initialized_summary_apply.rs',
    'initialized_summary_apply_param.rs',
    'initialized_summary_apply_return.rs',
    'initialized_summary_build.rs',
    'initialized_summary_build_relevance.rs',
    'initialized_summary_build_tests.rs',
    'initialized_function_check_value_cache_tests.rs',
    'initialized_summary_build_value_cache_tests.rs',
    'initialized_summary_byte_range_model.rs',
    'initialized_summary_cells.rs',
    'initialized_summary_condition.rs',
    'initialized_summary_indirect_release.rs',
    'initialized_summary_param_byte_range_count.rs',
    'initialized_summary_param_byte_ranges.rs',
    'initialized_summary_param_cells.rs',
    'initialized_summary_raw_release.rs',
    'initialized_summary_release.rs',
    'initialized_summary_release_build.rs',
    'initialized_summary_release_build_tests.rs',
    'initialized_summary_release_model.rs',
    'initialized_summary_seed.rs',
    'initialized_summary_seed_tests.rs',
    'initialized_summary_return_byte_range_count.rs',
    'initialized_summary_return_byte_ranges.rs',
    'initialized_summary_variant_build.rs',
    'initialized_summary_variant_build_tests.rs',
    'initialized_summary_variant_condition.rs',
    'initialized_summary_variant_model.rs',
    'initialized_summary_variant_requirement.rs',
    'initialized_summary_variant_type.rs',
    'initialized_summary_variant_merge.rs',
    'initialized_variant.rs',
    'initialized_variant_count.rs',
    'compiler_memory_place.rs',
    'compiler_memory_place_tests.rs',
    'lower_call.rs',
    'lower_aggregate.rs',
    'lower_aggregate_projection.rs',
    'lower_aggregate_selector.rs',
    'lower_condition.rs',
    'lower_layout_intrinsic.rs',
    'model.rs',
    'scalar_definition.rs',
    'scalar_primitive.rs',
    'owner_control.rs',
    'owner_drop_scope.rs',
    'owner_state.rs',
    'place_utils.rs',
    'raw_pointer_type.rs',
    'resource_summary_value_cache.rs',
    'storage_origin.rs',
    'type_var.rs',
]) {
    assertFile(moduleName);
}

for (const moduleDecl of [
    'mod address_projection;',
    'mod initialized;',
    'mod borrow_check;',
    'mod borrow_summary;',
    'mod borrow_state;',
    'mod cell_state;',
    'mod cell_state_raw_copy;',
    'mod cell_state_raw_range;',
    'mod cell_state_raw_range_append;',
    'mod cell_state_raw_range_cover;',
    'mod cell_state_raw_range_cover_tests;',
    'mod cell_state_raw_range_count;',
    'mod cell_state_raw_range_merge;',
    'mod cell_state_raw_range_model;',
    'mod cell_state_raw_range_copy;',
    'mod cell_state_raw_range_offset;',
    'mod cell_state_raw_range_value;',
    'mod cell_state_raw_range_value_alias;',
    'mod cell_state_raw_range_value_alias_tests;',
    'mod cell_state_tests;',
    'mod collection_slot_drop_traversal_certified;',
    'mod collection_slot_drop_proof;',
    'mod collection_slot_drop_traversal;',
    'mod collection_slot_drop_traversal_known_range;',
    'mod collection_slot_drop_traversal_range;',
    'mod collection_slot_drop_traversal_slots;',
    'mod collection_slot_drop_traversal_summary;',
    'mod collection_slot_drop_traversal_summary_proof;',
    'mod collection_slot_drop_traversal_symbolic_range;',
    'mod collection_slot_lifecycle;',
    'mod collection_slot_lifecycle_model;',
    'mod collection_slot_lifecycle_storage_tests;',
    'mod collection_slot_lifecycle_tests;',
    'mod collection_slot_lifecycle_transition;',
    'mod collection_slot_lifecycle_type_tests;',
    'mod collection_slot_owner_transfer;',
    'mod collection_slot_owner_transfer_proof;',
    'mod collection_slot_payload_tracking;',
    'mod collection_slot_state_alias;',
    'mod collection_slot_state_identity;',
    'mod collection_slot_summary_apply;',
    'mod collection_slot_summary_apply_return_path;',
    'mod collection_slot_summary_build;',
    'mod collection_slot_summary_build_drop_traversal;',
    'mod collection_slot_summary_build_event;',
    'mod collection_slot_summary_build_nested;',
    'mod collection_slot_summary_build_ops;',
    'mod collection_slot_summary_build_ops_tests;',
    'mod collection_slot_summary_build_range_bound;',
    'mod collection_slot_summary_build_range_certificate;',
    'mod collection_slot_summary_build_range_certificate_test_support;',
    'mod collection_slot_summary_build_range_certificate_tests;',
    'mod collection_slot_summary_build_range_lifetime;',
    'mod collection_slot_summary_build_range_lifetime_test_support;',
    'mod collection_slot_summary_build_range_lifetime_tests;',
    'mod collection_slot_summary_build_range_preserve;',
    'mod collection_slot_summary_build_range_preserve_op;',
    'mod collection_slot_summary_build_range_preserve_witness;',
    'mod collection_slot_summary_build_range_preserve_witness_op;',
    'mod collection_slot_summary_build_range_preserve_tests;',
    'mod collection_slot_summary_build_range_step;',
    'mod collection_slot_summary_build_value_cache;',
    'mod collection_slot_summary_build_range_witness;',
    'mod collection_slot_summary_build_range_witness_drop;',
    'mod collection_slot_summary_build_state;',
    'mod collection_slot_summary_event_apply_proof;',
    'mod collection_slot_summary_event_proof;',
    'mod collection_slot_summary_match_state;',
    'mod collection_slot_summary_model;',
    'mod collection_slot_summary_projection;',
    'mod collection_slot_summary_replay;',
    'mod collection_slot_summary_replay_drop_traversal;',
    'mod collection_slot_summary_replay_range_certificate_tests;',
    'mod collection_slot_summary_return;',
    'mod collection_slot_summary_return_build;',
    'mod collection_slot_summary_return_call;',
    'mod collection_slot_summary_return_collect;',
    'mod collection_slot_summary_return_model;',
    'mod collection_slot_summary_return_path;',
    'mod collection_slot_summary_return_path_call;',
    'mod collection_slot_summary_return_path_condition;',
    'mod collection_slot_summary_return_path_control;',
    'mod collection_slot_summary_return_path_model;',
    'mod collection_slot_summary_return_path_slots;',
    'mod collection_slot_summary_return_path_state;',
    'mod collection_slot_summary_return_path_value;',
    'mod collection_slot_summary_return_path_variant;',
    'mod collection_slot_summary_return_state;',
    'mod collection_slot_summary_target;',
    '#[cfg(test)]\nmod collection_slot_summary_target_tests;',
    'mod collection_slot_summary_translate;',
    'mod collection_slot_summary_translate_drop;',
    'mod collection_slot_summary_return_unique;',
    'mod collection_slot_summary_return_value;',
    'mod collection_slot_storage_release_proof;',
    'mod collection_slot_state_merge;',
    'mod collection_slot_state_merge_tests;',
    'mod collection_slot_state_release;',
    'mod collection_slot_state_release_alias;',
    'mod collection_slot_state_release_alias_precondition;',
    'mod collection_slot_state_release_tests;',
    'mod collection_slot_state_relocate;',
    'mod collection_slot_state_relocate_tests;',
    'mod collection_slot_state_return;',
    'mod collection_slot_state_table;',
    'mod collection_slot_state_table_tests;',
    'mod collection_slot_state_transfer;',
    'mod collection_slot_state_transfer_tests;',
    'mod collection_slot_storage_carrier_walk;',
    'mod owner_check;',
    'mod owner_check_utils;',
    'mod owner_consumption;',
    'mod owner_consumption_extent;',
    'mod owner_drop;',
    'mod owner_expr;',
    'mod owner_external_io;',
    'mod owner_host_direct_span;',
    'mod owner_host_memory_span;',
    'mod owner_host_memory_summary;',
    'mod owner_extent;',
    'mod owner_extent_check;',
    'mod owner_extent_compare;',
    'mod owner_extent_coverage;',
    'mod owner_extent_coverage_place;',
    'mod owner_extent_expected;',
    'mod owner_extent_summary;',
    'mod owner_external_io_payload;',
    'mod owner_flow;',
    'mod owner_host_dependent_span;',
    'mod owner_host_iov_descriptor;',
    'mod owner_host_payload_extent;',
    'mod owner_host_size_outputs;',
    'mod owner_match_payload;',
    'mod owner_raw_memory;',
    'mod owner_raw_memory_cell;',
    'mod owner_raw_memory_span;',
    'mod owner_raw_view;',
    'mod owner_raw_view_model;',
    'mod owner_raw_view_table;',
    'mod owner_summary;',
    'mod owner_summary_canonicalize;',
    'mod owner_summary_consumed;',
    'mod owner_summary_host_size_return;',
    'mod owner_summary_i32_condition_leaf;',
    'mod owner_summary_i32_leaf;',
    'mod owner_summary_owner_token_leaf;',
    'mod owner_summary_owner_token_type;',
    'mod owner_summary_parameters;',
    'mod owner_summary_raw_alias;',
    'mod owner_summary_raw_alias_branch;',
    'mod owner_summary_raw_alias_walk;',
    'mod owner_summary_raw_i32_leaf;',
    'mod owner_summary_type_size_return;',
    'mod owner_summary_type_params;',
    'mod owner_summary_update;',
    'mod owner_summary_variant_build;',
    'mod owner_summary_raw_consumption;',
    'mod owner_summary_raw_use;',
    'mod owner_summary_raw_use_branch;',
    'mod owner_summary_raw_use_call;',
    'mod owner_summary_raw_use_return;',
    'mod owner_summary_raw_use_walk;',
    'mod owner_summary_raw_view_return;',
    'mod owner_summary_variant_conditions;',
    'mod owner_summary_variant_construct;',
    'mod owner_summary_variant_i32_conditions;',
    'mod owner_summary_variant_leaf;',
    'mod owner_summary_variant_path_conditions;',
    'mod owner_summary_variant_payload_conditions;',
    'mod owner_summary_variant_paths;',
    'mod owner_summary_variant_return;',
    'mod owner_summary_leaf;',
    'mod owner_summary_record;',
    'mod owner_summary_seed_leaf;',
    'mod owner_summary_size_return;',
    'mod owner_summary_storage_origin;',
    'mod owner_summary_variant_projection;',
    'mod owner_return;',
    'mod owner_return_apply;',
    'mod owner_return_apply_consumption;',
    'mod owner_return_unknown;',
    'mod owner_return_view;',
    'mod owner_variant;',
    'mod owner_variant_lifecycle;',
    'mod owner_variant_record;',
    'mod owner_variant_source_list;',
    'mod owner_variant_unreachable;',
    'mod owner_variant_utils;',
    'mod owner_variant_value_condition;',
    'mod result_variant;',
    'mod variant_name;',
    'mod summary;',
    'mod effect;',
    'mod effect_checked_memptr;',
    'mod effect_check;',
    'mod effect_counts;',
    'mod effect_counts_host;',
    'mod effect_counts_raw;',
    'mod effect_diagnostic;',
    'mod effect_summary;',
    'mod effect_summary_identity;',
    'mod effect_summary_identity_seed;',
    'mod effect_summary_identity_replay_tests;',
    'mod effect_summary_identity_tests;',
    'mod effect_summary_pointer;',
    'mod effect_summary_pointer_filter;',
    'mod effect_summary_pointer_seed;',
    'mod effect_summary_projection;',
    'mod effect_summary_seed;',
    'mod effect_summary_seed_alias;',
    'mod effect_summary_seed_walk;',
    'mod effect_identity;',
    'mod effect_match;',
    'mod effect_place_prefix;',
    'mod effect_pointer_alias;',
    'mod effect_raw_provenance;',
    'mod effect_raw_memory_identity;',
    'mod effect_return_escape;',
    'mod effect_return_escape_tests;',
    'mod effect_return_identity;',
    'mod effect_return_owner_type;',
    'mod effect_return_pointer;',
    'mod effect_return_protection;',
    'mod effect_return_summary_filter;',
    'mod coverage;',
    'mod hir_definition_index;',
    'mod coverage_hir;',
    'mod coverage_hir_projection;',
    'mod coverage_hir_projection_aggregate;',
    'mod coverage_hir_raw;',
    'mod coverage_hir_scope;',
    'mod coverage_hir_transparent;',
    'mod coverage_kind;',
    'mod coverage_operation;',
    'mod coverage_resource;',
    'mod coverage_resource_collection_slot;',
    'mod coverage_resource_place;',
    'mod dump;',
    'mod drop_call_identity;',
    'mod drop_elaboration;',
    'mod drop_elaboration_bindings;',
    'mod drop_elaboration_validate;',
    'mod drop_model;',
    'mod drop_plan;',
    'mod drop_plan_assignment;',
    'mod drop_point_path;',
    'mod drop_point_resolve;',
    'mod drop_point_resolve_assignment;',
    'mod drop_requirement;',
    'mod lower_collection_slot;',
    'mod lower_drop_call;',
    'mod lower_collection_slot_relocate_tests;',
    'mod lower_collection_slot_tests;',
    'mod lower_raw_address;',
    'mod lower_raw_address_offset;',
    'mod lower_raw_address_place;',
    'mod lower_raw_address_return;',
    'mod lower_raw_address_return_util;',
    'mod lower_raw_memory;',
    'mod lower_temporary_scope;',
    'mod lower_temporary_scope_op;',
    'mod report;',
    'mod shadow;',
    'mod initialized_alias;',
    'mod initialized_alias_difference;',
    'mod initialized_alias_difference_flow;',
    'mod initialized_alias_flow;',
    'mod initialized_alias_i32;',
    'mod initialized_alias_i32_bounds;',
    'mod initialized_alias_i32_condition;',
    'mod initialized_alias_i32_condition_context;',
    'mod initialized_alias_i32_condition_memo;',
    'mod initialized_alias_i32_condition_tests;',
    'mod initialized_alias_i32_facts;',
    'mod initialized_alias_i32_offset;',
    'mod initialized_alias_offset;',
    'mod initialized_alias_i32_relation_condition;',
    'mod initialized_alias_i32_scalar_alias;',
    'mod initialized_alias_origin;',
    'mod initialized_alias_origin_tests;',
    'mod initialized_alias_rank;',
    'mod initialized_alias_relation;',
    'mod initialized_alias_relation_flow;',
    'mod initialized_alias_relation_op;',
    'mod initialized_alias_scalar;',
    'mod initialized_alias_scalar_copy;',
    'mod initialized_alias_scale;',
    'mod initialized_alias_test_support;',
    'mod initialized_alias_utils;',
    'mod initialized_alias_tests;',
    'mod initialized_alias_raw_view_tests;',
    'mod initialized_collection_slot_dispatch;',
    'mod initialized_collection_slot_transfer;',
    'mod initialized_control;',
    'mod initialized_control_slot_transfer;',
    'mod initialized_availability;',
    'mod initialized_availability_collection;',
    'mod initialized_availability_diagnostic;',
    'mod initialized_drop_assignment;',
    'mod initialized_drop_requirement;',
    'mod initialized_drop_scope;',
    'mod i32_call_facts;',
    'mod i32_call_facts_scale;',
    'mod i32_call_facts_scale_tests;',
    'mod i32_call_facts_tests;',
    'mod i32_extent_proof;',
    'mod initialized_external_io;',
    'mod external_io_iov_layout;',
    'mod host_dependent_length;',
    'mod host_memory_address;',
    'mod host_memory_contract;',
    'mod host_memory_contract_tests;',
    'mod host_size_contract;',
    'mod initialized_external_io_input;',
    'mod initialized_external_io_effect;',
    'mod initialized_external_io_iov;',
    'mod initialized_external_io_payload;',
    'mod initialized_function_check_value_cache;',
    'mod initialized_host_dependent;',
    'mod initialized_op_dispatch;',
    'mod initialized_path_state;',
    'mod initialized_path_state_merge;',
    'mod initialized_raw_fill;',
    'mod initialized_raw_memory;',
    'mod initialized_raw_memory_access;',
    'mod initialized_raw_memory_bulk;',
    'mod initialized_raw_memory_dealloc_collection;',
    'mod raw_cell_lifecycle;',
    'mod raw_cell_lifecycle_alias;',
    'mod raw_cell_lifecycle_alias_tests;',
    'mod raw_cell_value_flow;',
    'mod raw_cell_value_flow_alias;',
    'mod raw_cell_value_flow_alias_candidates;',
    'mod raw_cell_value_flow_alias_scaled_tests;',
    'mod raw_cell_value_flow_cell;',
    'mod raw_cell_value_flow_proof;',
    'mod initialized_rekey;',
    'mod initialized_scalar_flow;',
    'mod initialized_scalar_flow_return_facts;',
    'mod initialized_scalar_flow_ops;',
    'mod initialized_scalar_flow_variant;',
    'mod initialized_str_layout;',
    'mod initialized_summary;',
    'mod initialized_alias_flow_apply;',
    'mod initialized_alias_flow_projection;',
    'mod initialized_alias_flow_raw;',
    'mod initialized_alias_flow_value_projection;',
    'mod initialized_alias_host_size;',
    'mod initialized_summary_apply;',
    'mod initialized_summary_apply_param;',
    'mod initialized_summary_apply_return;',
    'mod initialized_summary_build;',
    'mod initialized_summary_build_relevance;',
    'mod initialized_summary_byte_range_model;',
    'mod initialized_summary_cells;',
    'mod initialized_summary_condition;',
    'mod initialized_summary_indirect_release;',
    'mod initialized_summary_param_byte_range_count;',
    'mod initialized_summary_param_byte_ranges;',
    'mod initialized_summary_param_cells;',
    'mod initialized_summary_raw_release;',
    'mod initialized_summary_release;',
    'mod initialized_summary_release_build;',
    'mod initialized_summary_release_build_tests;',
    'mod initialized_summary_release_model;',
    'mod initialized_summary_seed;',
    'mod initialized_summary_seed_tests;',
    'mod initialized_summary_return_byte_range_count;',
    'mod initialized_summary_return_byte_ranges;',
    'mod initialized_summary_variant_build;',
    'mod initialized_summary_variant_build_tests;',
    'mod initialized_summary_variant_condition;',
    'mod initialized_summary_variant_model;',
    'mod initialized_summary_variant_requirement;',
    'mod initialized_summary_variant_type;',
    'mod initialized_summary_variant_merge;',
    'mod initialized_variant;',
    'mod initialized_variant_count;',
    'mod summary_dependency;',
    'mod summary_index;',
    'mod summary_worklist;',
    'mod summary_worklist_order;',
    'mod timing;',
    'mod compiler_memory_place;',
    'mod lower_call;',
    'mod lower_aggregate;',
    'mod lower_aggregate_projection;',
    'mod lower_aggregate_selector;',
    'mod lower_condition;',
    'mod lower_layout_intrinsic;',
    'mod model;',
    'mod scalar_definition;',
    'mod scalar_primitive;',
    'mod owner_control;',
    'mod owner_drop_scope;',
    'mod owner_state;',
    'mod place_utils;',
    'mod raw_pointer_type;',
    'mod resource_summary_value_cache;',
    'mod storage_origin;',
    'mod type_var;',
]) {
    assertContains(mod, moduleDecl, 'resource/mod.rs');
}

assertNotContains(mod, 'mod check;', 'resource/mod.rs');

const initialized = readResource('initialized.rs');
const borrowCheck = readResource('borrow_check.rs');
const borrowSummary = readResource('borrow_summary.rs');
const ownerCheck = readResource('owner_check.rs');
const ownerConsumption = readResource('owner_consumption.rs');
const ownerDrop = readResource('owner_drop.rs');
const ownerExpr = readResource('owner_expr.rs');
const ownerFlow = readResource('owner_flow.rs');
const ownerRawViewModel = readResource('owner_raw_view_model.rs');
const ownerSummary = readResource('owner_summary.rs');
const ownerSummaryRawTransfer = readResource('owner_summary_raw_transfer.rs');
const ownerSummaryRawViewReturn = readResource('owner_summary_raw_view_return.rs');
const ownerReturn = readResource('owner_return.rs');
const ownerReturnApply = readResource('owner_return_apply.rs');
const ownerReturnUnknown = readResource('owner_return_unknown.rs');
const ownerReturnView = readResource('owner_return_view.rs');
const compilerMemoryPlace = readResource('compiler_memory_place.rs');
const placeUtils = readResource('place_utils.rs');
const summary = readResource('summary.rs');
const effect = readResource('effect.rs');
const effectCheck = readResource('effect_check.rs');
const effectReturnEscape = readResource('effect_return_escape.rs');
const effectReturnSummaryFilter = readResource('effect_return_summary_filter.rs');
const effectReturnSummaryFilterTests = readResource('effect_return_summary_filter_tests.rs');
const effectSummary = readResource('effect_summary.rs');
const effectSummaryIdentity = readResource('effect_summary_identity.rs');
const rawPointerType = readResource('raw_pointer_type.rs');
const resourceDump = readResource('dump.rs');
const addressProjection = readResource('address_projection.rs');
const scalarDefinition = readResource('scalar_definition.rs');
const scalarPrimitive = readResource('scalar_primitive.rs');
const scalarPrimitives = readCoreSrc('scalar_primitives.rs');
const coverage = readResource('coverage.rs');
const hirDefinitionIndex = readResource('hir_definition_index.rs');
const coverageHir = readResource('coverage_hir.rs');
const coverageHirPlace = readResource('coverage_hir_place.rs');
const coverageHirProjection = readResource('coverage_hir_projection.rs');
const coverageHirProjectionAggregate = readResource('coverage_hir_projection_aggregate.rs');
const coverageHirRaw = readResource('coverage_hir_raw.rs');
const coverageHirScope = readResource('coverage_hir_scope.rs');
const coverageHirTransparent = readResource('coverage_hir_transparent.rs');
const coverageKind = readResource('coverage_kind.rs');
const coverageOperation = readResource('coverage_operation.rs');
const coverageResource = readResource('coverage_resource.rs');
const coverageResourcePlace = readResource('coverage_resource_place.rs');
const dropElaboration = readResource('drop_elaboration.rs');
const dropElaborationBindings = readResource('drop_elaboration_bindings.rs');
const dropElaborationValidate = readResource('drop_elaboration_validate.rs');
const dropModel = readResource('drop_model.rs');
const dropPlan = readResource('drop_plan.rs');
const dropPlanAssignment = readResource('drop_plan_assignment.rs');
const dropPointPath = readResource('drop_point_path.rs');
const dropPointResolve = readResource('drop_point_resolve.rs');
const dropPointResolveAssignment = readResource('drop_point_resolve_assignment.rs');
const dropRequirement = readResource('drop_requirement.rs');
const lower = readResource('lower.rs');
const lowerCall = readResource('lower_call.rs');
const lowerAggregate = readResource('lower_aggregate.rs');
const lowerAggregateProjection = readResource('lower_aggregate_projection.rs');
const lowerAggregateSelector = readResource('lower_aggregate_selector.rs');
const lowerCondition = readResource('lower_condition.rs');
const lowerLayoutIntrinsic = readResource('lower_layout_intrinsic.rs');
const lowerRawAddress = readResource('lower_raw_address.rs');
const lowerRawAddressOffset = readResource('lower_raw_address_offset.rs');
const lowerRawAddressPlace = readResource('lower_raw_address_place.rs');
const lowerRawAddressReturn = readResource('lower_raw_address_return.rs');
const lowerRawAddressReturnUtil = readResource('lower_raw_address_return_util.rs');
const lowerTests = readResource('lower_tests.rs');
const resultVariant = readResource('result_variant.rs');
const lowerRawMemory = readResource('lower_raw_memory.rs');
const lowerTemporaryScope = readResource('lower_temporary_scope.rs');
const initializedDropRequirement = readResource('initialized_drop_requirement.rs');
const initializedAliasOrigin = readResource('initialized_alias_origin.rs');
const initializedAliasOriginTests = readResource('initialized_alias_origin_tests.rs');
const initializedAliasRelation = readResource('initialized_alias_relation.rs');
const initializedAliasRelationFlow = readResource('initialized_alias_relation_flow.rs');
const initializedAliasRelationOp = readResource('initialized_alias_relation_op.rs');
const initializedAliasScalar = readResource('initialized_alias_scalar.rs');
const initializedAliasOffset = readResource('initialized_alias_offset.rs');
const initializedScalarFlow = readResource('initialized_scalar_flow.rs');
const initializedScalarFlowOps = readResource('initialized_scalar_flow_ops.rs');
const initializedStrLayout = readResource('initialized_str_layout.rs');
const i32CallFacts = readResource('i32_call_facts.rs');
const initializedAliasFlowValueProjection = readResource(
    'initialized_alias_flow_value_projection.rs',
);
const ownerSummaryRawI32Leaf = readResource('owner_summary_raw_i32_leaf.rs');
const ownerSummaryOwnerTokenLeaf = readResource('owner_summary_owner_token_leaf.rs');

assertContains(initialized, 'struct ResourceCheckEngine', 'initialized.rs');
assertContains(borrowCheck, 'struct ResourceBorrowCheckEngine', 'borrow_check.rs');
assertContains(ownerCheck, 'struct ResourceOwnerCheckEngine', 'owner_check.rs');
assertContains(effectCheck, 'struct ResourceEffectBoundaryEngine', 'effect_check.rs');
assertContains(
    ownerSummaryOwnerTokenLeaf,
    'compiler_memory_type_field_index(',
    'owner_summary_owner_token_leaf.rs must derive owner-token raw identity from shared compiler memory field specs',
);
assertContains(
    ownerSummaryOwnerTokenLeaf,
    'CompilerMemoryType::OwnerToken',
    'owner_summary_owner_token_leaf.rs must use the owner-token memory type proof for raw owner leaves',
);
assertContains(
    ownerSummaryOwnerTokenLeaf,
    'CompilerMemoryFieldSpec::RawI32',
    'owner_summary_owner_token_leaf.rs must use the typed raw field spec for raw owner leaves',
);
assertContains(
    ownerSummaryOwnerTokenLeaf,
    'type_is_owner_token(types, ty)',
    'owner_summary_owner_token_leaf.rs must reject same-shape structs without owner-token identity proof',
);
assertNotContains(
    ownerSummaryOwnerTokenLeaf,
    'field_name == "raw"',
    'owner_summary_owner_token_leaf.rs must not duplicate compiler memory field spelling',
);
assertContains(
    ownerSummaryRawI32Leaf,
    'RawI32OwnerLeafMode::OwnerTokenOnly',
    'owner_summary_raw_i32_leaf.rs must keep owner-token-backed metadata out of raw owner candidates',
);

assertNotContains(effect, 'struct ResourceEffectBoundaryEngine', 'effect.rs');
assertContains(effect, 'pub fn check_resource_effect_boundaries', 'effect.rs');
assertNotContains(resourceDump, 'fn dump_raw_memory_op', 'dump.rs');
assertContains(
    lowerRawMemory,
    'pub(super) fn raw_memory_call_uses_direct_raw_address',
    'lower_raw_memory.rs',
);
assertContains(
    lowerRawMemory,
    'raw_memory_intrinsic_op_from_name(name)',
    'lower_raw_memory.rs must consume the typed raw-memory intrinsic classifier directly',
);
assertNotContains(
    lowerRawMemory,
    'intrinsic_is_raw_memory_effect',
    'lower_raw_memory.rs must not combine a boolean intrinsic gate with helper-name reclassification',
);
assertContains(lowerCall, 'pub(super) fn call_effect_skeleton', 'lower_call.rs');
assertContains(lowerCall, 'pub(super) fn lower_call_target', 'lower_call.rs');
assertContains(lowerCall, 'pub(super) fn func_ref_base_name', 'lower_call.rs');
assertNotContains(lower, 'fn call_effect_skeleton', 'lower.rs');
assertNotContains(lower, 'fn lower_call_target', 'lower.rs');
assertNotContains(lower, 'fn should_lower_raw_memory_call', 'lower.rs');
assertNotContains(
    lower,
    'FieldAccessorKind::from_call_base_name',
    'lower.rs must not classify field access from ordinary direct call spelling',
);
assertContains(
    lowerTests,
    'ordinary_get_direct_call_is_not_field_projection',
    'lower_tests.rs must keep the regression that ordinary get calls remain ordinary calls',
);
assertContains(
    lowerTests,
    'transparent_raw_address_return_ignores_ordinary_get_call',
    'lower_tests.rs must keep the regression that transparent raw-address proof ignores ordinary get calls',
);
assertNotContains(
    lower,
    'Some("get") | Some("get_ref") | Some("get_field") | Some("get_field_ref")',
    'lower.rs must not duplicate field accessor spelling for recursive lowering',
);
assertContains(
    initializedDropRequirement,
    'pub(super) fn partial_drop_requirement_for_initialized_descendants',
    'initialized_drop_requirement.rs',
);
assertNotContains(
    readResource('initialized_drop_scope.rs'),
    'fn partial_drop_requirement_inner',
    'initialized_drop_scope.rs',
);
assertNotContains(coverageHirRaw, 'is_named_struct_type', 'coverage_hir_raw.rs');
assertContains(addressProjection, 'enum AddressProjectionPrimitive', 'address_projection.rs');
assertContains(addressProjection, 'I32ArithmeticPrimitive::from_codegen_intrinsic_name', 'address_projection.rs');
assertContains(
    addressProjection,
    'scalars.arithmetic(callee, args, expr.ty, types)',
    'address_projection.rs',
);
assertContains(
    addressProjection,
    'pub(super) fn compiler_field_address_base_and_offset',
    'address_projection.rs',
);
assertContains(
    addressProjection,
    'pub(super) fn non_negative_i32_literal',
    'address_projection.rs',
);
assertContains(
    addressProjection,
    'pub(super) fn intrinsic_is_address_projection',
    'address_projection.rs',
);
assertContains(
    addressProjection,
    'pub(super) fn storage_offset_base_and_offset',
    'address_projection.rs',
);
assertContains(scalarDefinition, 'HirBody::Wasm', 'verified scalar definitions');
assertContains(scalarDefinition, 'HirBody::LlvmIr', 'verified scalar definitions');
const selectedDefinitions = readCoreSrc(path.join('hir', 'selected_definitions.rs'));
assertContains(selectedDefinitions, 'DefId::from_span(function.span)', 'selected function identity');
assertContains(selectedDefinitions, 'selected.is_none() || selected == definition', 'mismatched definitions');
assertContains(selectedDefinitions, 'entries.remove(external.local_name.as_str())', 'external symbol collisions');
assertContains(selectedDefinitions, 'core::ptr::eq(*found, function)', 'ambiguous local declarations');
assertContains(scalarDefinition, 'self.0.lookup(callee)', 'verified scalar definitions');
assertContains(scalarDefinition, 'parse_wasm_line_with_lookup', 'verified Wasm operations');
assertContains(scalarDefinition, 'types.resolve_id(result)', 'verified scalar result type');
assertContains(scalarDefinition, 'types.resolve_id(left.ty)', 'verified first scalar operand');
assertContains(scalarDefinition, 'types.resolve_id(right.ty)', 'verified second scalar operand');
assertContains(lower, 'env.scalars.operation(callee, args, expr.ty, env.types)', 'direct call lowering');
assertContains(lowerCondition, 'target.scalar()?', 'condition facts must use the selected resource call');
assertContains(scalarPrimitive, 'target.scalar()?.arithmetic()', 'i32 facts must use certified operations');
assertContains(coverageHirTransparent, 'context.scalars().arithmetic', 'transparent call coverage');
assertContains(
    readResource('resource_summary_value_cache/body_hash.rs'),
    'op.stable_name()',
    'the function body cache must include the verified operation',
);
for (const [file, source] of [
    ['scalar_definition.rs', scalarDefinition],
    ['scalar_primitive.rs', scalarPrimitive],
    ['lower_condition.rs', lowerCondition],
]) {
    assertNotContains(source, 'helper_base_name', file);
    assertNotContains(source, 'func_ref_base_name', file);
}
for (const name of resourceFiles) {
    const code = readResource(name);
    assert(
        !/\b(?:BooleanPrimitive|I32ComparisonPrimitive|I32ArithmeticPrimitive|AddressProjectionPrimitive)::from_(?:symbol|base_name|func_ref)\b/.test(code),
        name + ' must not infer scalar semantics from a symbol or method name',
    );
}
assertContains(
    scalarPrimitive,
    'pub(super) use crate::scalar_primitives',
    'scalar_primitive.rs',
);
assertContains(
    scalarPrimitives,
    'pub enum I32ArithmeticPrimitive',
    'scalar_primitives.rs',
);
assertContains(
    scalarPrimitives,
    'pub enum I32ComparisonPrimitive',
    'scalar_primitives.rs',
);
assertContains(
    scalarPrimitives,
    'pub enum BooleanPrimitive',
    'scalar_primitives.rs',
);
assertContains(
    scalarPrimitive,
    'pub(super) fn from_resource_call_target',
    'scalar_primitive.rs',
);
assertContains(
    scalarPrimitive,
    'pub(super) const fn relation_op',
    'scalar_primitive.rs',
);
assertContains(
    lowerLayoutIntrinsic,
    'CoreIntrinsicKind::from_intrinsic_name',
    'lower_layout_intrinsic.rs must use shared core intrinsic classification',
);
assertContains(
    lowerLayoutIntrinsic,
    'kind.layout_i32_value',
    'lower_layout_intrinsic.rs must evaluate layout constants through CoreIntrinsicKind',
);
assertNotContains(
    lowerLayoutIntrinsic,
    '"size_of" =>',
    'lower_layout_intrinsic.rs must not duplicate size_of spelling outside CoreIntrinsicKind',
);
assertNotContains(
    lowerLayoutIntrinsic,
    '"align_of" =>',
    'lower_layout_intrinsic.rs must not duplicate align_of spelling outside CoreIntrinsicKind',
);
assertContains(coverage, 'pub fn compare_hir_resource_lowering_typed', 'coverage.rs');
for (const name of ['SelectedDefinitions', 'ScalarDefinitions', 'MemoryDefinitions', 'CalleeEffects', 'DropCallIdentityIndex']) {
    const constructor = name + '::new(';
    assertContains(hirDefinitionIndex, constructor, 'hir_definition_index.rs');
    assertNotContains(lower, constructor, 'lower.rs');
    assertNotContains(coverageHirScope, constructor, 'coverage_hir_scope.rs');
}
assertContains(coverage, 'hir_function_coverage(', 'coverage.rs');
assertContains(coverage, 'resource_function_coverage(', 'coverage.rs');
assertContains(coverageHir, 'pub(super) fn hir_function_coverage', 'coverage_hir.rs');
assertContains(
    coverageHirPlace,
    'intrinsic_is_address_projection(name)',
    'coverage_hir_place.rs must use shared address projection classification',
);
assertNotContains(
    coverageHirPlace,
    'name == "add"',
    'coverage_hir_place.rs must not classify address add locally',
);
assertContains(
    coverageHirProjection,
    'pub(super) fn get_field_intrinsic_owner',
    'coverage_hir_projection.rs must classify get_field coverage from intrinsic evidence only',
);
assertContains(
    coverageHirProjection,
    'pub(super) fn get_field_ref_intrinsic_owner',
    'coverage_hir_projection.rs must classify get_field_ref coverage from intrinsic evidence only',
);
assertNotContains(
    coverageHirProjection,
    'FieldAccessorKind::from_core_field_member_name',
    'coverage_hir_projection.rs must not classify coverage from ordinary core/field method names',
);
assertContains(coverageHir, 'self.callee_effects().raw_memory_op(callee)', 'coverage_hir.rs');
assertContains(lower, 'env.callee_effects.raw_memory_op(callee)', 'lower.rs');
assertContains(coverageHirPlace, 'context.callee_effects().load_address(expr)', 'coverage_hir_place.rs');
assertContains(lowerAggregate, 'env.callee_effects.load_address(base_expr)', 'lower_aggregate.rs');
for (const [name, source] of [
    ['coverage_hir_projection.rs', coverageHirProjection],
    ['lower_aggregate.rs', lowerAggregate],
]) {
    assertNotContains(source, 'raw_load_address_expr(', name);
    assertNotContains(source, 'raw_memory_op_from_callee(', name);
}
const loadAddress = braceBlock(lowerRawMemory, 'fn load_address', 'lower_raw_memory.rs');
assertContains(loadAddress, 'raw_memory_op_from_intrinsic(name)', 'intrinsic load address');
assertContains(loadAddress, 'self.raw_memory_op(callee)', 'callee load address');
assertContains(loadAddress, 'RawMemoryOp::Load => args.first()', 'aggregate load address');
assertNotContains(loadAddress, 'RawMemoryOp::LoadU8', 'aggregate load address');
assertContains(
    braceBlock(lowerRawMemory, 'fn raw_memory_call_uses_direct_raw_address', 'lower_raw_memory.rs'),
    'RawMemoryOp::LoadU8',
    'byte loads must still count as direct memory operations',
);
assertContains(
    coverageHirProjection,
    'super::address_projection::{',
    'coverage_hir_projection.rs must share field address projection classifier with lowering',
);
assertContains(
    coverageHirProjection,
    'compiler_field_address_base_and_offset, AddressProjectionPrimitive',
    'coverage_hir_projection.rs must share field address projection classifier with lowering',
);
assertContains(
    coverageHirProjection,
    'AddressProjectionPrimitive::from_intrinsic',
    'coverage_hir_projection.rs must use typed address projection classification',
);
assertNotContains(
    coverageHirProjection,
    'Some("add" | "sub")',
    'coverage_hir_projection.rs must not classify reference address arithmetic locally',
);
assertNotContains(
    coverageHirProjection,
    'matches!(name, Some("add"))',
    'coverage_hir_projection.rs must not classify reference field arithmetic locally',
);
assertNotContains(
    coverageHirProjection,
    'name == "load"',
    'coverage_hir_projection.rs must not classify raw load coverage by literal helper spelling',
);
assertNotContains(
    coverageHirProjection,
    'starts_with("load_")',
    'coverage_hir_projection.rs must not classify raw load coverage by helper name prefix',
);
assertContains(
    coverageHirProjectionAggregate,
    'pub(super) fn aggregate_field_exists',
    'coverage_hir_projection_aggregate.rs',
);
assertNotContains(
    coverageHirProjectionAggregate,
    'name == "add"',
    'coverage_hir_projection_aggregate.rs must not classify field address add locally',
);
assertNotContains(
    coverageHirProjectionAggregate,
    'callee_base_name',
    'coverage_hir_projection_aggregate.rs must not reimplement call-head address projection classification',
);
assertContains(
    coverageHirProjectionAggregate,
    'pub(super) fn aggregate_field_matches_selector',
    'coverage_hir_projection_aggregate.rs',
);
assertContains(
    coverageHirRaw,
    'pub(super) fn should_count_raw_memory_call',
    'coverage_hir_raw.rs',
);
assertContains(
    coverageHirScope,
    'struct HirCoverageContext',
    'coverage_hir_scope.rs',
);
assertContains(
    coverageHirTransparent,
    'transparent_raw_address_return_deref_projection_count',
    'coverage_hir_transparent.rs',
);
assertContains(
    coverageHirTransparent,
    'TRANSPARENT_RAW_ADDRESS_COVERAGE_DEPTH_LIMIT',
    'coverage_hir_transparent.rs',
);
assertContains(coverageKind, 'pub enum ResourceCoverageKind', 'coverage_kind.rs');
assertContains(
    coverageOperation,
    'pub enum ResourceCoveragePlaceOperation',
    'coverage_operation.rs',
);
assertContains(
    coverageOperation,
    'pub fn as_str(self)',
    'coverage_operation.rs',
);
assertContains(
    coverageResource,
    'pub(super) fn resource_function_coverage',
    'coverage_resource.rs',
);
assertContains(
    coverageResourcePlace,
    'pub(super) fn resource_place_coverage',
    'coverage_resource_place.rs',
);
assertContains(
    coverageResourcePlace,
    'pub(super) fn resource_alias_place_coverage',
    'coverage_resource_place.rs',
);
assertContains(
    dropElaboration,
    'pub fn compute_resource_drop_elaboration_plan',
    'drop_elaboration.rs',
);
assertContains(
    dropElaborationBindings,
    'pub(super) fn function_source_bindings',
    'drop_elaboration_bindings.rs',
);
assertContains(
    dropElaborationValidate,
    'pub(super) fn validate_drop_point_kind',
    'drop_elaboration_validate.rs',
);
assertContains(
    dropModel,
    'pub struct ResourceDropPoint',
    'drop_model.rs',
);
assertContains(
    dropPlan,
    'pub fn compute_resource_drop_plan',
    'drop_plan.rs',
);
assertContains(
    dropPlanAssignment,
    'pub(super) fn assignment_overwrite_drop_point',
    'drop_plan_assignment.rs',
);
assertContains(
    dropPointPath,
    'pub enum ResourceDropPointStep',
    'drop_point_path.rs',
);
assertContains(
    dropPointResolve,
    'pub fn resolve_resource_drop_point_end_scope',
    'drop_point_resolve.rs',
);
assertContains(
    dropPointResolveAssignment,
    'pub fn resolve_resource_drop_point_assignment',
    'drop_point_resolve_assignment.rs',
);
assertContains(
    dropRequirement,
    'pub fn resource_drop_requirement_for_type',
    'drop_requirement.rs',
);
assertNotContains(
    lowerRawAddress,
    'pub(super) fn push_user_raw_address_return_semantics',
    'lower_raw_address.rs',
);
assertContains(
    lowerRawAddress,
    'pub(super) fn push_named_raw_address_semantics',
    'lower_raw_address.rs',
);
assertMatches(
    lowerRawAddress,
    /Some\(MemoryHelperPrimitive::MemPtrAdd\)\s*=>\s*\{[\s\S]*RawAddressViewKind::MemPtrOffset[\s\S]*push_raw_address_op/,
    'lower_raw_address.rs mem_ptr_add offset boundary policy',
);
assertContains(
    lowerRawAddress,
    'ResultVariant::Ok.payload_place',
    'lower_raw_address.rs must consume typed Result success projection',
);
assertNotContains(
    lowerRawAddress,
    'enum_payload_type(env.types, output.ty, "Ok")',
    'lower_raw_address.rs must not hardcode Result success payload spelling',
);
assertNotContains(
    lowerRawAddress,
    'variant: String::from("Ok")',
    'lower_raw_address.rs must not construct Result success payload projection by raw string',
);
assertContains(
    resultVariant,
    'pub(super) enum ResultVariant',
    'result_variant.rs must own Resource IR Result payload variant spelling',
);
assertContains(
    resultVariant,
    'pub(super) fn payload_place',
    'result_variant.rs must own Result payload projection construction',
);
assertContains(
    lowerRawAddressPlace,
    'pub(super) fn raw_address_place_from_actual_argument',
    'lower_raw_address_place.rs',
);
assertContains(
    lowerRawAddressReturn,
    'pub(super) fn push_transparent_raw_address_return_projection',
    'lower_raw_address_return.rs',
);
assertMatches(
    lowerRawAddressReturn,
    /env\.memory\.operation\(callee, hir_args, output\.ty, env\.types\)[\s\S]*MemoryHelperPrimitive::has_dedicated_raw_address_lowering/,
    'lower_raw_address_return.rs must skip transparent projection only after verifying the selected helper',
);
const memoryDefinitions = readResource('memory_definition.rs');
assertContains(memoryDefinitions, 'self.0.lookup(callee)', 'selected memory helper identity');
assertContains(memoryDefinitions, 'functions.classify(', 'unique memory helper symbols');
assertContains(lowerLayoutIntrinsic, 'single_return(function)?', 'check the selected layout definition');
assertContains(lowerLayoutIntrinsic, 'env.function(callee)?', 'selected layout wrapper identity');
assertNotContains(lowerLayoutIntrinsic, 'helper_base_name', 'layout operations require a typed intrinsic');
assertContains(lowerRawMemory, 'empty_transfer_returns_without_access(function, env)', 'empty transfer path');
assertContains(memoryDefinitions, 'self.scalars.arithmetic(callee, args,', 'selected offset operation');
assertContains(coverageHirTransparent, 'context.memory().operation(', 'transparent memory call coverage');
for (const file of [
    'memory_definition.rs',
    'lower_raw_address.rs',
    'lower_raw_address_return.rs',
    'coverage_hir_projection.rs',
    'coverage_hir_transparent.rs',
    'owner_raw_address.rs',
    'owner_return.rs',
]) {
    const source = readResource(file);
    assertNotContains(source, 'MemoryHelperPrimitive::from_symbol', file);
    assertNotContains(source, 'MemoryHelperPrimitive::from_base_name', file);
    assertNotContains(source, 'Op::from_symbol', file);
    assertNotContains(source, 'Op::from_base_name', file);
}
assertContains(
    lowerRawAddressReturnUtil,
    'pub(super) fn raw_address_offset_from_return_expr',
    'lower_raw_address_return_util.rs',
);
const calleeEffects = braceBlock(lowerRawMemory, 'fn new(module:', 'lower_raw_memory.rs');
assertMatches(
    calleeEffects,
    /function\.raw_memory_op[\s\S]*effects\.insert\(function\.name\.as_str\(\), raw_operation_effect\(op\)\)/,
    'the selected function definition must supply the operation',
);
assertMatches(
    calleeEffects,
    /raw_callee_internal_effect\(&external\.name\)[\s\S]*effects\.insert\(external\.local_name\.as_str\(\), effect\)/,
    'external operations must use the linked symbol before lookup by local name',
);
assertNotContains(calleeEffects, 'raw_callee_internal_effect(&external.local_name)', 'external effects');
const calleeOperation = braceBlock(lowerRawMemory, 'fn raw_memory_op(', 'lower_raw_memory.rs');
assertContains(calleeOperation, 'FuncRef::Builtin(name) => raw_memory_op_from_name(name)', 'builtin operations');
assertContains(calleeOperation, 'FuncRef::User(name, _, _) => match self.get(name)?', 'selected operations');
assertContains(calleeOperation, 'FuncRef::Trait { .. } => None', 'unresolved trait operations');
assert(
    calleeOperation.match(/raw_memory_op_from_name\(/g)?.length === 1,
    'only a builtin may be classified by its spelling',
);
assertNotContains(lowerRawMemory, 'fn raw_memory_op_from_name(', 'lower_raw_memory.rs');
assertNotContains(lowerRawMemory, 'fn raw_memory_op_from_callee(', 'lower_raw_memory.rs');
assertNotContains(
    initializedAliasFlowValueProjection,
    'type_is_result_enum',
    'initialized_alias_flow_value_projection.rs',
);
assertNotContains(
    initializedAliasFlowValueProjection,
    'name == "Result"',
    'initialized_alias_flow_value_projection.rs',
);
assertContains(
    typeCtxSource,
    'compiler_memory_types: Vec<(TypeId, CompilerMemoryType)>',
    'types.rs compiler memory type identity store',
);
assertContains(
    typeCtxSource,
    'pub fn mark_compiler_memory_type',
    'types.rs compiler memory type proof registration',
);
assertContains(
    typeCtxSource,
    'pub fn compiler_memory_type',
    'types.rs compiler memory type proof query',
);
assertContains(
    typecheckDriver,
    'ctx.mark_compiler_memory_type(ty, memory_type)',
    'typecheck driver must attach proven compiler memory type identity to TypeCtx',
);
assertContains(
    resourcePrimitivesCompilerMemory,
    'TypeKind::Struct { .. } => types.compiler_memory_type(resolved)',
    'resource_primitives/compiler_memory.rs must query proven TypeCtx identity for compiler memory structs',
);
assertContains(
    resourcePrimitivesCompilerMemory,
    'types.compiler_memory_type(base)',
    'resource_primitives/compiler_memory.rs must preserve proven compiler memory identity through type application',
);
assertNotContains(
    lowerRawAddressReturn,
    'compiler_memory_type_from_constructor_name',
    'lower_raw_address_return.rs must not classify compiler memory constructs by constructor name',
);
assertContains(
    lowerRawAddressReturn,
    'type_is_raw_pointer(env.types, expr.ty)',
    'lower_raw_address_return.rs must query proven TypeCtx identity for constructed raw pointer returns',
);
assertNotContains(
    ownerFlow,
    'compiler_memory_type_from_constructor_name',
    'owner_flow.rs must not classify compiler memory constructs by constructor name',
);
assertContains(
    ownerFlow,
    'type_is_owner_token(self.types, output.ty)',
    'owner_flow.rs must query proven TypeCtx identity for owner-token construct extent handling',
);
assertNotContains(
    resourcePrimitivesCompilerMemory,
    'TypeKind::Struct { name, .. } => compiler_memory_type_from_constructor_name(name)',
    'resource_primitives/compiler_memory.rs must not infer compiler memory type identity from struct names',
);
assertContains(
    lowerTemporaryScope,
    'pub(super) fn push_line_temporary_scope',
    'lower_temporary_scope.rs',
);
assertContains(
    initializedAliasOrigin,
    'pub(super) struct RawValueOrigins',
    'initialized_alias_origin.rs',
);
assertContains(
    initializedAliasScalar,
    'pub(super) struct I32AliasFacts',
    'initialized_alias_scalar.rs',
);
assertContains(
    initializedAliasOffset,
    'pub(super) struct I32OffsetFact',
    'initialized_alias_offset.rs',
);
assertContains(
    initializedAliasOffset,
    'pub(super) struct I32OffsetFacts',
    'initialized_alias_offset.rs',
);
assertContains(
    initializedAliasOffset,
    'pub(super) fn facts_with_replaced_prefix',
    'initialized_alias_offset.rs',
);
assertContains(
    initializedAliasOffset,
    'pub(super) fn merge_paths',
    'initialized_alias_offset.rs',
);
assertContains(
    initializedAliasOrigin,
    'pub(super) struct RawValueOrigins',
    'initialized_alias_origin.rs',
);
assertContains(
    initializedAliasOriginTests,
    'copy_stable_origin_follows_temporary_source_origin',
    'initialized_alias_origin_tests.rs',
);
assertContains(
    initializedScalarFlow,
    'pub(super) fn compute_i32_scalar_return_summaries',
    'initialized_scalar_flow.rs',
);
assertContains(
    initializedScalarFlow,
    'pub(super) fn apply_direct_call_i32_scalar_summary',
    'initialized_scalar_flow.rs',
);
assertContains(
    initializedScalarFlowOps,
    'pub(super) fn propagate_i32_scalar_ops',
    'initialized_scalar_flow_ops.rs',
);
assertContains(
    initializedStrLayout,
    'pub(super) fn seed_str_storage_layout',
    'initialized_str_layout.rs',
);
assertContains(
    initializedAliasRelation,
    'pub(super) struct I32RelationFact',
    'initialized_alias_relation.rs',
);
assertContains(
    initializedAliasRelation,
    'pub(super) struct I32RelationFacts',
    'initialized_alias_relation.rs',
);
assertContains(
    initializedAliasRelationFlow,
    'pub(super) fn facts_with_replaced_prefix',
    'initialized_alias_relation_flow.rs',
);
assertContains(
    initializedAliasRelationOp,
    'pub(super) fn relation_negation',
    'initialized_alias_relation_op.rs',
);
assertContains(
    initializedAliasRelationOp,
    'pub(super) fn relation_holds',
    'initialized_alias_relation_op.rs',
);
assertNotContains(lower, 'struct RawAddressSource', 'lower.rs');
assertContains(
    lowerAggregate,
    'pub(super) fn lower_compiler_field_load_source',
    'lower_aggregate.rs',
);
assertContains(
    lowerAggregate,
    'super::address_projection::{',
    'lower_aggregate.rs must use the shared address projection classifier',
);
assertContains(
    lowerAggregate,
    'AddressProjectionPrimitive::from_intrinsic',
    'lower_aggregate.rs must use typed address projection classification',
);
assertNotContains(
    lowerAggregate,
    'helper_base_name(name) != "add"',
    'lower_aggregate.rs must not classify reference field arithmetic locally',
);
assertContains(
    lower,
    'storage_offset_base_and_offset(expr)',
    'lower.rs place skeleton must use the shared address projection classifier',
);
assertNotContains(
    lower,
    'name == "add"',
    'lower.rs must not classify address add locally',
);
assertContains(
    lowerAggregateProjection,
    'pub(super) fn aggregate_field_projection_by_name',
    'lower_aggregate_projection.rs',
);
assertContains(
    lowerAggregateSelector,
    'pub(super) fn aggregate_field_selector',
    'lower_aggregate_selector.rs',
);
assertContains(
    lowerAggregateSelector,
    'super::address_projection::non_negative_i32_literal',
    'lower_aggregate_selector.rs must share selector literal handling',
);
assertNotContains(
    lowerAggregateSelector,
    'name == "add"',
    'lower_aggregate_selector.rs must not classify field address add locally',
);
assertNotContains(
    lowerAggregateSelector,
    'callee_base_name',
    'lower_aggregate_selector.rs must not reimplement call-head address projection classification',
);
assertContains(
    lowerRawAddress,
    'env.scalars.arithmetic(callee, args,',
    'lower_raw_address.rs must use typed scalar arithmetic classification',
);
assertContains(
    lowerRawAddressReturn,
    'env.scalars.arithmetic(callee, args,',
    'lower_raw_address_return.rs must use typed scalar arithmetic classification',
);
assertContains(
    lowerRawAddressReturnUtil,
    'env.scalars.arithmetic(callee, args,',
    'lower_raw_address_return_util.rs must use typed scalar arithmetic classification',
);
assertContains(
    lowerRawAddress,
    'layout_intrinsic_i64_value_from_callee',
    'lower_raw_address.rs must evaluate call layout constants through shared core intrinsic classification',
);
assertContains(
    lowerRawAddress,
    'layout_intrinsic_i64_value(name, type_args, env)',
    'lower_raw_address.rs must evaluate intrinsic layout constants through shared core intrinsic classification',
);
assertContains(
    lowerRawAddressReturnUtil,
    'layout_intrinsic_i64_value_from_callee',
    'lower_raw_address_return_util.rs must evaluate return call layout constants through shared core intrinsic classification',
);
assertContains(
    lowerRawAddressReturnUtil,
    'layout_intrinsic_i64_value(name, type_args, env)',
    'lower_raw_address_return_util.rs must evaluate return intrinsic layout constants through shared core intrinsic classification',
);
assertNotContains(
    lowerRawAddress,
    'match helper_base_name(name) {',
    'lower_raw_address.rs must not classify scalar arithmetic by local helper-base string match',
);
assertNotContains(
    lowerRawAddressReturn,
    'match helper_base_name(name) {',
    'lower_raw_address_return.rs must not classify scalar arithmetic by local helper-base string match',
);
assertNotContains(
    lowerRawAddressReturnUtil,
    'match helper_base_name(name) {',
    'lower_raw_address_return_util.rs must not classify scalar arithmetic by local helper-base string match',
);
assertNotContains(
    lowerRawAddress,
    'helper_base_name(name) == "size_of"',
    'lower_raw_address.rs must not duplicate size_of spelling outside CoreIntrinsicKind',
);
assertNotContains(
    lowerRawAddressReturnUtil,
    'helper_base_name(name) == "size_of"',
    'lower_raw_address_return_util.rs must not duplicate size_of spelling outside CoreIntrinsicKind',
);
assertContains(
    i32CallFacts,
    'I32ArithmeticPrimitive::from_resource_call_target',
    'i32_call_facts.rs must use typed scalar arithmetic classification',
);
assertNotContains(
    i32CallFacts,
    'resource_call_target_base_name',
    'i32_call_facts.rs must not classify scalar facts by local call-target strings',
);
assertContains(
    lowerCondition,
    'ResourceScalar::Boolean',
    'lower_condition.rs must use typed boolean primitive classification',
);
assertContains(
    lowerCondition,
    'ResourceScalar::Comparison',
    'lower_condition.rs must use typed comparison primitive classification',
);
for (const conditionHelperBranch of ['"or" =>', '"and" =>', '"eq" =>', '"ne" =>', '"lt" =>']) {
    assertNotContains(
        lowerCondition,
        conditionHelperBranch,
        'lower_condition.rs must not classify condition helpers by local string match',
    );
}
assertUsesResourceModuleSymbol(
    borrowSummary,
    'borrow_check',
    'ResourceBorrowCheckEngine',
    'borrow_summary.rs',
);
assertUsesResourceModuleSymbol(
    ownerConsumption,
    'owner_check',
    'ResourceOwnerCheckEngine',
    'owner_consumption.rs',
);
assertUsesResourceModuleSymbol(
    ownerDrop,
    'owner_check',
    'ResourceOwnerCheckEngine',
    'owner_drop.rs',
);
assertUsesResourceModuleSymbol(
    ownerSummary,
    'owner_check',
    'ResourceOwnerCheckEngine',
    'owner_summary.rs',
);
assertUsesResourceModuleSymbol(
    ownerReturn,
    'owner_check',
    'ResourceOwnerCheckEngine',
    'owner_return.rs',
);
assertUsesResourceModuleSymbol(
    ownerReturnApply,
    'owner_check',
    'ResourceOwnerCheckEngine',
    'owner_return_apply.rs',
);
assertUsesResourceModuleSymbol(
    ownerReturnUnknown,
    'owner_check',
    'ResourceOwnerCheckEngine',
    'owner_return_unknown.rs',
);
assertUsesResourceModuleSymbol(
    ownerReturnView,
    'owner_check',
    'ResourceOwnerCheckEngine',
    'owner_return_view.rs',
);
assertUsesResourceModuleSymbol(
    ownerExpr,
    'owner_check',
    'ResourceOwnerCheckEngine',
    'owner_expr.rs',
);
assertContains(ownerExpr, 'fn check_expr', 'owner_expr.rs');
assertNotContains(ownerCheck, 'fn check_expr', 'owner_check.rs');
assertContains(
    ownerDrop,
    'fn auto_drop_scope_owner_obligations',
    'owner_drop.rs',
);
assertContains(ownerDrop, 'fn drop_owner_obligation', 'owner_drop.rs');
assertContains(
    ownerRawViewModel,
    'enum RawAddressViewOwnership',
    'owner_raw_view_model.rs',
);
const rawOwnerAliasPolicy = braceBlock(
    ownerSummaryRawTransfer,
    'fn raw_owner_alias_transfer_kind',
    'owner_summary_raw_transfer.rs',
);
assertContains(
    ownerSummaryRawTransfer,
    'enum RawOwnerAliasTransferKind',
    'owner_summary_raw_transfer.rs',
);
const rawOwnerAliasTransfer = braceBlock(
    ownerSummaryRawTransfer,
    'pub(super) fn push_transferred_raw_owner_view_aliases',
    'owner_summary_raw_transfer.rs',
);
assertContains(
    rawOwnerAliasTransfer,
    'match raw_owner_alias_transfer_kind(raw_views, source, kind) {',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertContains(
    rawOwnerAliasTransfer,
    'RawOwnerAliasTransferKind::NonOwningProjection => {',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertContains(
    rawOwnerAliasTransfer,
    'raw_views.mark_non_owning_projection(target);',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertContains(
    rawOwnerAliasTransfer,
    'RawOwnerAliasTransferKind::NonOwning => {',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertContains(
    rawOwnerAliasTransfer,
    'raw_views.mark_non_owning(target);',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertContains(
    rawOwnerAliasTransfer,
    'RawOwnerAliasTransferKind::OwnerAlias => {',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertContains(
    rawOwnerAliasTransfer,
    'push_transferred_aliases(aliases, source, target)',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertContains(
    rawOwnerAliasPolicy,
    'RawAddressViewKind::NonOwningProjection | RawAddressViewKind::InternalHelper => {\n            RawOwnerAliasTransferKind::NonOwningProjection',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertMatches(
    rawOwnerAliasPolicy,
    /RawAddressViewKind::Offset\s*\|\s*RawAddressViewKind::MemPtrOffset\s+if raw_views\.contains_non_owning_projection\(source\) =>/,
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertMatches(
    rawOwnerAliasPolicy,
    /RawAddressViewKind::Offset\s*\|\s*RawAddressViewKind::MemPtrOffset\s+if raw_views\.contains_non_owning\(source\) =>/,
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertContains(
    rawOwnerAliasPolicy,
    'RawAddressViewKind::Offset | RawAddressViewKind::MemPtrOffset => {',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
assertNotContains(
    rawOwnerAliasPolicy,
    '_ =>',
    'owner_summary_raw_transfer.rs raw owner alias policy',
);
const rawViewReturnKindPolicy = braceBlock(
    ownerSummaryRawViewReturn,
    'fn non_owning_raw_view_return_kind',
    'owner_summary_raw_view_return.rs',
);
assertContains(
    rawViewReturnKindPolicy,
    'RawAddressViewOwnership::NonOwning => OwnerNonOwningRawViewKind::AliasView',
    'owner_summary_raw_view_return.rs raw view return policy',
);
assertContains(
    rawViewReturnKindPolicy,
    'RawAddressViewOwnership::NonOwningProjection => OwnerNonOwningRawViewKind::ProjectionView',
    'owner_summary_raw_view_return.rs raw view return policy',
);
assertContains(
    rawViewReturnKindPolicy,
    'RawAddressViewOwnership::AddressView => OwnerNonOwningRawViewKind::AliasView',
    'owner_summary_raw_view_return.rs raw view return policy',
);
assertNotContains(
    rawViewReturnKindPolicy,
    '_ =>',
    'owner_summary_raw_view_return.rs raw view return policy',
);
assertContains(
    ownerReturnUnknown,
    'apply_unknown_indirect_call_return_owner',
    'owner_return_unknown.rs',
);
assertNotContains(
    ownerReturn,
    'fn apply_unknown_indirect_call_return_owner',
    'owner_return.rs',
);
assertUsesResourceModuleSymbol(
    effectSummaryIdentity,
    'effect_check',
    'ResourceEffectBoundaryEngine',
    'effect_summary_identity.rs',
);
assertUsesResourceModuleSymbol(
    effectReturnEscape,
    'effect_return_protection',
    'raw_identity_projection_has_owner_protection',
    'effect_return_escape.rs',
);
assertUsesResourceModuleSymbol(
    effectSummaryIdentity,
    'effect_return_summary_filter',
    'raw_identity_return_projection_requires_summary',
    'effect_summary_identity.rs',
);
assertContains(
    effectReturnSummaryFilter,
    'pub(super) fn raw_identity_return_projection_requires_summary',
    'effect_return_summary_filter.rs',
);
assertContains(
    effectReturnSummaryFilter,
    'fn raw_identity_projection_has_summary_owner_carrier_protection',
    'effect_return_summary_filter.rs must keep internal provenance summary filtering separate from public escape filtering',
);
assertNotContains(
    effectReturnSummaryFilter,
    'raw_identity_projection_has_owner_protection',
    'effect_return_summary_filter.rs must not re-couple internal provenance summaries to public escape filtering',
);
assertContains(
    effectReturnSummaryFilter,
    'resolved == types.str()\n        || (!type_is_owner_token(types, resolved)\n            && !raw_identity_type_is_enum_like(types, resolved)\n            && raw_identity_type_is_structural_owner_carrier(types, resolved))',
    'effect_return_summary_filter.rs must keep enum payload owner provenance while suppressing opaque str and structural owner carriers',
);
assertContains(
    effectReturnSummaryFilter,
    'raw_identity_type_is_structural_owner_carrier',
    'effect_return_summary_filter.rs must suppress structural owner carriers without stdlib allowlists',
);
assertContains(
    effectReturnSummaryFilterTests,
    'summary_filter_keeps_direct_owner_token_internal_provenance',
    'effect_return_summary_filter.rs must keep direct owner-token internal provenance summaries',
);
assertContains(
    effectReturnSummaryFilterTests,
    'summary_filter_tracks_the_owner_token_and_hides_other_aggregate_fields',
    'effect_return_summary_filter.rs must track the owner token while hiding its internal address and plain sibling fields',
);
assertContains(
    rawPointerType,
    'raw_identity_type_is_structural_owner_carrier',
    'raw_pointer_type.rs must suppress structural owner carriers without stdlib allowlists',
);
assertContains(
    readResource('raw_pointer_owner_carrier_tests.rs'),
    'summary_carrier_excludes_owner_token_carriers',
    'raw_pointer_owner_carrier_tests.rs must cover owner-token carriers with plain i32 metadata fields',
);
assertContains(
    readResource('raw_pointer_owner_carrier_tests.rs'),
    'summary_carrier_excludes_enum_backed_owner_storage_carriers',
    'raw_pointer_owner_carrier_tests.rs must cover enum-backed owner storage carriers',
);
assertContains(
    effectSummaryIdentity,
    'raw_identity_return_projection_requires_summary(types, place, &suffix, ty)',
    'effect_summary_identity.rs must filter protected raw identities before recording summaries',
);
assertContains(
    effect,
    'compute_raw_pointer_return_summaries(module, types, graph)',
    'effect.rs must share the dependency graph with raw pointer summary construction',
);
assertContains(
    effect,
    'compute_raw_identity_return_summaries(module, &pointer_summary_index, types, graph)',
    'effect.rs must pass TypeCtx and the same graph and pointer index to raw identity summary construction',
);
assertUsesResourceModuleSymbol(
    effectSummaryIdentity,
    'summary_worklist',
    'SummaryWorklist',
    'effect_summary_identity.rs',
);
assertUsesResourceModuleSymbol(
    readResource('effect_summary_pointer.rs'),
    'summary_worklist',
    'SummaryWorklist',
    'effect_summary_pointer.rs',
);
assertNotContains(
    effectSummaryIdentity,
    'for _ in 0..=module.functions.len()',
    'effect_summary_identity.rs must not reintroduce full-module fixed-point sweeps',
);
assertNotContains(
    readResource('effect_summary_pointer.rs'),
    'for _ in 0..=module.functions.len()',
    'effect_summary_pointer.rs must not reintroduce full-module fixed-point sweeps',
);
assertNotContains(
    lowerRawAddressReturn,
    'FieldAccessorKind::from_call_base_name',
    'lower_raw_address_return.rs must not classify transparent field projection proof from ordinary callee spelling',
);
assertContains(
    lowerRawAddressReturn,
    'enum RawAddressReturnCalleeEvidence',
    'lower_raw_address_return.rs must keep explicit callee evidence for transparent raw-address proof',
);
assertContains(
    lowerRawAddressReturn,
    'Self::OrdinaryCall => None',
    'lower_raw_address_return.rs must reject ordinary direct calls as field accessor proof evidence',
);
assertContains(
    lowerRawAddressReturn,
    'Self::Intrinsic => FieldAccessorKind::from_intrinsic_name(helper_base_name(name))',
    'lower_raw_address_return.rs must restrict field accessor proof evidence to typed intrinsic classification',
);
assertContains(
    lowerRawAddressOffset,
    'pub(super) enum RawAddressOffset',
    'lower_raw_address_offset.rs',
);
assertContains(
    lowerRawAddressOffset,
    'pub(super) fn symbolic',
    'lower_raw_address_offset.rs',
);
assertContains(
    lowerRawAddressReturn,
    'CompilerMemoryFieldSpec::RawI32.name()',
    'lower_raw_address_return.rs must derive raw field spelling from CompilerMemoryFieldSpec',
);
assertNotContains(
    lowerRawAddressReturn,
    'matches!(base_name, "get" | "get_field")',
    'lower_raw_address_return.rs must not duplicate field accessor spelling',
);
assertNotContains(
    lowerRawAddressReturn,
    'field_name == "raw"',
    'lower_raw_address_return.rs must not duplicate raw field spelling',
);
assertNotContains(
    lowerRawAddressReturn,
    'Some("raw")',
    'lower_raw_address_return.rs must not duplicate raw field spelling',
);
assertUsesResourceModuleSymbol(
    placeUtils,
    'variant_name',
    'normalize_variant_name',
    'place_utils.rs',
);
assertUsesResourceModuleSymbol(
    placeUtils,
    'variant_name',
    'match_pattern_variant_name',
    'place_utils.rs',
);
assertUsesResourceModuleSymbol(
    placeUtils,
    'variant_name',
    'variant_names_match',
    'place_utils.rs',
);
assertUsesResourceModuleSymbol(
    placeUtils,
    'variant_name',
    'variant_family_name',
    'place_utils.rs',
);
assertContains(
    readResource('variant_name.rs'),
    'crate::qualified_name::member_tail',
    'variant_name.rs',
);
assertNotContains(
    placeUtils,
    'fn canonical_variant_name',
    'place_utils.rs',
);
for (const resourceFileName of resourceFiles) {
    if (resourceFileName === 'variant_name.rs') {
        continue;
    }
    assertNotContains(
        readResource(resourceFileName),
        'rsplit("::")',
        resourceFileName,
    );
}
assertContains(
    compilerMemoryPlace,
    'compiler_memory_type_field_index(memory_type, field)',
    'compiler_memory_place.rs must derive compiler memory field index from shared field specs',
);
assertContains(
    compilerMemoryPlace,
    'compiler_memory_type_field_offset_bytes(memory_type, field)',
    'compiler_memory_place.rs must derive compiler memory field offsets from shared field specs',
);
assertContains(
    compilerMemoryPlace,
    'type_is_compiler_memory_type(types, place.ty, memory_type)',
    'compiler_memory_place.rs must require TypeCtx compiler memory identity before building field places',
);
assertNotContains(
    readResource('lower_raw_address_place.rs'),
    'PlaceProjection::Field {\n            index: 0,\n            offset_bytes: 0,',
    'lower_raw_address_place.rs must not hand-code compiler memory field projections',
);
assertNotContains(
    readResource('initialized_summary_indirect_release.rs'),
    'PlaceProjection::Field {\n            index: 0,\n            offset_bytes: 0,',
    'initialized_summary_indirect_release.rs must not duplicate compiler memory field projections',
);

const declaredFiles = declaredResourceFiles(mod);
for (const name of resourceFiles) {
    if (name === 'mod.rs') continue;
    assert(
        declaredFiles.has(name),
        `resource/mod.rs or a resource test module must declare ${name}`,
    );
}

console.log('resource checker responsibility ok');
