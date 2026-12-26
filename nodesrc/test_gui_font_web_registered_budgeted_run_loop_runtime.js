#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const { instantiateGuiTest, verifyChild, runGuiTest } = require("./gui_test_runtime");

const source = String.raw`#entry main
#indent 4
#target std
#import "core/option" as *
#import "platforms/gui/web/font_registered_budgeted_run_loop_test" as * with tests
#extern "nepl_gui_web" "test_enqueue" fn test_enqueue %impure fn void i32
#extern "nepl_gui_web" "test_delay_ms" fn test_delay_ms %impure fn void i32

fn main %impure fn void i32 \void:
    let delay %Option i32 match test_enqueue:
        1: Option::None
        _: Option::Some test_delay_ms
    gui_font_web_registered_budgeted_run_loop_test_contract delay
`;

const tick = { kind: 6, windowId: 3, timerId: 7, tick: 1 };
const empty = { kind: 0 };
const cases = [
    { name: "ready", delay: null, expected: 6 },
    { name: "failure", status: -1, expected: 7 },
    { name: "rejected", status: -2, expected: 8 },
    { name: "exhausted", status: -3, expected: 10 },
    { name: "backendFailure", status: -4, expected: 11 },
    { name: "zero", delay: 0, expected: 8 },
    { name: "negative", delay: -1, expected: 8 },
    { name: "unavailable", events: [{ kind: -1 }], expected: 13 },
    { name: "badTick", events: [{ ...tick, tick: -1 }], expected: 12 },
    { name: "waiting", events: Array(5).fill(empty), expected: 14 },
    { name: "immediate", delay: 17, events: [{ ...tick, tick: 0 }], expected: 9 },
    {
        name: "wake",
        events: [
            empty,
            { kind: 1, windowId: 3, actionId: 1 },
            { ...tick, windowId: 4 },
            { ...tick, timerId: 8 },
            tick,
        ],
        expected: 9,
    },
];

// 同じモジュールからケースごとに別のインスタンスを生成する。ホストの呼び出し順と引数も照合する。
function runCase(module, { name, delay = 1, status = 0, events = [] }) {
    const calls = [];
    let index = 0;
    let current;
    const host = {
        test_enqueue() { return delay === null ? 1 : 0; },
        test_delay_ms() { assert.notEqual(delay, null, name); return delay; },
        compositor_tile_present_begin() { calls.push("begin"); return 0; },
        request_timer(windowId, timerId, intervalMs, repeating) {
            calls.push({ windowId, timerId, intervalMs, repeating });
            return status;
        },
        poll_event_kind() {
            current = events[index++];
            assert.ok(current, `unexpected poll in ${name}`);
            calls.push("poll");
            return current.kind;
        },
        last_event_window_id() { return current.windowId; },
        last_event_point_x_milli() { return 0; },
        last_event_point_y_milli() { return 0; },
        last_event_action_id() { assert.equal(current.kind, 1, name); return current.actionId; },
        last_event_timer_id() { assert.equal(current.kind, 6, name); return current.timerId; },
        last_event_timer_tick() { assert.equal(current.kind, 6, name); return current.tick; },
    };
    return { value: instantiateGuiTest(module, host).main(), calls };
}

function runCases(module) {
    return Object.fromEntries(cases.map(test => [test.name, runCase(module, test)]));
}

async function run() {
    const expected = {};
    for (const { name, delay = 1, events = [], expected: value } of cases) {
        const calls = ["begin"];
        if (delay > 0) calls.push({ windowId: 3, timerId: 7, intervalMs: delay, repeating: 0 });
        for (const _event of events) calls.push("poll");
        expected[name] = { value, calls };
    }
    const results = await verifyChild([__filename, "--child"], expected);
    const values = Object.fromEntries(cases.map(({ name }) => [name, results[name].value]));
    return { ok: true, ...values, requested: results.wake.calls[1] };
}

if (require.main === module) runGuiTest(source, runCases, run);

module.exports = { run, runCases };
