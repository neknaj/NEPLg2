#!/usr/bin/env node
"use strict";

const { candidateDistDirs } = require("./util_paths");
const { loadCompilerFromCandidates } = require("./compiler_loader");
const { compileWithLocalStdlib } = require("./cli");

const modules = [
    ["alloc/gui/font", [
        "gui_sfnt_simple_glyph_render_stroke_join_geometry_test_policy_matrix",
        "gui_sfnt_simple_glyph_render_stroke_closure_test_style_projection",
        "gui_sfnt_simple_glyph_render_stroke_test_neutral_line_side_edge",
        "gui_font_registered_face_simple_glyph_indexed_stroke_join_geometry_test_completed_owner",
        "gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_force_push_failure",
        "gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_normal_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_work_bound_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_coordinate_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan_test_quadratic_direction_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_frame_entry_bridge_test_normal_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_frame_entry_bridge_test_aggregation_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_frame_entry_bridge_test_prepare_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_batch_drain_test_continuation_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_batch_drain_test_complete_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_batch_drain_test_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_batch_range_bridge_test_normal_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_batch_range_bridge_test_entry_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_byte_storage_bridge_test_normal_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_byte_storage_bridge_test_entry_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_plan_bridge_test_normal_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_plan_bridge_test_entry_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_plan_bridge_test_tile_rows_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_payload_bridge_test_normal_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_payload_bridge_test_entry_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_payload_bridge_test_index_recovery_contract",
    ]],
    ["alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_with_prepared_test_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_count_step_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_start_bridge_test_normal_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_start_bridge_test_entry_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_start_bridge_test_index_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_step_bridge_test_continuation_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_step_bridge_test_budget_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_step_bridge_test_entry_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_completed_bridge_test_completed_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_completed_bridge_test_pending_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_completed_bridge_test_budget_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_count_completed_bridge_test_entry_recovery_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_encode_seed_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_encode_cursor_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_writer_plan_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_storage_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_write_cursor_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_write_step_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_write_completed_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_encoded_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_packet_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_present_frame_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_present_run_cursor_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_present_run_step_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_completed_step_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_present_frame_recovery_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_command_cursor_start_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_command_cursor_step_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_command_cursor_run_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_command_cursor_end_frame_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_command_cursor_completed_bridge_test_success_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_terminal_record_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_terminal_record_bridge_test_success_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_record_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_begin_frame_record_bridge_test_success_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_virtual_drain_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_begin_frame_virtual_drain_bridge_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_virtual_drain_test_owner_from_completed",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_schedule_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_packed_mask_resource_software_drain_compositor_tile_rle_begin_frame_schedule_bridge_test_success_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_host_request_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_request_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_request_test_unsupported_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_dispatch_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_dispatch_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_dispatch_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_dispatch_loop_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_dispatch_loop_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_dispatch_loop_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_host_execution_driver_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_execution_driver_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_execution_driver_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_host_action_executor_session_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_action_executor_session_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_action_executor_session_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_host_action_completion_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_action_completion_test_success_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_action_completion_test_unsupported_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_action_completion_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_recovered_state_scheduler_decision_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_recovered_state_scheduler_decision_test_resume_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_recovered_state_scheduler_decision_test_abort_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_retry_policy_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_retry_policy_test_retry_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_retry_policy_test_exhausted_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_retry_policy_test_unsupported_candidate_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_retry_policy_test_abort_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_retry_policy_test_non_retriable_contract",
    ]],
    ["platforms/gui/web/font_registered_begin_frame_retry_executor_test", [
        "gui_font_web_registered_begin_frame_retry_executor_test_unsupported_contract",
    ]],
    ["platforms/gui/web/font_registered_begin_frame_retry_success_phase_test", [
        "gui_font_web_registered_begin_frame_retry_success_phase_test_contract",
    ]],
    ["platforms/gui/web/font_registered_begin_frame_retry_yield_scheduler_test", [
        "gui_font_web_registered_begin_frame_retry_yield_scheduler_test_resume_contract",
        "gui_font_web_registered_begin_frame_retry_yield_scheduler_test_abort_contract",
        "gui_font_web_registered_begin_frame_retry_yield_scheduler_test_owner",
    ]],
    ["platforms/gui/web/font_registered_run_executor_test", [
        "gui_font_web_registered_run_executor_test_success_contract",
        "gui_font_web_registered_run_executor_test_failure_contract",
        "gui_font_web_registered_run_executor_test_fresh_run_owner",
        "gui_font_web_registered_run_executor_test_success_owner",
    ]],
    ["platforms/gui/web/font_registered_end_frame_command_test", [
        "gui_font_web_registered_end_frame_command_test_contract",
        "gui_font_web_registered_end_frame_command_test_non_continue_contract",
        "gui_font_web_registered_end_frame_command_test_all_contract",
        "gui_font_web_registered_end_frame_command_test_owner",
    ]],
    ["platforms/gui/web/font_registered_end_frame_executor_test", [
        "gui_font_web_registered_end_frame_executor_test_contract",
        "gui_font_web_registered_end_frame_executor_test_success",
    ]],
    ["platforms/gui/web/font_registered_terminal_completion_test", [
        "gui_font_web_registered_terminal_completion_test_contract",
    ]],
    ["platforms/gui/web/font_registered_resumed_web_loop_test", [
        "gui_font_web_registered_resumed_web_loop_test_contract",
        "gui_font_web_registered_resumed_web_loop_test_run_failure",
        "gui_font_web_registered_resumed_web_loop_test_runtime_contract",
    ]],
    ["platforms/gui/web/font_registered_unified_web_frame_test", [
        "gui_font_web_registered_unified_web_frame_test_contract",
    ]],
    ["platforms/gui/web/font_registered_run_success_phase_test", [
        "gui_font_web_registered_run_success_phase_test_contract",
    ]],
    ["platforms/gui/web/font_registered_run_phase_driver_test", [
        "gui_font_web_registered_run_phase_driver_test_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_host_action_yield_resume_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_action_yield_resume_test_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_host_action_yield_resume_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_next_command_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_next_command_test_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_next_command_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_run_record_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_run_record_test_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_run_record_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_run_schedule_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_run_schedule_test_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_run_schedule_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_run_host_request_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_run_host_request_test_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_run_host_request_test_failure_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_end_frame_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_end_frame_test_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_end_frame_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_end_frame_record_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_end_frame_record_test_contract",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_end_frame_schedule_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_end_frame_schedule_test_contract",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_end_frame_schedule_test_owner",
    ]],
    ["std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_terminal_command_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_begin_frame_resumed_terminal_command_test_contract",
    ]],
    ["alloc/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_two_run_fixture_test", [
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_two_run_fixture_test_completed",
        "gui_font_registered_face_simple_glyph_indexed_stroke_compositor_tile_rle_two_run_fixture_test_contract",
    ]],
    ["platforms/gui/web/font_registered_two_run_supplied_owner_test", [
        "gui_font_web_registered_two_run_supplied_owner_test_fresh_run_owner",
        "gui_font_web_registered_two_run_supplied_owner_test_contract",
    ]],
];

// 通常のビルドではテスト関数を一つずつ同じ行位置で参照し、診断したファイルと行を照合する。
// 各モジュールでの名前解決は一回で済み、依存側だけに発生したエラーも検出できる。
function checkExcluded(api, groups) {
    const names = groups.flatMap(([, list]) => list);
    const lines = ["#entry main", "#indent 4", "#target std"];
    for (const [path] of groups) lines.push(`#import "${path}" as *`);
    lines.push("fn main %fn void i32 \\void:");
    const expected = new Map();
    for (const name of names) {
        lines.push("    " + name);
        expected.set(lines.length, name);
    }
    lines.push("    0", "");
    try {
        compileWithLocalStdlib(api, { source: lines.join("\n") });
    } catch (error) {
        const diagnostic = String(error?.message || error).replace(/\x1b\[[0-9;]*m/g, "");
        const errors = diagnostic.split(/(?=^error\[)/m).filter(part => part.startsWith("error["));
        if (!errors.length) throw error;
        for (const entry of errors) {
            const position = /^error\[resolve\.identifier\.undefined\][^\n]*\n\s*-->\s*\/virtual\/entry\.nepl:(\d+):5\r?\n\s*\d+ \|\s+(\w+)\r?$/m.exec(entry);
            if (!position || expected.get(Number(position[1])) !== position[2]) throw new Error(entry);
            expected.delete(Number(position[1]));
        }
    }
    if (expected.size) {
        throw new Error("Unexpectedly visible in a normal build:\n" + [...expected.values()].join("\n"));
    }
    return names.length;
}

async function main() {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const requested = process.argv[2];
    const groups = modules.map(([path, names]) => [
        path, requested === undefined ? names : names.filter(name => name === requested),
    ]).filter(([, names]) => names.length);
    if (!groups.length) throw new Error(`Unknown registered GUI font helper: ${requested}`);
    const count = checkExcluded(api, groups);
    console.log(`Normal GUI font build excludes ${count} helpers from ${groups.length} modules.`);
}

main().catch(error => {
    console.error(String(error?.stack || error?.message || error));
    process.exitCode = 1;
});
