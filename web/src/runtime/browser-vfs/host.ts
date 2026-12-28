import { BrowserVfs, BrowserVfsError } from "../browser-vfs.js";
import { status } from "./protocol.js";
import type { BrowserVfsAccess, BrowserVfsConnection, Reply, Request } from "./protocol.js";

// 保存先と権限はホストが保持する。受信した要求から別の保存領域を開かない。
async function operate(files: BrowserVfs, access: BrowserVfsAccess, message: Request): Promise<Reply> {
    if (!message || typeof message.path !== "string") return { type: "status", code: status.InvalidPath };
    try {
        if (message.type === "read") {
            const data = await files.read(message.path);
            if (data.length > 0x7fffffff) return { type: "status", code: status.LimitExceeded };
            return { type: "read", data };
        }
        if (message.type === "write" && message.data instanceof Uint8Array) {
            if (access !== "read-write") return { type: "status", code: status.PermissionDenied };
            await files.write(message.path, message.data);
            return { type: "status", code: 0 };
        }
        return { type: "status", code: status.InvalidOperation };
    } catch (error) {
        const code = error instanceof BrowserVfsError ? status[error.code] : status.Host;
        return { type: "status", code };
    }
}

/**
 * 実行ごとに専用のポートを作り、connection.port のみを Worker へ移動する。
 * close は新規の要求を拒否し、既に受理した操作の完了後に接続を閉じる。
 * BrowserVfs の所有者は呼び出し側に残る。
 */
export function grantBrowserVfs(files: BrowserVfs, access: BrowserVfsAccess) {
    if (access !== "read" && access !== "read-write") throw new TypeError("VFS の読み取り権限を指定する必要がある。");
    const { port1, port2 } = new MessageChannel();
    const connection: BrowserVfsConnection = { port: port2, access };
    let closed = false;
    let active: Promise<void> | undefined;
    function send(reply: Reply) {
        const transfer = reply.type === "read" && reply.data.buffer instanceof ArrayBuffer ? [reply.data.buffer] : [];
        port1.postMessage(reply, transfer);
    }
    port1.onmessage = ({ data }: MessageEvent<Request>) => {
        if (closed) return;
        // 同じインスタンスは一つの import の完了を待ってから次の要求に進む。
        if (active) {
            send({ type: "status", code: status.InvalidOperation });
            return;
        }
        active = operate(files, access, data).then(send).finally(() => { active = undefined; });
    };
    port1.onmessageerror = () => send({ type: "status", code: status.Host });
    return {
        connection,
        async close(): Promise<void> {
            if (closed) return;
            closed = true;
            try {
                await active;
            } finally {
                send({ type: "closed" });
                port1.close();
            }
        },
    };
}
