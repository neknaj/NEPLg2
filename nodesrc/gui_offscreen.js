"use strict";

// Web 版と同じ機器に、配布物の書体、検査用の入力列、画素の受取先を接続する。
// ウィンドウの作成と解放、入力の配送、メモリの転送には Web 版の ABI を用いる。
const fs = require("node:fs/promises");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

async function loadGuiOffscreen(distDir, loading) {
    const built = name => import(pathToFileURL(path.join(distDir, "dist_ts", name + ".js")).href);
    const { guiDeviceImports } = await built("runtime/gui-device");
    const { VFS } = await built("runtime/vfs");
    const { mountBundledGuiFontResources } = await built("gui-font/font-resource-vfs");
    const { decodeGuiWebInputEvent } = await built("gui-preview/input-bridge");
    const queue = await built("gui-preview/shared-event-queue");
    const video = await built("gui-preview/video-memory-surface");
    const status = await built("gui-preview/video-memory-host-abi");

    // ディスクから取得するパスは配布物の一覧だけで決まる。Wasm は VFS の値だけを参照する。
    const vfs = new VFS();
    loading?.beforeMount?.();
    const mounted = await mountBundledGuiFontResources(vfs, {
        async fetch(url) {
            const file = path.resolve(distDir, url);
            if (path.dirname(file) !== path.resolve(distDir, "src/fonts")) {
                throw new Error("unexpected font location in GUI manifest: " + url);
            }
            const begin = loading?.fileRead ? performance.now() : 0;
            const bytes = await fs.readFile(file);
            loading?.fileRead?.(url, bytes.byteLength, performance.now() - begin);
            return new Response(bytes);
        },
    });
    if (!mounted.ok) {
        throw new Error("cannot mount GUI fonts from " + distDir + ": " + JSON.stringify(mounted.error));
    }

    // 書体だけを共有し、キューとウィンドウの寿命は一つのインスタンスに限定する。
    return function connect({ getMemory }, observer) {
        const buffer = queue.createGuiWebSharedEventBuffer();
        if (buffer.kind !== "ok") throw new Error("GUI input requires SharedArrayBuffer");
        const input = buffer.value;
        // イベントがなければ待機したミリ秒だけ進める。描画や入力に要した時間も
        // 検査する場合は、呼び出し元が now で仮想時刻を指定する。
        let elapsed = 0n;
        function send(raw) {
            const decoded = decodeGuiWebInputEvent(raw);
            if (decoded.kind !== "ok") throw new Error("invalid GUI input: " + JSON.stringify(decoded.error));
            const written = queue.writeGuiWebSharedInputEvent(input, decoded.value);
            if (written.kind !== "ok") throw new Error("GUI input queue: " + JSON.stringify(written.error));
        }

        const device = guiDeviceImports({
            vfs, input,
            memory(address, length) {
                const memory = getMemory();
                if (!memory || !Number.isInteger(address) || !Number.isInteger(length)
                    || address < 0 || length < 0 || address + length > memory.buffer.byteLength) {
                    return status.GUI_VIDEO_MEMORY_HOST_STATUS_INVALID_ARGUMENT;
                }
                return new Uint8Array(memory.buffer, address, length);
            },
            present(id, title, surface) {
                const slot = video.acquireGuiVideoMemoryReadSlot(surface);
                if (slot.kind !== "ok") return status.GUI_VIDEO_MEMORY_HOST_STATUS_BACKEND_FAILURE;
                // 画素を保存する場合、検査側はこの呼び出し中に複製する。
                try {
                    observer.present?.(id, title, slot.value.pixels, {
                        width: surface.width, height: surface.height, dirty: slot.value.dirty,
                    });
                } finally {
                    const result = video.releaseGuiVideoMemoryReadSlot(slot.value);
                    if (result.kind !== "ok") throw new Error("cannot release the GUI read slot");
                }
                return status.GUI_VIDEO_MEMORY_HOST_STATUS_OK;
            },
            close: () => status.GUI_VIDEO_MEMORY_HOST_STATUS_OK,
        });

        return {
            nepl_gui: {
                ...device,
                monotonic_clock_ms() {
                    return observer.now ? BigInt(observer.now()) : elapsed;
                },
                window_open(width, height, address, length) {
                    const id = device.window_open(width, height, address, length);
                    if (id > 0) observer.open?.(id, { width, height });
                    return id;
                },
                window_close(id) {
                    const result = device.window_close(id);
                    if (result === 0) observer.close?.(id);
                    return result;
                },
                window_wait(id, timeout) {
                    // キューを先に照会する。検査側が何も送信しない回は仮想的な時間切れとする。
                    const ready = device.window_wait(id, Math.min(timeout, 0));
                    if (ready !== 0) return ready;
                    observer.wait(id, timeout, send);
                    const event = device.window_wait(id, 0);
                    if (event === 0) elapsed += BigInt(timeout);
                    return event;
                },
            },
        };
    };
}

function closeRequest(windowId, size) {
    return { kind: "window", windowKind: "close-requested", windowId, size };
}

// 文書テストからは各ウィンドウに一度だけ閉鎖を要求する。解放は NEPL 側が行う。
function offscreenDoctest(connect, argv) {
    const windows = new Map();
    const requested = new Set();
    return {
        importsFactory(context) {
            return connect(context, {
                open(id, size) { windows.set(id, size); },
                wait(id, _timeout, send) {
                    if (argv.includes("--once")) throw new Error("--once must complete without waiting for input");
                    if (requested.has(id)) throw new Error("unexpected wait after a close request for window " + id);
                    requested.add(id);
                    send(closeRequest(id, windows.get(id)));
                },
                close(id) {
                    requested.delete(id);
                    windows.delete(id);
                },
            });
        },
        verify() {
            if (windows.size) throw new Error("unclosed GUI windows: " + Array.from(windows.keys()).join(", "));
        },
    };
}

module.exports = { loadGuiOffscreen, offscreenDoctest, closeRequest };
