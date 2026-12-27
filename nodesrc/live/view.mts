import { createServer, type ServerResponse } from "node:http";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { compilerArtifact, distDirectory } from "./assets.mts";
import { Decoder, encode, type Event } from "./protocol.mts";
import { checkInputs, checkBatch, openProgram, type RunOptions } from "./run.mts";
import type { UnitFile } from "./inputs.mts";

// 1 画面につき 1 接続を使う。再読み込み時は再接続し、最新の検査済み関数をすべて受け取る。
async function stream(options: RunOptions, response: ServerResponse) {
    const { socket, initial } = await openProgram(options);
    if (response.destroyed) {
        socket?.destroy();
        return;
    }
    response.on("close", () => socket?.destroy());
    response.writeHead(200, { "Content-Type": "application/octet-stream" });
    let entries: UnitFile[] | undefined;
    function send(event: Event) {
        if (event.type === "inputs") {
            if (entries) throw new Error("Unexpected second input list.");
            checkInputs(event.entries, options);
            entries = event.entries;
            if (entries.some(file => file.compiler === "rust")) {
                throw new Error("The live view requires functions. Use --compiler selfhost or a .rpn file.");
            }
            event = { type: "inputs", entries: entries.map(({ path, compiler }) =>
                ({ path: basename(path), compiler: basename(compiler) })) };
        } else if (!entries) throw new Error("Missing compiler inputs.");
        else if (event.type === "ready") {
            checkBatch(event.batch, entries);
            const changes = event.batch.changes.map(change => ({ ...change, id: String(change.slot) }));
            event = { type: "ready", batch: { ...event.batch, changes } };
        }
        return response.write(encode(event));
    }
    if (initial) {
        send({ type: "inputs", entries: initial.entries });
        send({ type: "ready", batch: initial.batch });
    } else if (socket) {
        const decoder = new Decoder();
        for await (const data of socket) {
            for (const event of decoder.push(data)) {
                if (!send(event) && !response.destroyed) await once(response, "drain");
            }
        }
        decoder.end();
    }
    response.end();
}

export async function liveView(options: RunOptions) {
    const dir = join(distDirectory(), "dist_ts", "runtime");
    const root = resolve(import.meta.dirname, "../../examples/compiler/live");
    const html = readFileSync(join(root, "index.html"), "utf8")
        .replace("{{value}}", String(options.value ?? 0)).replace("{{interval}}", String(options.interval));
    const files = new Map<string, [string, string | Uint8Array]>([
        ["/", ["text/html; charset=utf-8", html]],
        ["/style.css", ["text/css; charset=utf-8", readFileSync(join(root, "style.css"))]],
        ["/signature.wasm", ["application/wasm", await compilerArtifact("signature")]],
    ]);
    for (const name of ["live-view.js", "live-program.js", "live-protocol.js"]) {
        files.set("/" + name, ["text/javascript; charset=utf-8", readFileSync(join(dir, name))]);
    }
    const server = createServer((request, response) => {
        response.setHeader("Cache-Control", "no-store");
        response.setHeader("Cross-Origin-Resource-Policy", "same-origin");
        response.setHeader("Content-Security-Policy", "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; frame-ancestors 'none'");
        if (request.method !== "GET" || request.headers.host !== authority) {
            response.writeHead(400).end();
            return;
        }
        if (request.url === "/updates") {
            void stream(options, response).catch(error => {
                if (response.destroyed) return;
                const diagnostic = error instanceof Error ? error.message : String(error);
                if (response.headersSent) response.end(encode({ type: "failed", revision: 0xffffffff, diagnostic }));
                else response.writeHead(400, { "Content-Type": "text/plain; charset=utf-8" }).end(diagnostic);
            });
            return;
        }
        const resource = files.get(request.url ?? "");
        if (!resource) response.writeHead(404).end();
        else response.writeHead(200, { "Content-Type": resource[0] }).end(resource[1]);
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    const address = server.address();
    if (!address || typeof address === "string") throw new Error("Cannot start the live view.");
    const authority = "127.0.0.1:" + address.port;
    console.log("http://" + authority + "/");
    function close() {
        server.close();
        server.closeAllConnections();
    }
    process.once("SIGINT", close);
    process.once("SIGTERM", close);
    return 0;
}
