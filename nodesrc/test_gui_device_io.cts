// Web 版の nepl_gui が渡す画像、入力、資源をホスト境界で検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { pathToFileURL }: typeof import("node:url") = require("node:url");

function built(name: string) {
    return import(pathToFileURL(path.join(__dirname, "../web/dist_ts", name + ".js")).href);
}

async function device() {
    const { guiDeviceImports } = await built("runtime/gui-device");
    const { VFS } = await built("runtime/vfs");
    const queue = await built("gui-preview/shared-event-queue");
    const video = await built("gui-preview/video-memory-surface");
    const bytes = new Uint8Array(256);
    const input = queue.createGuiWebSharedEventBuffer().value;
    const vfs = new VFS();
    const images: [number, string, number[]][] = [];
    const host = {
        vfs,
        input,
        status: 0,
        memory(offset: number, size: number) {
            return offset < 0 || size < 0 || offset + size > bytes.length ? -2 : bytes.subarray(offset, offset + size);
        },
        present(id: number, title: string, surface: unknown) {
            if (host.status) return host.status;
            const slot = video.acquireGuiVideoMemoryReadSlot(surface);
            assert.equal(slot.kind, "ok");
            images.push([id, title, Array.from(slot.value.pixels)]);
            assert.equal(video.releaseGuiVideoMemoryReadSlot(slot.value).kind, "ok");
            return 0;
        },
        close: () => host.status,
    };
    const io = guiDeviceImports(host);
    const title = new TextEncoder().encode("画像");
    bytes.set(title);
    const open = () => io.window_open(2, 1, 0, title.length);
    return { io, host, images, bytes, vfs, open, queue, input };
}

test("complete RGBA transfers preserve byte order, recover failed slots and reject obsolete handles", async () => {
    const { io, host, images, bytes, open } = await device();
    assert.equal(io.window_open(0, 1, 0, 0), -2);
    assert.equal(io.window_open(1 << 23, 1, 0, 0), -2);
    assert.equal(io.window_open(1, 1, 15, 1), -3);
    assert.equal(io.window_open(1 << 30, 2, 0, 0), -2);
    const id = open();
    assert.ok(id > 0);
    const colors = [5, 4, 3, 2, 128, 33, 99, 255];
    bytes.set(colors, 32);
    const present = () => io.window_present(id, 2, 1, 8, 32, 8);
    assert.equal(present(), 0);
    assert.equal(io.window_present(id, 1, 2, 4, 32, 8), -2);
    assert.equal(io.window_present(id, 2, 1, 9, 32, 8), -2);
    assert.equal(io.window_present(id, 2, 1, 8, 32, 7), -2);
    assert.equal(io.window_present(id, 2, 1, 8, 249, 8), -3);
    host.status = -5;
    for (let i = 0; i < 3; i++) assert.equal(present(), -5);
    assert.equal(io.window_close(id), -5);
    host.status = 0;
    bytes.fill(0, 32, 40);
    assert.equal(present(), 0);
    assert.deepEqual(images, [[id, "画像", colors], [id, "画像", Array(8).fill(0)]]);
    assert.equal(io.window_close(id), 0);
    assert.equal(io.window_close(id), -3);
    assert.equal(present(), -3);
    assert.notEqual(open(), id);
});

test("input retains raw coordinates and display size and routes events by window", async () => {
    const { io, open, queue, input } = await device();
    const { GuiPreviewPanel } = await built("gui-preview/panel");
    const { decodeGuiWebInputEvent } = await built("gui-preview/input-bridge");
    const panel = Object.create(GuiPreviewPanel.prototype);
    panel.hostFrame = { kind: "video-memory" };
    panel.canvas = { getBoundingClientRect: () => ({ left: 5, top: 7, width: 3.5, height: 2.25 }) };
    const left = open(), right = open();
    const send = (event: unknown) => {
        const decoded = decodeGuiWebInputEvent(event);
        assert.equal(decoded.kind, "ok");
        assert.equal(queue.writeGuiWebSharedInputEvent(input, decoded.value).kind, "ok");
    };
    send({ kind: "window", windowId: right, windowKind: "close-requested", size: { width: 2, height: 1 } });
    send({
        kind: "pointer", windowId: left, pointerKind: "up", pointerId: 34, button: "primary",
        ...panel.pointerSample({ clientX: 4.5, clientY: 8.5 }),
    });
    assert.equal(io.window_wait(left, 0), 2);
    assert.deepEqual(Array.from({ length: 9 }, (_, i) => io.event_field(i + 1)),
        [3, 34, 1, -500, 1500, 3500, 2250, 2, 1]);
    assert.equal(io.window_wait(right, 0), 5);
    assert.deepEqual([io.event_field(1), io.event_field(2), io.event_field(3)], [4, 2, 1]);
    assert.equal(io.window_wait(right, 0), 0);
    assert.equal(io.event_field(1), -3);
    assert.equal(io.window_wait(left, -1), -3);
    send({ kind: "action", windowId: left, actionId: 2, point: { x: 1, y: 1 } });
    assert.equal(io.window_wait(left, 0), -3);
    assert.equal(io.window_close(right), 0);
    assert.equal(io.window_wait(right, 0), -3);
    send({ kind: "text-input", windowId: left, scalarValue: 0x1f310 });
    assert.equal(io.window_wait(left, 10), 4);
    assert.equal(io.event_field(1), 0x1f310);
});

test("only a close request may report a zero window size", async () => {
    const { io, open, queue, input } = await device();
    const { decodeGuiWebInputEvent } = await built("gui-preview/input-bridge");
    const windowId = open();
    const message = (windowKind: string, width: number, height: number) => ({
        kind: "window", windowId, windowKind, size: { width, height },
    });
    for (const [width, height] of [[0, 0], [0, 7], [9, 0]]) {
        const decoded = decodeGuiWebInputEvent(message("close-requested", width, height));
        assert.equal(decoded.kind, "ok");
        assert.equal(queue.writeGuiWebSharedInputEvent(input, decoded.value).kind, "ok");
        assert.equal(io.window_wait(windowId, 0), 5);
        assert.deepEqual([1, 2, 3].map(i => io.event_field(i)), [4, width, height]);
        for (const kind of ["resized", "focused", "unfocused"]) {
            assert.equal(decodeGuiWebInputEvent(message(kind, width, height)).kind, "err");
        }
        assert.equal(decodeGuiWebInputEvent({
            kind: "pointer", windowId, pointerKind: "up", pointerId: 1, button: "primary",
            point: { x: 0, y: 0 }, displayMilli: { width, height },
        }).kind, "err");
    }
    for (const [width, height] of [[-1, 0], [0, -1], [2 ** 32, 0], [0, 2 ** 32]]) {
        assert.equal(decodeGuiWebInputEvent(message("close-requested", width, height)).kind, "err");
    }
    assert.equal(io.window_close(windowId), 0);
});

test("VFS font reads copy exactly one binary resource and leave invalid destinations intact", async () => {
    const { io, bytes, vfs } = await device();
    const name = "fonts/書体.ttf";
    const key = new TextEncoder().encode(name);
    bytes.set(key);
    assert.equal(io.resource_len(0, key.length), -6);
    vfs.writeFile(name, Uint8Array.of(0, 255, 47));
    assert.equal(io.resource_len(0, key.length), 3);
    vfs.writeFile(name, Uint8Array.of(7, 8, 9));
    bytes.fill(33, 250);
    assert.equal(io.resource_read(0, key.length, 251, 2), -3);
    assert.equal(io.resource_read(0, key.length, 254, 3), -3);
    assert.deepEqual(Array.from(bytes.slice(250)), Array(6).fill(33));
    assert.equal(io.resource_read(0, key.length, 251, 3), 0);
    assert.deepEqual(Array.from(bytes.slice(250)), [33, 0, 255, 47, 33, 33]);
    assert.equal(io.resource_len(0, key.length), 3);
    assert.equal(io.resource_read(0, key.length, 251, 3), 0);
    assert.deepEqual(Array.from(bytes.slice(251, 254)), [7, 8, 9]);
    for (const invalid of ["../test.ttf", "/fonts/test.ttf", "fonts/../test.ttf", "test.ttf"]) {
        const key = new TextEncoder().encode(invalid);
        bytes.set(key);
        assert.equal(io.resource_len(0, key.length), -3);
    }
});

test("window_close releases one host window without closing a different terminal's window", async () => {
    const { Shell } = await built("terminal/shell");
    const bridge = await built("gui-preview/runtime-bridge");
    const video = await built("gui-preview/video-memory-host-abi");
    const closed: number[] = [];
    const presenter = {
        closeHostFrameWindow(id: number) {
            closed.push(id);
            return { kind: "ok", value: String(id) };
        },
    };
    bridge.registerGuiWebRuntimePresenter(presenter);
    const first = new Shell({}, null), second = new Shell({}, null);
    try {
        for (const shell of [first, second]) {
            shell.guiRuntimeInputActive = true;
            shell.guiRuntimeInputWindowIds.present(7, () => ({ kind: "ok" }));
        }
        const ack = video.createGuiVideoMemoryHostAckBuffer().value;
        second.closeGuiRuntimeWindow({ type: "gui_window_close", windowId: 7, ack });
        assert.equal(video.waitGuiVideoMemoryHostAck(ack, 0), 0);
        assert.equal(closed.length, 1);
        assert.notEqual(closed[0], 7);
        assert.ok(first.guiRuntimeInputWindowIds.has(7));
        assert.ok(!second.guiRuntimeInputWindowIds.has(7));
    } finally {
        first.dispose();
        second.dispose();
        bridge.clearGuiWebRuntimePresenter(presenter);
    }
    assert.equal(closed.length, 2);
    assert.equal(closed[1], 7);
});

test("pending input is bounded across all windows and the next event stays readable", async () => {
    const { io, open, queue, input } = await device();
    const { decodeGuiWebInputEvent } = await built("gui-preview/input-bridge");
    const first = open(), second = open();
    const send = (windowId: number, scalarValue: number) => {
        const decoded = decodeGuiWebInputEvent({ kind: "text-input", windowId, scalarValue });
        assert.equal(decoded.kind, "ok");
        assert.equal(queue.writeGuiWebSharedInputEvent(input, decoded.value).kind, "ok");
    };
    const limit = queue.GUI_WEB_EVENT_QUEUE_CAPACITY;
    for (let i = 0; i < limit; i++) {
        send(second, 65 + i);
        assert.equal(io.window_wait(first, 0), i + 1 < limit ? 0 : -4);
    }
    send(first, 32);
    assert.equal(io.window_wait(first, 0), -4);
    assert.equal(io.window_wait(second, 0), 4);
    assert.equal(io.event_field(1), 65);
    assert.equal(io.window_wait(first, 0), 4);
    assert.equal(io.event_field(1), 32);
    assert.equal(io.window_close(second), 0);
    assert.equal(io.window_wait(first, 0), 0);
});

test("the GUI clock returns nondecreasing i64 milliseconds without a window", async () => {
    const { io } = await device();
    const first = io.monotonic_clock_ms();
    assert.equal(typeof first, "bigint");
    assert.ok(first >= 0n);
    assert.ok(io.monotonic_clock_ms() >= first);
});
