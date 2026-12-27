import type { CheckedBatch, ChangedUnit } from "./live-program.js";

// 監視プロセスから実行プロセスへ渡す版付きバイト列。文字列の長さと整数はリトルエンディアンの u32。
export type LiveEvent =
    | { type: "inputs"; entries: { path: string; compiler: string }[] }
    | { type: "pending"; revision: number }
    | { type: "failed"; revision: number; diagnostic: string }
    | { type: "ready"; batch: CheckedBatch };

export const magic = 0x014a504e; // NPJ と形式の版
export const maxSize = 64 * 1024 * 1024;
const utf8 = new TextDecoder("utf-8", { fatal: true });

function decode(message: Uint8Array): LiveEvent {
    const view = new DataView(message.buffer, message.byteOffset, message.byteLength);
    let offset = 8;
    function number() {
        const value = view.getUint32(offset, true);
        offset += 4;
        return value;
    }
    function bytes() {
        const length = number();
        if (length > message.length - offset) throw new Error("Incomplete compiler message.");
        const value = message.subarray(offset, offset + length);
        offset += length;
        return value;
    }
    const tag = number();
    const revision = number();
    if (revision === 0) throw new Error("Missing revision.");
    let event: LiveEvent;
    if (tag === 0) event = { type: "pending", revision };
    else if (tag === 1) event = { type: "failed", revision, diagnostic: utf8.decode(bytes()) };
    else if (tag === 2) {
        const base = number(), count = number(), n = number();
        const changes: ChangedUnit[] = [];
        if (base >= revision || count === 0 || n > count || n > (message.length - offset) / 12) {
            throw new Error("Invalid compiler message header.");
        }
        for (let i = 0; i < n; ++i) {
            const slot = number();
            const id = utf8.decode(bytes());
            changes.push({ slot, id, bytes: Uint8Array.from(bytes()) });
        }
        event = { type: "ready", batch: { revision, base, count, changes } };
    } else if (tag === 3) {
        const count = revision;
        if (count > (message.length - offset) / 8) throw new Error("Invalid number of compiler inputs.");
        const entries = Array.from({ length: count }, () => ({
            path: utf8.decode(bytes()), compiler: utf8.decode(bytes()),
        }));
        event = { type: "inputs", entries };
    } else throw new Error("Unknown compiler message type.");
    if (offset !== message.length) throw new Error("Unexpected trailing bytes in a compiler message.");
    return event;
}

// 一つの通知が分割される場合も、複数の通知がまとめて届く場合も扱う。
export class Decoder {
    #frame = new Uint8Array(8);
    #used = 0;

    *push(data: Uint8Array): Generator<LiveEvent> {
        let offset = 0;
        while (offset < data.length) {
            const n = Math.min(this.#frame.length - this.#used, data.length - offset);
            this.#frame.set(data.subarray(offset, offset + n), this.#used);
            this.#used += n;
            offset += n;
            if (this.#used < this.#frame.length) continue;
            if (this.#frame.length === 8) {
                const header = new DataView(this.#frame.buffer);
                const size = header.getUint32(4, true);
                if (header.getUint32(0, true) !== magic || size < 16 || size > maxSize) {
                    throw new Error("Unsupported compiler protocol or message length.");
                }
                const frame = new Uint8Array(size);
                frame.set(this.#frame);
                this.#frame = frame;
            } else {
                const event = decode(this.#frame);
                this.#frame = new Uint8Array(8);
                this.#used = 0;
                yield event;
            }
        }
    }

    end() {
        if (this.#used !== 0) throw new Error("Incomplete compiler message.");
    }
}
