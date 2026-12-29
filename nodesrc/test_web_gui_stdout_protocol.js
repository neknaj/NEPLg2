#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

function readRepoFile(...parts) {
    return fs.readFileSync(path.resolve(__dirname, "..", ...parts), "utf8");
}

async function loadProtocolModule() {
    const modulePath = path.resolve(__dirname, "..", "web", "dist_ts", "gui-preview", "stdout-protocol.js");
    return import(pathToFileURL(modulePath).href);
}

async function runWebGuiStdoutProtocolRegression() {
    const protocol = await loadProtocolModule();
    const parser = new protocol.GuiWebStdoutProtocolParser();

    let events = parser.pushText([
        "normal output\n",
        "NEPLG2_GUI_FRAME_BEGIN 7 64 32 NEPL stdout frame\n",
        "NEPLG2_GUI_FILL_RECT 1 2 3 4 5 6 7 255\n",
        "NEPLG2_GUI_RGBA_ROW 0 6 2 1 1 10 20 30 255 40 50 60 255\n",
        "NEPLG2_GUI_TEXT_RUN 8 9 10 center 11 12 13 255 Count 1\n",
        "NEPLG2_GUI_ACTION_RECT 18 20 30 40 9\n",
        "NEPLG2_GUI_FRAME_END\n",
        "after frame\n",
    ].join(""));
    assert.equal(events.length, 3);
    assert.equal(events[0].kind, "text");
    assert.equal(events[0].text, "normal output\n");
    assert.equal(events[1].kind, "frame");
    assert.equal(events[1].frame.windowId, 7);
    assert.equal(events[1].frame.title, "NEPL stdout frame");
    assert.equal(events[1].frame.commands.length, 3);
    assert.equal(events[1].frame.inputTargets.length, 1);
    assert.equal(events[1].frame.commands[0].kind, "fill-rect");
    assert.equal(events[1].frame.commands[1].kind, "rgba-row");
    assert.equal(events[1].frame.commands[1].pixels.length, 2);
    assert.equal(events[1].frame.commands[2].kind, "text-run");
    assert.equal(events[1].frame.commands[2].text, "Count 1");
    assert.equal(events[1].frame.commands[2].writingMode, "horizontal-tb");
    assert.equal(events[1].frame.inputTargets[0].kind, "action-rect");
    assert.equal(events[1].frame.inputTargets[0].actionId, 9);
    assert.equal(events[2].kind, "text");
    assert.equal(events[2].text, "after frame\n");

    parser.reset();
    events = parser.pushText("NEPLG2_GUI_SESSION_STATE counter:1\nNEPLG2_GUI_ANIMATE_MS 7 1 16\n");
    assert.equal(events.length, 2);
    assert.equal(events[0].kind, "session-state");
    assert.equal(events[0].state, "counter:1");
    assert.equal(events[1].kind, "animation-timer");
    assert.equal(events[1].windowId, 7);
    assert.equal(events[1].timerId, 1);
    assert.equal(events[1].intervalMs, 16);

    const begin = "NEPLG2_GUI_FRAME_BEGIN 2 1280 720 Life\n";
    const end = "NEPLG2_GUI_FRAME_END\n";
    const timer = interval => `NEPLG2_GUI_ANIMATE_MS 2 1 ${interval}\n`;
    for (const interval of [0, 120]) {
        parser.reset();
        const output = begin + end + timer(interval);
        for (let i = 0; i <= output.length; i++) {
            const parts = [...parser.pushText(output.slice(0, i)), ...parser.pushText(output.slice(i)), ...parser.flush()];
            assert.deepEqual(parts.map(part => part.kind), ["frame", "animation-timer"]);
            assert.equal(parts[0].frame.windowId, 2);
            assert.deepEqual(parts[1], { kind: "animation-timer", windowId: 2, timerId: 1, intervalMs: interval });
        }
        const invalid = parser.pushText(begin + timer(interval) + end);
        assert.deepEqual(invalid.map(part => part.error.kind), ["invalid-frame-state", "invalid-frame-state"]);
        assert.equal(invalid[0].error.expected, "NEPLG2_GUI_FRAME_END");
        assert.equal(invalid[0].error.actual, "NEPLG2_GUI_ANIMATE_MS");
    }

    parser.reset();
    events = [
        ...parser.pushText("NEPLG2_GUI_FRAME_BEGIN 2 10"),
        ...parser.pushText(" 12 Chunked\nNEPLG2_GUI_FILL_RECT 0 0 1 1 1 2 3 4\n"),
        ...parser.pushText("NEPLG2_GUI_FRAME_END\n"),
    ];
    assert.equal(events.length, 1);
    assert.equal(events[0].kind, "frame");
    assert.equal(events[0].frame.width, 10);
    assert.equal(events[0].frame.height, 12);

    parser.reset();
    events = parser.pushText("NEPLG2_GUI_FILL_RECT 0 0 1 1 1 2 3 4\n");
    assert.equal(events.length, 1);
    assert.equal(events[0].kind, "error");
    assert.equal(events[0].error.kind, "invalid-frame-state");

    parser.reset();
    events = parser.pushText("NEPLG2_GUI_FRAME_BEGIN 1 10 10 Bad\nNEPLG2_GUI_FILL_RECT 0 0 1 1 300 2 3 4\n");
    assert.equal(events.length, 1);
    assert.equal(events[0].kind, "error");
    assert.equal(events[0].error.kind, "invalid-color");
    assert.equal(events[0].error.path, "$.color.red");
    events = parser.pushText("NEPLG2_GUI_FRAME_END\n");
    assert.equal(events.length, 1);
    assert.equal(events[0].kind, "error");
    assert.equal(events[0].error.kind, "invalid-frame-state");

    parser.reset();
    events = parser.pushText("NEPLG2_GUI_FRAME_BEGIN 1 10 10 Bad\nplain text inside frame\nNEPLG2_GUI_FRAME_END\n");
    assert.equal(events.length, 2);
    assert.equal(events[0].kind, "error");
    assert.equal(events[0].error.kind, "unsupported-protocol-line");
    assert.equal(events[1].kind, "error");
    assert.equal(events[1].error.kind, "invalid-frame-state");

    parser.reset();
    events = parser.pushText("NEPLG2_GUI_FRAME_BEGIN 1 10 10 Bad\nNEPLG2_GUI_ACTION_RECT 0 0 1 1 0\n");
    assert.equal(events.length, 1);
    assert.equal(events[0].kind, "error");
    assert.equal(events[0].error.kind, "invalid-action-rect");
    assert.equal(events[0].error.path, "$.actionId");

    parser.reset();
    events = parser.pushText("NEPLG2_GUI_FRAME_BEGIN 1 10 10 Bad\nNEPLG2_GUI_RGBA_ROW 0 0 2 1 1 1 2 3 255\n");
    assert.equal(events.length, 1);
    assert.equal(events[0].kind, "error");
    assert.equal(events[0].error.kind, "invalid-rgba-row");
    assert.equal(events[0].error.path, "$.pixels");

    parser.reset();
    events = parser.pushText("NEPLG2_GUI_FRAME_BEGIN 1 10 10 Missing end\n");
    events.push(...parser.flush());
    assert.equal(events.length, 1);
    assert.equal(events[0].kind, "error");
    assert.equal(events[0].error.kind, "invalid-frame-state");

    const frame = "NEPLG2_GUI_FRAME_BEGIN 1 80 100 書字方向\n";
    const mixed = frame
        + "NEPLG2_GUI_TEXT_RUN 1 2 12 left 1 2 3 255 vertical-rl  本文 \r\n"
        + "NEPLG2_GUI_VERTICAL_TEXT_RUN 70 5 16 right 3 2 1 128  春　夏  秋 冬 \n"
        + "NEPLG2_GUI_FRAME_END\n";
    for (let i = 0; i <= mixed.length; i++) {
        parser.reset();
        const result = [...parser.pushText(mixed.slice(0, i)), ...parser.pushText(mixed.slice(i)), ...parser.flush()];
        assert.equal(result.length, 1);
        assert.equal(result[0].kind, "frame");
        const [horizontal, vertical] = result[0].frame.commands;
        assert.equal(horizontal.writingMode, "horizontal-tb");
        assert.equal(horizontal.text, "vertical-rl  本文 ");
        assert.deepEqual(vertical, {
            kind: "text-run", writingMode: "vertical-rl", text: " 春　夏  秋 冬 ",
            origin: { x: 70, y: 5 }, size: 16, align: "right",
            color: { kind: "rgba8888", red: 3, green: 2, blue: 1, alpha: 128 },
        });
    }

    for (const [command, field] of [
        ["NEPLG2_GUI_TEXT_RUN_RTL 1 2 12 left 1 2 3 255 A", "command"],
        ["NEPLG2_GUI_VERTICAL_TEXT_RUN 1 2 12 vertical-rl 1 2 3 255 A", "align"],
        ["NEPLG2_GUI_VERTICAL_TEXT_RUN 1 2 12 left 1 2 3 255", "text"],
    ]) {
        parser.reset();
        const [invalid, end] = parser.pushText(frame + command + "\nNEPLG2_GUI_FRAME_END\n");
        assert.equal(invalid.error.kind, "invalid-text-run");
        assert.equal(invalid.error.path, "$." + field);
        assert.equal(end.error.kind, "invalid-frame-state");
    }

    const verticalLines = "NEPLG2_GUI_VERTICAL_TEXT_LINES 70 5 16 right 255 255 255 255 ";
    const horizontalLines = "NEPLG2_GUI_TEXT_LINES 10 6 12 left 255 255 255 255 ";
    const inline = "NEPLG2_GUI_TEXT_RUN 10 6 12 left 255 255 255 255 ";
    const multiline = "  甲\\n乙\r\nNEPLG2_GUI_FRAME_END\n\n末尾　 \n";
    const payload = frame
        + verticalLines + "5\n" + multiline + "\n"
        + horizontalLines + "1\n先頭\r末尾\r\n"
        + inline + "\n"
        + inline + " \\n  \n"
        + "NEPLG2_GUI_FRAME_END\n";
    const bytes = new TextEncoder().encode(payload);
    for (let i = 0; i <= bytes.length; i++) {
        parser.reset();
        const decoder = new TextDecoder("utf-8", { fatal: true });
        const result = [
            ...parser.pushText(decoder.decode(bytes.subarray(0, i), { stream: true })),
            ...parser.pushText(decoder.decode(bytes.subarray(i))),
            ...parser.flush(),
        ];
        assert.equal(result.length, 1);
        assert.equal(result[0].kind, "frame");
        assert.deepEqual(result[0].frame.commands.map(c => [c.writingMode, c.text]), [
            ["vertical-rl", multiline],
            ["horizontal-tb", "先頭\r末尾\r"],
            ["horizontal-tb", ""],
            ["horizontal-tb", " \\n  "],
        ]);
    }
    for (const count of ["", "0", "-1", "1.0", "1e2", "2 added", "2147483648"]) {
        parser.reset();
        const [invalid] = parser.pushText(frame + horizontalLines + count + "\n");
        assert.equal(invalid.error.kind, "invalid-text-run");
        assert.equal(invalid.error.path, "$.lineCount");
    }
    for (const partial of ["1\n", "1\n末尾", "2\n先頭\n", "2\n先頭\nNEPLG2_GUI_FRAME_END", "2147483647\n一行\n"]) {
        parser.reset();
        assert.deepEqual(parser.pushText(frame + verticalLines + partial), []);
        const [invalid] = parser.flush();
        assert.equal(invalid.error.kind, "invalid-text-run");
        assert.equal(invalid.error.path, "$.text");
        assert.deepEqual(parser.pushText("ok\n"), [{ kind: "text", text: "ok\n" }]);
    }
    parser.reset();
    assert.deepEqual(parser.pushText(frame + verticalLines + "2\n途中\n"), []);
    parser.reset();
    const [fresh] = parser.pushText(frame + horizontalLines + "1\n\nNEPLG2_GUI_FRAME_END\n");
    assert.equal(fresh.frame.commands[0].text, "");

    const protocolSource = readRepoFile("web", "src", "gui-preview", "stdout-protocol.ts");
    const shellSource = readRepoFile("web", "src", "terminal", "shell.ts");
    const panelSource = readRepoFile("web", "src", "gui-preview", "panel.ts");
    assert.match(protocolSource, /GuiWebStdoutProtocolParser/);
    assert.match(protocolSource, /NEPLG2_GUI_FRAME_BEGIN/);
    assert.match(protocolSource, /NEPLG2_GUI_RGBA_ROW/);
    assert.match(protocolSource, /NEPLG2_GUI_ACTION_RECT/);
    assert.match(protocolSource, /NEPLG2_GUI_SESSION_STATE/);
    assert.match(protocolSource, /GuiWebStdoutProtocolErrorKind/);
    assert.match(shellSource, /GuiWebStdoutProtocolParser/);
    assert.match(shellSource, /presentGuiWebRuntimeFrame/);
    assert.match(shellSource, /configureGuiRuntimeTimer/);
    assert.match(shellSource, /clearGuiRuntimeTimers/);
    assert.match(shellSource, /message\.fd === 1/, "GUI stdout protocol must only parse stdout fd=1");
    assert.match(panelSource, /renderGuiPreviewFrameToCanvas/);
    assert.match(panelSource, /GuiPreviewDebugSink/);
    assert.match(panelSource, /waiting-for-frame/);
    assert.doesNotMatch(panelSource, /waiting for host frame/);
    assert.doesNotMatch(panelSource, /metricsEl|gui-preview-metrics|host commands/);
    assert.doesNotMatch(panelSource, /createGuiPreviewScene|summarizeGuiPreviewScene|renderGuiPreviewSceneToCanvas/);
    for (const [name, source] of [
        ["stdout-protocol.ts", protocolSource],
        ["shell.ts", shellSource],
    ]) {
        assert.doesNotMatch(source, /createGuiPreviewScene/, `${name} must not simulate NEPL GUI examples`);
        assert.doesNotMatch(source, /JSON\.parse/, `${name} must use the typed line protocol instead of raw JSON parsing`);
    }
    assert.doesNotMatch(protocolSource, /\|\s*undefined/, "stdout-protocol.ts must not expose undefined in protocol DTOs");

    return {
        ok: true,
        checks: [
            "NEPL stdout GUI protocol decodes chunked frame output into typed command frames",
            "横書きと縦書きの書字方向、本文の空白、不正な命令の拒否",
            "複数行の改行、空行、命令と同じ本文、途中で終わる入力の検出",
            "NEPL stdout GUI protocol decodes rgba row payloads as typed raster commands",
            "NEPL stdout GUI protocol decodes action hit targets without drawing simulation",
            "NEPL stdout GUI protocol decodes session state and animation timer events",
            "タイマーの設定と停止はフレームの完了後に受理し、描画中の要求は拒否する",
            "protocol errors are explicit discriminated error values",
            "Web shell presents NEPL-emitted frames without TS example simulation",
        ],
    };
}

if (require.main === module) {
    runWebGuiStdoutProtocolRegression()
        .then((result) => process.stdout.write(JSON.stringify(result, null, 2) + "\n"))
        .catch((error) => {
            console.error(error && error.stack ? error.stack : String(error));
            process.exit(1);
        });
}

module.exports = {
    runWebGuiStdoutProtocolRegression,
};
