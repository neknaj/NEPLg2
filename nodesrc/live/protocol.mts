import { magic, maxSize, type LiveEvent as Event } from "../../web/src/runtime/live-protocol.ts";
export { Decoder, type LiveEvent as Event } from "../../web/src/runtime/live-protocol.ts";

export function encode(event: Event): Buffer {
    const parts: Buffer[] = [];
    function number(value: number) {
        if (!Number.isInteger(value)) throw new Error("Expected an integer in a compiler message.");
        const field = Buffer.allocUnsafe(4);
        field.writeUInt32LE(value);
        parts.push(field);
    }
    function bytes(value: Uint8Array) {
        number(value.length);
        parts.push(Buffer.from(value.buffer, value.byteOffset, value.byteLength));
    }
    number(magic);
    number(0);
    number(event.type === "pending" ? 0 : event.type === "failed" ? 1 : event.type === "ready" ? 2 : 3);
    if (event.type === "inputs") {
        number(event.entries.length);
        for (const entry of event.entries) {
            bytes(Buffer.from(entry.path));
            bytes(Buffer.from(entry.compiler));
        }
    } else if (event.type === "ready") {
        const { revision, base, count, changes } = event.batch;
        number(revision);
        number(base);
        number(count);
        number(changes.length);
        for (const change of changes) {
            number(change.slot);
            bytes(Buffer.from(change.id));
            bytes(change.bytes);
        }
    } else {
        number(event.revision);
        if (event.type === "failed") bytes(Buffer.from(event.diagnostic));
    }
    const size = parts.reduce((n, bytes) => n + bytes.length, 0);
    if (size > maxSize) throw new Error("The compiler message exceeds 64 MiB.");
    parts[1].writeUInt32LE(size);
    return Buffer.concat(parts, size);
}
