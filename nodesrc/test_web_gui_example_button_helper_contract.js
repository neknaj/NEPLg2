#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

function readRepoFile(...parts) {
    return fs.readFileSync(path.resolve(__dirname, "..", ...parts), "utf8");
}

function sliceBetween(source, startPattern, endPattern) {
    const start = source.search(startPattern);
    assert.notEqual(start, -1, `missing start pattern ${startPattern}`);
    const rest = source.slice(start);
    const end = rest.search(endPattern);
    assert.notEqual(end, -1, `missing end pattern ${endPattern}`);
    return rest.slice(0, end);
}

function assertSharedButtonCall(source, label) {
    assert.match(source, /gui_web_button_config/, `${label} must construct GuiWebButtonConfig`);
    assert.match(source, /gui_web_stdout_button/, `${label} must use gui_web_stdout_button`);
}

const buttonEmission = /\bgui_web_stdout_fill_rect\b[\s\S]*\btext\s+\w+\s+\w+[\s\S]*\bgui_web_stdout_action_rect\b/;

function assertNoLocalButtonEmission(functionSource, label) {
    assert.doesNotMatch(functionSource, buttonEmission, `${label} must not hand-roll fill/text/action emission`);
}

function runWebGuiExampleButtonHelperContractRegression() {
    const stdoutSource = readRepoFile("stdlib", "platforms", "gui", "web", "stdout_protocol.nepl");
    const counterSource = readRepoFile("examples", "gui_counter.nepl");
    const lifeSource = readRepoFile("examples", "gui_life.nepl");
    const mandelbrotSource = readRepoFile("examples", "gui_mandelbrot.nepl");
    const calculatorSource = readRepoFile("examples", "gui_calculator.nepl");
    const scientificSource = readRepoFile("examples", "gui_scientific_calculator.nepl");
    const paintSource = readRepoFile("examples", "gui_paint.nepl");
    const breakoutSource = readRepoFile("examples", "gui_breakout.nepl");

    assert.match(stdoutSource, /pub struct GuiWebButtonConfig/);
    assert.match(stdoutSource, /pub fn gui_web_button_config /);
    assert.match(stdoutSource, /pub fn gui_web_stdout_button /);
    const button = sliceBetween(stdoutSource, /^pub fn gui_web_stdout_button\b/m, /^pub fn gui_web_stdout_animation_timer\b/m);
    assert.match(button, buttonEmission);
    assert.doesNotMatch(stdoutSource, /CanvasRenderingContext2D|HTMLCanvasElement|document\.|window\./);

    for (const [label, source] of [
        ["life", lifeSource],
        ["calculator", calculatorSource],
        ["scientific calculator", scientificSource],
        ["paint", paintSource],
    ]) {
        assertSharedButtonCall(source, label);
    }

    assertNoLocalButtonEmission(
        sliceBetween(calculatorSource, /fn calculator_present_button\b/, /fn calculator_present_buttons\b/),
        "calculator_present_button",
    );
    assertNoLocalButtonEmission(
        sliceBetween(scientificSource, /fn sci_present_button\b/, /fn sci_present_buttons\b/),
        "sci_present_button",
    );
    assertNoLocalButtonEmission(
        sliceBetween(lifeSource, /fn life_present_button\b/, /fn life_present_status\b/),
        "life_present_button",
    );
    const controls = sliceBetween(mandelbrotSource, /^fn mandelbrot_controls\b/m, /^fn mandelbrot_render\b/m);
    const hit = sliceBetween(mandelbrotSource, /^fn mandelbrot_hit\b/m, /^fn mandelbrot_inside_cell\b/m);
    for (const action of ["preview", "hd", "detail"]) {
        const rect = "mandelbrot_" + action + "_rect model";
        assert.ok(controls.includes(rect) && hit.includes(rect), "painting and input must share " + rect);
    }
    assert.match(hit, /gui_rect_contains_point/);
    assert.doesNotMatch(mandelbrotSource, /gui_web_stdout_|GuiWebButtonConfig/);
    const pointerTargets = sliceBetween(breakoutSource, /^fn target_at\b/m, /^fn paddle_position\b/m);
    const buttons = sliceBetween(breakoutSource, /^fn button\b/m, /^fn hud\b/m);
    assert.match(pointerTargets, /command_rect layout false/);
    assert.match(pointerTargets, /command_rect layout true/);
    assert.match(pointerTargets, /gui_rect_contains_point/);
    assert.match(buttons, /command_rect layout reset/);
    assert.doesNotMatch(breakoutSource, /gui_web_stdout_|GuiWebButtonConfig/);

    assert.match(counterSource, /^#import "alloc\/gui\/button_panel"/m);
    assert.match(counterSource, /ButtonPanel 1 @increment/);
    assert.match(counterSource, /\bbutton_config\b.*"Increment".*\baction_id\b/);
    assert.match(counterSource, /\bstep\b.*\bcapture event/);
    assert.match(counterSource, /place view item.rect/);
    assert.match(counterSource, /button_config_text field::get_ref &item "config"/);
    assert.doesNotMatch(counterSource, /\bgui_web_stdout_|NEPLG2_GUI_/);
    assert.doesNotMatch(counterSource, /fn counter_present_action_rect\b/);
    assert.doesNotMatch(counterSource, /fn counter_present_button_label\b/);
    assert.match(paintSource, /let clear_config %GuiWebButtonConfig/);
    assert.match(paintSource, /gui_web_stdout_button clear_config/);

    return {
        ok: true,
        checks: [
            "Web stdout protocol exposes a typed button helper",
            "Web command examples use the shared button presentation helper",
            "Counter uses one button configuration and rectangle for rasterization and hit testing",
            "Button helper keeps Canvas and DOM details out of NEPL stdout protocol",
        ],
    };
}

if (require.main === module) {
    try {
        const result = runWebGuiExampleButtonHelperContractRegression();
        process.stdout.write(JSON.stringify(result, null, 2) + "\n");
    } catch (error) {
        console.error(error && error.stack ? error.stack : String(error));
        process.exit(1);
    }
}

module.exports = {
    runWebGuiExampleButtonHelperContractRegression,
};
