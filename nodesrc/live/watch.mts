import { createHash } from "node:crypto";
import { chmodSync, mkdirSync, realpathSync, watch, type FSWatcher } from "node:fs";
import { createServer, type Socket } from "node:net";
import { tmpdir, userInfo } from "node:os";
import { dirname, join } from "node:path";
import { EditSession } from "../../web/src/runtime/live-program.ts";
import { FileInputs, type UnitFile } from "./inputs.mts";
import { ProofCheckpoint } from "./checkpoint.mts";
import { encode, type Event } from "./protocol.mts";

// 同じ作業ディレクトリの実行側だけが接続する。TCP の待ち受けは行わない。
export function endpoint() {
    const { uid, username } = userInfo();
    const key = createHash("sha256").update(username).update("\0").update(realpathSync.native("."))
        .digest("hex").slice(0, 32);
    if (process.platform === "win32") return "\\\\.\\pipe\\nepl-jit-" + key;
    const dir = join(tmpdir(), "nepl-jit-" + uid);
    mkdirSync(dir, { recursive: true, mode: 0o700 });
    return join(dir, key + ".sock");
}

export async function watchInputs(entries: UnitFile[], verbose: boolean) {
    const checkpoint = entries.length === 1 && entries[0].compiler === "rust"
        ? ProofCheckpoint.configured(entries[0].path, verbose) : undefined;
    const input = new FileInputs(entries);
    const session = new EditSession();
    const clients = new Set<Socket>();
    const directories = new Map<string, FSWatcher>();
    let latest: Event | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let lastPublished = 0;
    let stopped = false;
    let checking = true;

    function notify(event: Event) {
        latest = event;
        if (!clients.size) return;
        const bytes = encode(event);
        for (const client of clients) {
            if (client.writableLength > 64 * 1024 * 1024) client.destroy();
            else client.write(bytes);
        }
    }

    // 一時ファイルを元の名前へ移すエディタでも検出できるよう親ディレクトリを監視する。
    function observePaths() {
        const parents = new Set([...input.sources.keys()].map(path => dirname(path)));
        for (const [path, watcher] of directories) {
            if (parents.has(path)) continue;
            watcher.close();
            directories.delete(path);
        }
        for (const path of parents) {
            if (directories.has(path)) continue;
            try {
                const watcher = watch(path, schedule);
                watcher.on("error", () => {
                    watcher.close();
                    directories.delete(path);
                });
                directories.set(path, watcher);
            } catch {
                // ファイルの削除や親ディレクトリの再作成は定期的な内容の照合でも検出する。
            }
        }
    }

    function schedule() {
        if (stopped) return;
        clearTimeout(timer);
        timer = setTimeout(() => void refresh(), 25);
    }

    async function refresh() {
        if (stopped || checking || (latest && input.unchanged())) return;
        checking = true;
        const old = session.counters;
        try {
            const units = input.read();
            observePaths();
            const result = session.update(units);
            notify({ type: "pending", revision: session.revision });
            const preparation = await result;
            if (stopped) return;
            if (!input.unchanged()) {
                // 検査の開始と完了の間に保存があった。未公開の版を次の差分の基準にしない。
                lastPublished = 0;
                schedule();
                return;
            }
            if (preparation.status === "obsolete") return;
            if (preparation.status === "failed") {
                const { revision, diagnostic } = preparation;
                notify({ type: "failed", revision, diagnostic });
                console.error(`rejected ${revision}\n${diagnostic}`);
                return;
            }
            const batch = preparation.batch;
            const published = lastPublished !== batch.base ? session.current()! : batch;
            notify({ type: "ready", batch: published });
            lastPublished = batch.revision;
            const counters = session.counters;
            console.error(`ready ${batch.revision}` + (verbose
                ? ` checked=${counters.checked - old.checked} reused=${counters.reused - old.reused} changed=${published.changes.length}` : ""));
        } catch (error) {
            const revision = session.invalidate();
            observePaths();
            const diagnostic = error instanceof Error ? error.message : String(error);
            notify({ type: "failed", revision, diagnostic });
            console.error(`rejected ${revision}\n${diagnostic}`);
        } finally {
            checking = false;
        }
    }

    const server = createServer(socket => {
        socket.on("error", () => socket.destroy());
        socket.on("close", () => clients.delete(socket));
        socket.write(encode({ type: "inputs", entries }));
        // 保存直後の実行要求では変更通知に先行して入力を確認する。
        if (!input.unchanged()) void refresh();
        if (latest?.type === "ready") {
            const batch = session.current();
            if (batch) socket.write(encode({ type: "ready", batch }));
        } else if (latest) socket.write(encode(latest));
        clients.add(socket);
    });

    const path = endpoint();
    await new Promise<void>((resolve, reject) => {
        server.once("error", reject);
        server.listen(path, () => {
            server.removeListener("error", reject);
            resolve();
        });
    });
    if (process.platform !== "win32") chmodSync(path, 0o600);
    const fallback = setInterval(() => void refresh(), 1000);
    function close() {
        if (stopped) return;
        stopped = true;
        process.off("SIGINT", close);
        process.off("SIGTERM", close);
        clearTimeout(timer);
        clearInterval(fallback);
        for (const watcher of directories.values()) watcher.close();
        for (const client of clients) client.end();
        server.close();
        // 保存直後の終了では監視通知に先行してファイルが変わっている場合がある。
        if (checkpoint && !checking && Number(process.exitCode ?? 0) === 0 &&
            latest?.type === "ready" && latest.batch.revision === session.revision && input.unchanged()) {
            checkpoint.save();
        }
    }
    process.once("SIGINT", close);
    process.once("SIGTERM", close);
    try {
        await input.initialize(checkpoint);
    } catch (error) {
        close();
        throw error;
    }
    checking = false;
    await refresh();
    return close;
}
