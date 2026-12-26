#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const { instantiateGuiTest, verifyChild, runGuiTest } = require("./gui_test_runtime");

const source = String.raw`#entry main
#indent 4
#target std
#import "platforms/gui/web/font_registered_budgeted_run_polling_loop_test" as * with tests

fn main %impure fn void i32 \void:
    gui_font_web_registered_budgeted_run_polling_loop_test_contract
`;

// ケース間で Wasm のメモリ、イベントの読み出し位置、呼び出し回数を共有しない。
function runCase(module, requestStatus, pollStatus) {
    const calls = { begin: 0, run: 0, end: 0, timer: 0, poll: 0 };
    const events = [
        { kind: 6, windowId: 4, timerId: 7, tick: 1 },
        { kind: 6, windowId: 3, timerId: 7, tick: 1 },
    ];
    let current = null;
    const nepl_gui_web = {
        compositor_tile_present_begin() { calls.begin++; return 0; },
        compositor_tile_present_run() { calls.run++; return 0; },
        compositor_tile_present_end() { calls.end++; return 0; },
        request_timer(windowId, timerId, intervalMs, repeating) {
            calls.timer++;
            assert.deepEqual({ windowId, timerId, intervalMs, repeating },
                { windowId: 3, timerId: 7, intervalMs: 1, repeating: 0 });
            return requestStatus;
        },
        poll_event_kind() {
            calls.poll++;
            if (pollStatus < 0) return pollStatus;
            current = events.shift();
            assert.ok(current, "the loop polled after receiving the requested event");
            return current.kind;
        },
        // Web Worker は座標を持たないタイマーイベントに対して 0 を返す。
        last_event_point_x_milli() { return 0; },
        last_event_point_y_milli() { return 0; },
        last_event_window_id() { return current.windowId; },
        last_event_timer_id() { return current.timerId; },
        last_event_timer_tick() { return current.tick; },
    };
    return { value: instantiateGuiTest(module, nepl_gui_web).main(), calls };
}

function runCases(module) {
    return {
        scheduleFailed: runCase(module, -1, 0),
        pollFailed: runCase(module, 0, -1),
        success: runCase(module, 0, 0),
    };
}

async function run() {
    // 子が終了コード 0 で途中終了しても、全ケースの結果がなければ失敗とする。
    const results = await verifyChild([__filename, "--child"], {
        scheduleFailed: { value: 13, calls: { begin: 1, run: 1, end: 0, timer: 1, poll: 0 } },
        pollFailed: { value: 14, calls: { begin: 1, run: 1, end: 0, timer: 1, poll: 1 } },
        success: { value: 12, calls: { begin: 1, run: 2, end: 0, timer: 1, poll: 2 } },
    });
    const calls = { begin: 0, run: 0, end: 0, timer: 0, poll: 0 };
    for (const result of Object.values(results)) {
        for (const key of Object.keys(calls)) calls[key] += result.calls[key];
    }
    return { ok: true, scheduleFailed: results.scheduleFailed.value, pollFailed: results.pollFailed.value,
        evidence: results.success.value, calls };
}

if (require.main === module) runGuiTest(source, runCases, run);

module.exports = { run, runCases };
