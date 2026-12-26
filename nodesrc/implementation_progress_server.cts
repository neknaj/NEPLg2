// 進捗ページと、その根拠として生成時に選択したファイルだけをローカルに配信する。
const fs: typeof import("node:fs") = require("node:fs");
const http: typeof import("node:http") = require("node:http");
const path: typeof import("node:path") = require("node:path");
const root = path.resolve(__dirname, "..");
const { documentView } = require("./implementation_links.cts");
const page = "/tmp/implementation_progress.html";
const address = "127.0.0.1";

type LinkedFiles = {
    items: { files: Record<string, string> }[];
    legacy: { unresolved: { href?: string }[] };
};

function linkedFile(html: string, location: URL) {
    const text = html.match(/<script type="application\/json" id="data">([\s\S]*?)<\/script>/)?.[1];
    if (!text) return;
    const data: LinkedFiles = JSON.parse(text);
    const files = [...data.items.flatMap(item => Object.values(item.files)),
        ...data.legacy.unresolved.map(issue => issue.href)];
    const base = new URL(page, location.origin);
    const href = files.find(ref => ref && new URL(ref, base).pathname === location.pathname);
    if (!href) return;
    const file = fs.realpathSync(path.resolve(root, "."+decodeURIComponent(location.pathname)));
    if (file.startsWith(root + path.sep)) return file;
}

function createProgressServer(readHtml = () => fs.readFileSync(path.join(root, page), "utf8")) {
    const server = http.createServer((req, res) => {
        const fail = (status: number) => { res.writeHead(status); res.end(); };
        if (req.method !== "GET" && req.method !== "HEAD") return fail(405);
        const socket = server.address();
        if (!socket || typeof socket === "string") return fail(503);
        const local = address + ":" + socket.port;
        if (req.headers.host !== local && req.headers.host !== "localhost:" + socket.port) return fail(400);
        res.setHeader("Cache-Control", "no-store");
        res.setHeader("X-Content-Type-Options", "nosniff");
        try {
            const location = new URL(req.url || "/", "http://" + local);
            if (location.origin !== "http://" + local) return fail(400);
            const html = readHtml();
            if (["/", page, "/implementation_progress.html"].includes(location.pathname)) {
                res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
                return res.end(html);
            }
            const file = linkedFile(html, location);
            if (!file) return fail(404);
            const body = fs.readFileSync(file);
            if (file.endsWith(".md")) {
                res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
                res.end(documentView(body.toString("utf8"), path.basename(file)));
            } else {
                res.writeHead(200, { "Content-Type": "text/plain; charset=utf-8" });
                res.end(body);
            }
        } catch {
            fail(404);
        }
    });
    return server;
}

function serveProgress() {
    const server = createProgressServer();
    server.on("error", (error: NodeJS.ErrnoException) => {
        console.error(error.code === "EADDRINUSE" ? "127.0.0.1 のポート 4173 は使用中である。" : error.message);
        process.exitCode = 1;
    });
    server.listen(4173, address, () => console.log("http://127.0.0.1:4173/"));
}

module.exports = { serveProgress, createProgressServer };
