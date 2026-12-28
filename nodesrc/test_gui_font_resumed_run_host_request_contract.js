#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "..");
const read = (relative) => fs.readFileSync(path.join(root, relative), "utf8");
const dispatchLoop = read("stdlib/std/gui/compositor_tile_present_dispatch_loop.nepl");
const schedule = read("stdlib/std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_run_schedule.nepl");
const hostRequest = read("stdlib/std/gui/font/registered_face/simple_glyph/indexed/stroke_compositor_tile_rle_begin_frame_resumed_run_host_request.nepl");
const webExecutor = read("stdlib/platforms/gui/web/font_registered_run_executor.nepl");
const webRuntime = read("nodesrc/test_gui_font_web_registered_run_executor_runtime.js");

assert.match(dispatchLoop, /GuiRgba8888CompositorTileRlePresentDispatchLoopScheduleOnlyStep:\s*\r?\n\s*previous .*\r?\n\s*state .*\r?\n\s*phase .*\r?\n\s*record /);
assert.match(dispatchLoop, /schedule_step_record[\s\S]*ScheduleOnlyStep state next phase record/);
assert.match(dispatchLoop, /schedule_only_step_into_host_request_pending[\s\S]*schedule_only_step_previous[\s\S]*schedule_only_step_record[\s\S]*host_import_request host record[\s\S]*pending_request_new previous next request post_phase/);
assert.doesNotMatch(dispatchLoop.match(/pub fn gui_rgba8888_compositor_tile_rle_present_dispatch_loop_schedule_only_step_into_host_request_pending[\s\S]*?(?=\n\/\/:|\n\n\/\/:)/)?.[0] || "", /schedule_step_record|dispatch_step_record|host_executor|#extern/);

assert.match(schedule, /run_record_owner_into_schedule[\s\S]*schedule_step_record policy state record/);
assert.match(schedule, /RunScheduleOwnerParts[\s\S]*step .*\r?\n\s*scheduled /);
assert.doesNotMatch(schedule, /impl (Clone|Copy) for GuiFontRegisteredFaceSimpleGlyphIndexedStrokeCompositorTileRleBeginFrameResumedRunScheduleOwner/);

assert.match(hostRequest, /run_schedule_owner_into_host_request[\s\S]*run_schedule_owner_into_parts owner[\s\S]*host_command_step_result &step[\s\S]*RunRecord[\s\S]*schedule_only_step_into_host_request_pending host scheduled/);
assert.doesNotMatch(hostRequest, /schedule_step_record|dispatch_step_record|pending_request_new|#extern|executor|while|queue|timer|fallback/);
assert.match(hostRequest, /owner_into_parts/);
assert.match(hostRequest, /error_into_parts/);
assert.match(hostRequest, /owner_free[\s\S]*command_cursor_step_free/);
assert.match(hostRequest, /error_free[\s\S]*command_cursor_step_free/);
assert.doesNotMatch(hostRequest, /impl (Clone|Copy) for GuiFontRegisteredFaceSimpleGlyphIndexedStrokeCompositorTileRleBeginFrameResumedRunHostRequest/);

// 再開時に受け取ったレコードと診断を、通常の実行経路へそのまま引き渡す。
function executorBody(name) {
    const head = 'pub fn ' + name + ' ';
    const bodies = webExecutor.split(/\r?\n(?=\S)/).filter(block => block.startsWith(head));
    assert.equal(bodies.length, 1, name);
    return bodies[0];
}
const resume = executorBody('gui_font_web_registered_retry_yield_next_command_execute_run');
const execute = executorBody('gui_font_web_registered_run_record_execute');
assert.match(resume, /yield_next_command_owner_into_parts owner[\s\S]*next_command_owner_into_run_record next_owner[\s\S]*gui_font_web_registered_run_record_execute host policy support previous_category previous_diagnostic spent_budget record_owner/);
assert.match(execute, /run_record_owner_into_schedule policy record_owner[\s\S]*run_schedule_owner_into_host_request host scheduled[\s\S]*run_host_request_owner_into_parts request_owner/);
assert.match(execute, /host_execution_driver_prepare pending[\s\S]*executor_session_start driver[\s\S]*executor_session_request session[\s\S]*gui_web_compositor_host_executor_step support action_pending/);
assert.doesNotMatch(webExecutor, /dispatch_loop_step_record|schedule_only_step_into_host_request_pending|host_import_request host|pending_request_new|execute_action|#extern|while|queue|timer|fallback/);
assert.match(webExecutor, /GuiFontWebRegisteredRunExecutionSuccessParts/);
assert.match(webExecutor, /GuiFontWebRegisteredRunExecutionCompleteErrorParts:[\s\S]*step .*\r?\n\s*lower /);
assert.match(webExecutor, /run_execution_complete_error_into_parts[\s\S]*field::get error "step" field::get error "lower"/);
assert.match(webExecutor, /run_execution_error_into_recovery[\s\S]*ScheduleFailed[\s\S]*HostRequestFailed[\s\S]*UnexpectedSessionCompleted[\s\S]*CompletionFailed/);
assert.match(webExecutor, /run_execution_error_free[\s\S]*attempt_driver_error_close[\s\S]*command_cursor_step_free/);
assert.doesNotMatch(webExecutor, /impl (Clone|Copy) for GuiFontWebRegisteredRunExecution/);

assert.match(webRuntime, /compositor_tile_present_begin\(\)[\s\S]*return 0/);
assert.match(webRuntime, /compositor_tile_present_run\(\)[\s\S]*return runStatus/);
assert.match(webRuntime, /compositor_tile_present_end\(\)[\s\S]*return -1/);
assert.match(webRuntime, /begin: 1, run: 1, end: 0/);
assert.match(webRuntime, /success[\s\S]*1023[\s\S]*failure[\s\S]*-1, 15/);

console.log("registered resumed Run host request contract passed");
