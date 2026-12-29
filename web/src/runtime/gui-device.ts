import { guiFontResourceVfsPath, normalizeGuiFontResourcePath } from '../gui-font/font-resource-vfs.js';
import {
    GUI_WEB_EVENT_KIND_KEYBOARD, GUI_WEB_EVENT_KIND_POINTER, GUI_WEB_EVENT_KIND_TEXT_INPUT,
    GUI_WEB_EVENT_KIND_TIMER, GUI_WEB_EVENT_KIND_WINDOW, GUI_WEB_EVENT_QUEUE_CAPACITY,
    guiWebSharedKeyboardKindToRaw, guiWebSharedPointerButtonToRaw, guiWebSharedPointerKindToRaw,
    guiWebSharedWindowKindToRaw, takeGuiWebSharedInputEvent, waitGuiWebSharedInputEvent,
    type GuiWebSharedInputEventRecord,
} from '../gui-preview/shared-event-queue.js';
import {
    acquireGuiVideoMemoryReadSlot, acquireGuiVideoMemoryWriteSlot, closeGuiVideoMemorySurface,
    createGuiVideoMemorySurface, discardGuiVideoMemoryReadSlot, discardGuiVideoMemoryWriteSlot,
    publishGuiVideoMemoryWriteSlot, copyGuiVideoMemoryRegion, type GuiVideoMemorySurface,
    type GuiVideoMemoryDirtyRegion,
} from '../gui-preview/video-memory-surface.js';
import {
    GUI_VIDEO_MEMORY_HOST_STATUS_OK, GUI_VIDEO_MEMORY_HOST_STATUS_UNSUPPORTED,
    GUI_VIDEO_MEMORY_HOST_STATUS_RESOURCE_EXHAUSTED, GUI_VIDEO_MEMORY_HOST_STATUS_NO_WRITABLE_SLOT,
} from '../gui-preview/video-memory-host-abi.js';
import type { VFS } from './vfs.js';

export type GuiWindowCloseMessage = { type: 'gui_window_close'; windowId: number; ack: SharedArrayBuffer };

type Device = {
    memory: (address: number, length: number) => Uint8Array | number;
    vfs: VFS;
    input: SharedArrayBuffer | null;
    present: (id: number, title: string, surface: GuiVideoMemorySurface) => number;
    close: (id: number) => number;
};

type Output = {
    title: string;
    surface: GuiVideoMemorySurface;
    pending: GuiWebSharedInputEventRecord[];
    presented: boolean;
};

const unsupported = -1;
const invalidGeometry = -2;
const invalidCommand = -3;
const exhausted = -4;
const backendFailure = -5;
const missingCapability = -6;

function validSize(width: number, height: number) {
    return Number.isInteger(width) && Number.isInteger(height) && width > 0 && height > 0
        && width * 1000 <= 0x7fffffff && height * 1000 <= 0x7fffffff && width * height * 4 <= 0x7fffffff;
}

function status(code: number) {
    switch (code) {
        case GUI_VIDEO_MEMORY_HOST_STATUS_OK: return 0;
        case GUI_VIDEO_MEMORY_HOST_STATUS_UNSUPPORTED: return unsupported;
        case GUI_VIDEO_MEMORY_HOST_STATUS_RESOURCE_EXHAUSTED:
        case GUI_VIDEO_MEMORY_HOST_STATUS_NO_WRITABLE_SLOT: return exhausted;
        default: return backendFailure;
    }
}

// 先頭の要素は window_wait の戻り値。event_field は続く要素を 1 から参照する。
function fields(event: GuiWebSharedInputEventRecord, surface: GuiVideoMemorySurface): number[] {
    switch (event.kind) {
        case 'pointer': {
            const size = event.displayMilli;
            if (!size || size.width <= 0 || size.height <= 0) return [invalidGeometry];
            return [GUI_WEB_EVENT_KIND_POINTER, guiWebSharedPointerKindToRaw(event.pointerKind),
                event.pointerId, guiWebSharedPointerButtonToRaw(event.button), event.pointXMilli, event.pointYMilli,
                size.width, size.height, surface.width, surface.height];
        }
        case 'keyboard':
            return [GUI_WEB_EVENT_KIND_KEYBOARD, guiWebSharedKeyboardKindToRaw(event.keyboardKind),
                event.keyCode, event.modifierBits];
        case 'text-input': return [GUI_WEB_EVENT_KIND_TEXT_INPUT, event.scalarValue];
        case 'window':
            return [GUI_WEB_EVENT_KIND_WINDOW, guiWebSharedWindowKindToRaw(event.windowKind), event.width, event.height];
        case 'timer': return [GUI_WEB_EVENT_KIND_TIMER, event.timerId, event.tick];
        case 'action': return [invalidCommand];
    }
}

export function guiDeviceImports(device: Device) {
    const outputs = new Map<number, Output>();
    let nextId = 1;
    let pendingCount = 0;
    let snapshot: { path: string; bytes: Uint8Array } | undefined;
    let last: number[] = [];
    const decoder = new TextDecoder('utf-8', { fatal: true });

    function text(address: number, length: number) {
        const data = device.memory(address, length);
        if (typeof data === 'number') return invalidCommand;
        try {
            return decoder.decode(data);
        } catch {
            return invalidCommand;
        }
    }

    function resource(address: number, length: number) {
        if (length > 4096) return invalidCommand;
        const path = text(address, length);
        if (typeof path === 'number') return path;
        if (snapshot?.path === path) return snapshot.bytes;
        snapshot = undefined;
        const normalized = normalizeGuiFontResourcePath(path);
        if (!normalized.ok || !path.startsWith('fonts/') || path.includes(':') || path.includes('\0')) return invalidCommand;
        const file = guiFontResourceVfsPath(normalized.path);
        if (!device.vfs.exists(file)) return missingCapability;
        const data = device.vfs.readFile(file);
        if (typeof data === 'string' || data.byteLength === 0) return invalidCommand;
        if (data.byteLength > 64 * 1024 * 1024) return exhausted;
        try {
            snapshot = { path, bytes: new Uint8Array(data) };
            return snapshot.bytes;
        } catch {
            return exhausted;
        }
    }

    // Wasm は同期呼出し中だけ画素列を貸し出す。読み出しを完了したスロットだけが
    // 次の書き込み候補になる。寸法変更は新しい面の全面転送に成功した時点で確定する。
    function transfer(id: number, width: number, height: number, stride: number, address: number, count: number,
        x: number, y: number, columns: number, rows: number, allowResize: boolean) {
        const output = outputs.get(id);
        if (!output) return invalidCommand;
        const resize = width !== output.surface.width || height !== output.surface.height;
        if (!validSize(width, height) || stride !== width * 4 || count !== stride * height
            || !Number.isInteger(x) || !Number.isInteger(y) || !Number.isInteger(columns) || !Number.isInteger(rows)
            || x < 0 || y < 0 || columns < 0 || rows < 0 || x > width - columns || y > height - rows
            || (resize && !allowResize)) return invalidGeometry;
        if (!columns || !rows) return 0;
        const full = columns === width && rows === height;
        if (!full && (resize || !output.presented)) return invalidGeometry;
        const bytes = device.memory(address, count);
        if (typeof bytes === 'number' || bytes.length !== count) return invalidCommand;
        let surface = output.surface;
        if (resize) {
            const created = createGuiVideoMemorySurface(width, height);
            if (created.kind === 'err') return exhausted;
            surface = created.value;
        }
        const dirty: GuiVideoMemoryDirtyRegion = full ? { kind: 'full' }
            : { kind: 'rect', x, y, width: columns, height: rows };
        const result = publish(id, output.title, surface, bytes, dirty);
        if (result === 0) {
            if (resize) {
                closeGuiVideoMemorySurface(output.surface);
                output.surface = surface;
            }
            output.presented = true;
        } else if (resize) {
            closeGuiVideoMemorySurface(surface);
        }
        return result;
    }

    function publish(id: number, title: string, surface: GuiVideoMemorySurface, bytes: Uint8Array,
        dirty: GuiVideoMemoryDirtyRegion) {
        const slot = acquireGuiVideoMemoryWriteSlot(surface);
        if (slot.kind === 'err') return slot.error.kind === 'no-writable-slot' ? exhausted : backendFailure;
        copyGuiVideoMemoryRegion(slot.value.pixels, bytes, surface.strideBytes, dirty);
        if (publishGuiVideoMemoryWriteSlot(slot.value, dirty).kind === 'err') {
            discardGuiVideoMemoryWriteSlot(slot.value);
            return backendFailure;
        }
        const result = status(device.present(id, title, surface));
        if (result !== 0) {
            // 読み出し前にホストが拒否した場合も、次の転送で書き込み領域を再利用できる。
            const pending = acquireGuiVideoMemoryReadSlot(surface);
            if (pending.kind === 'ok') discardGuiVideoMemoryReadSlot(pending.value);
        }
        return result;
    }

    return {
        monotonic_clock_ms(): bigint {
            if (typeof globalThis.performance?.now !== 'function') return BigInt(unsupported);
            const stamp = Math.floor(performance.now());
            return Number.isSafeInteger(stamp) && stamp >= 0 ? BigInt(stamp) : BigInt(backendFailure);
        },
        resource_len(address: number, length: number) {
            snapshot = undefined;
            const data = resource(address, length);
            return typeof data === 'number' ? data : data.byteLength;
        },
        resource_read(address: number, length: number, destination: number, count: number) {
            const data = resource(address, length);
            if (typeof data === 'number') return data;
            if (count !== data.byteLength) return invalidCommand;
            const target = device.memory(destination, count);
            if (typeof target === 'number') return invalidCommand;
            target.set(data);
            snapshot = undefined;
            return 0;
        },
        window_open(width: number, height: number, address: number, length: number) {
            if (!validSize(width, height)) return invalidGeometry;
            if (nextId > 0x7fffffff) return exhausted;
            const title = text(address, length);
            if (typeof title === 'number') return title;
            if (title.includes('\0')) return invalidCommand;
            const created = createGuiVideoMemorySurface(width, height);
            if (created.kind === 'err') {
                return created.error.kind === 'shared-buffer-unavailable' ? unsupported : exhausted;
            }
            const id = nextId++;
            outputs.set(id, { title, surface: created.value, pending: [], presented: false });
            return id;
        },
        window_present(id: number, width: number, height: number, stride: number, address: number, count: number) {
            return transfer(id, width, height, stride, address, count, 0, 0, width, height, false);
        },
        window_transfer(id: number, width: number, height: number, stride: number, address: number, count: number,
            x: number, y: number, columns: number, rows: number) {
            return transfer(id, width, height, stride, address, count, x, y, columns, rows, true);
        },
        window_close(id: number) {
            const output = outputs.get(id);
            if (!output) return invalidCommand;
            const result = status(device.close(id));
            if (result !== 0) return result;
            pendingCount -= output.pending.length;
            outputs.delete(id);
            last = [];
            return closeGuiVideoMemorySurface(output.surface).kind === 'ok' ? 0 : backendFailure;
        },
        window_wait(id: number, timeout: number) {
            last = [];
            const output = outputs.get(id);
            if (!output || timeout < 0) return invalidCommand;
            if (!device.input) return unsupported;
            let event = output.pending.shift();
            if (event) pendingCount--;
            const deadline = performance.now() + timeout;
            let inspected = 0;
            while (!event) {
                const remaining = deadline - performance.now();
                // 即時照会で他のウィンドウへの入力が続いても、共有キューを一巡した時点で戻る。
                if (timeout === 0 ? inspected >= GUI_WEB_EVENT_QUEUE_CAPACITY : inspected > 0 && remaining <= 0) {
                    return 0;
                }
                // 他のウィンドウの入力を失わないよう、保留領域が満杯なら取り出す前に通知する。
                if (pendingCount >= GUI_WEB_EVENT_QUEUE_CAPACITY) return exhausted;
                inspected++;
                const input = remaining > 0 ? waitGuiWebSharedInputEvent(device.input, remaining)
                    : takeGuiWebSharedInputEvent(device.input);
                if (input.kind === 'empty') return 0;
                if (input.kind === 'invalid') return invalidCommand;
                if (input.event.windowId === id) {
                    event = input.event;
                } else {
                    // 他のウィンドウを指定した待機でも、既に受信した順序を保つ。
                    const other = outputs.get(input.event.windowId);
                    if (other) {
                        other.pending.push(input.event);
                        pendingCount++;
                    }
                }
            }
            last = fields(event, output.surface);
            return last[0];
        },
        event_field(index: number) {
            return index > 0 && index < last.length ? last[index] : invalidCommand;
        },
    };
}
