import { status } from "./protocol.js";
import type { BrowserVfsConnection, Reply, Request } from "./protocol.js";

type Entry = () => unknown;
type Suspensions = {
    Suspending?: new (fn: (...args: number[]) => Promise<number>) => object;
    promising?: (fn: Entry) => () => Promise<unknown>;
};

function unavailable(code: number) {
    const reject = () => code;
    return {
        imports: { access: reject, read: reject, copy: reject, discard: reject, write: reject },
        invoke: (entry: Entry) => entry(),
    };
}

/**
 * 一つの Wasm インスタンスに一つのポートと、一回分の読み取り結果を割り当てる。
 * JSPI で呼び出し元を中断する間、Worker と表示側のイベントループを実行できる。
 */
export function browserVfsGuest(memory: () => WebAssembly.Memory | null, connection?: BrowserVfsConnection) {
    if (!connection) return unavailable(status.PermissionDenied);
    const { Suspending, promising } = WebAssembly as Suspensions;
    if (!Suspending || !promising) return unavailable(status.Unsupported);

    const { port, access } = connection;
    const decode = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
    let closed = false;
    let pending: ((reply: Reply) => void) | undefined;
    let snapshot: Uint8Array | undefined;

    function receive(reply: Reply) {
        if (reply.type === "closed") closed = true;
        const finish = pending;
        pending = undefined;
        finish?.(reply);
    }
    port.onmessage = ({ data }: MessageEvent<Reply>) => receive(data);
    port.onmessageerror = () => receive({ type: "status", code: status.Host });

    function request(message: Request): Promise<Reply> {
        if (closed) return Promise.resolve({ type: "closed" });
        if (pending) return Promise.resolve({ type: "status", code: status.InvalidOperation });
        return new Promise(resolve => {
            pending = resolve;
            try {
                const transfer = message.type === "write" && message.data.buffer instanceof ArrayBuffer
                    ? [message.data.buffer] : [];
                port.postMessage(message, transfer);
            } catch {
                receive({ type: "status", code: status.Host });
            }
        });
    }

    // Wasm の直線メモリは呼び出しごとに再取得する。終端を越える部分範囲を切り詰めない。
    function range(address: number, count: number): Uint8Array | undefined {
        const bytes = memory()?.buffer;
        const offset = address >>> 0;
        if (!bytes || count < 0 || offset > bytes.byteLength || count > bytes.byteLength - offset) return;
        return new Uint8Array(bytes, offset, count);
    }

    function path(address: number, count: number): string | undefined {
        const data = range(address, count);
        if (!data) return;
        try { return decode.decode(data); } catch { return; }
    }

    const imports = {
        access: () => closed ? status.PermissionDenied : access === "read-write" ? 2 : 1,

        // 読み取り済みの本文を保持し、領域の確保と転送の間に別の版を読み直さない。
        read: new Suspending(async (address, count) => {
            if (snapshot) return status.InvalidOperation;
            const name = path(address, count);
            if (name === undefined) return status.InvalidPath;
            const reply = await request({ type: "read", path: name });
            if (reply.type === "closed") return status.PermissionDenied;
            if (reply.type === "status") return reply.code < 0 ? reply.code : status.Host;
            if (reply.data.length > 0) snapshot = reply.data;
            return reply.data.length;
        }),
        copy: (address: number, count: number) => {
            const data = snapshot;
            snapshot = undefined;
            const output = range(address, count);
            if (!data || !output || data.length !== count) return status.InvalidOperation;
            output.set(data);
            return 0;
        },
        discard: () => {
            snapshot = undefined;
            return 0;
        },

        // 待機前に入力範囲だけを複製して転送する。Wasm のメモリ自体は移動しない。
        write: new Suspending(async (address, count, start, size) => {
            if (access !== "read-write") return status.PermissionDenied;
            const name = path(address, count);
            if (name === undefined) return status.InvalidPath;
            const data = range(start, size);
            if (!data) return status.InvalidOperation;
            const reply = await request({ type: "write", path: name, data: data.slice() });
            if (reply.type === "closed") return status.PermissionDenied;
            return reply.type === "status" && reply.code <= 0 ? reply.code : status.Host;
        }),
    };
    return { imports, invoke: (entry: Entry) => promising(entry)() };
}
