// オフスクリーン機器での閉鎖要求と、NEPL 側の解放を個別に検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { candidateDistDirs } = require("./util_paths.js");
const { findCompilerDistDir } = require("./compiler_loader.js");
const { loadGuiOffscreen, offscreenDoctest } = require("./gui_offscreen.js");

test("offscreen doctests send a separate close request to each window and require guest cleanup", async () => {
    const selected = findCompilerDistDir(candidateDistDirs());
    assert.ok(selected, "Run trunk build or provide NEPL_DIST");
    const connect = await loadGuiOffscreen(selected.distDir);
    const memory = new WebAssembly.Memory({ initial: 1 });
    const context = { getMemory: () => memory };
    const normal = offscreenDoctest(connect, []);
    const { nepl_gui: device } = normal.importsFactory(context);
    const left = device.window_open(7, 2, 0, 0);
    const right = device.window_open(3, 4, 0, 0);
    assert.ok(left > 0 && right > 0 && left !== right);
    assert.equal(device.window_wait(right, -1), -3);
    for (const [id, width, height] of [[right, 3, 4], [left, 7, 2]]) {
        assert.equal(device.window_wait(id, 60000), 5);
        assert.deepEqual([1, 2, 3].map(field => device.event_field(field)), [4, width, height]);
        assert.throws(() => normal.verify(), /unclosed GUI windows/);
        assert.throws(() => device.window_wait(id, 1), /after a close request/);
        assert.equal(device.window_close(id), 0);
        assert.equal(device.window_wait(id, 0), -3);
    }
    normal.verify();

    const once = offscreenDoctest(connect, ["--once"]);
    const { nepl_gui: single } = once.importsFactory(context);
    const current = single.window_open(5, 4, 0, 0);
    assert.ok(current > 0);
    assert.throws(() => single.window_wait(current, 60000), /--once/);
    assert.equal(single.window_close(current), 0);
    once.verify();
});

test("the offscreen clock advances on timeout across the i32 boundary, and queued input is immediate", async () => {
    const selected = findCompilerDistDir(candidateDistDirs());
    assert.ok(selected, "Run trunk build or provide NEPL_DIST");
    const connect = await loadGuiOffscreen(selected.distDir);
    const memory = new WebAssembly.Memory({ initial: 1 });
    const context = { getMemory: () => memory };
    const { nepl_gui: device } = connect(context, {
        wait(windowId: number, timeout: number, send: (event: unknown) => void) {
            if (timeout === 16) send({ kind: "timer", windowId, timerId: 1, tick: 1 });
        },
    });
    const id = device.window_open(3, 2, 0, 0);
    assert.ok(id > 0);
    assert.equal(device.monotonic_clock_ms(), 0n);
    assert.equal(device.window_wait(id, -1), -3);
    assert.equal(device.window_wait(id, 0x7fffffff), 0);
    assert.equal(device.window_wait(id, 1), 0);
    assert.equal(device.window_wait(id, 16), 6);
    assert.equal(device.monotonic_clock_ms(), 2147483648n);
    assert.equal(device.window_close(id), 0);
    const injected = connect(context, { now: () => 2n ** 54n });
    assert.equal(injected.nepl_gui.monotonic_clock_ms(), 2n ** 54n);
});
