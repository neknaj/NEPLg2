// 進捗ページと、その根拠として生成時に選択したファイルだけをローカルに配信する。
const fs: typeof import("node:fs") = require("node:fs");
const { createHash }: typeof import("node:crypto") = require("node:crypto");
const http: typeof import("node:http") = require("node:http");
const path: typeof import("node:path") = require("node:path");
const root = path.resolve(__dirname, "..");
const { documentView } = require("./implementation_links.cts");
const page = "/tmp/implementation_progress.html";
const address = "127.0.0.1";

type LinkedFiles = {
    items: { files: Record<string, string> }[];
    benchmarks?: { files?: Record<string, string> }[];
    comparisonLink?: string;
    legacy: { unresolved: { href?: string }[] };
};

// 各タブからの再読み込み時に入力を照合し、生成に成功した版だけを公開する。
function livePage(readInputs: () => string[], generate: (inputs: string[]) => string) {
    let previous: string[] | undefined;
    let html = "";
    return (refresh = true) => {
        if (!refresh && previous) return html;
        const inputs = readInputs();
        if (!previous || inputs.length !== previous.length || inputs.some((value, i) => value !== previous![i])) {
            html = generate(inputs);
            previous = inputs;
        }
        return html;
    };
}

function linkedPaths(html: string, location: URL) {
    const text = html.match(/<script type="application\/json" id="data">([\s\S]*?)<\/script>/)?.[1];
    if (!text) return new Set<string>();
    const data: LinkedFiles = JSON.parse(text);
    const files = [data.comparisonLink, ...data.items.flatMap(item => Object.values(item.files)),
        ...(data.benchmarks ?? []).flatMap(table => Object.values(table.files ?? {})),
        ...data.legacy.unresolved.map(issue => issue.href)];
    const base = new URL(page, location.origin);
    return new Set(files.flatMap(ref => ref ? [new URL(ref, base).pathname] : []));
}

function linkedFile(paths: Set<string>, location: URL) {
    if (!paths.has(location.pathname)) return;
    const file = fs.realpathSync(path.resolve(root, "."+decodeURIComponent(location.pathname)));
    if (file.startsWith(root + path.sep)) return file;
}

function createProgressServer(readHtml: (refresh: boolean) => string = () => fs.readFileSync(path.join(root, page), "utf8")) {
    let indexed: string | undefined;
    let paths = new Set<string>();
    let published: { source: string; body: string; etag: string } | undefined;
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
            const isPage = ["/", page, "/implementation_progress.html", "/comparison"].includes(location.pathname);
            let html: string;
            try {
                html = readHtml(isPage);
            } catch (error) {
                console.error(error);
                res.writeHead(503, { "Content-Type": "text/plain; charset=utf-8" });
                return res.end("作業進捗を生成できなかった。保存した文書の形式を確認し、ページを再読み込みする。");
            }
            if (isPage) {
                // 配信版にだけ更新確認用の識別子を埋め込む。静的 HTML は単独で閲覧できる。
                if (published?.source !== html) {
                    const revision = createHash("sha256").update(html).digest("hex");
                    const body = html.replace("<!-- LIVE -->", '<meta name="progress-revision" content="'+revision+'">');
                    published = { source: html, body, etag: '"'+revision+'"' };
                }
                res.setHeader("ETag", published.etag);
                if (req.headers["if-none-match"] === published.etag) {
                    res.writeHead(304);
                    return res.end();
                }
                res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
                return res.end(req.method === "HEAD" ? undefined : published.body);
            }
            if (indexed !== html) {
                paths = linkedPaths(html, location);
                indexed = html;
            }
            const file = linkedFile(paths, location);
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

function serveProgress(readHtml: (refresh: boolean) => string) {
    const port = Number(process.env.NEPL_PROGRESS_PORT ?? "4173");
    if (!Number.isInteger(port) || port < 1 || port > 65535) throw Error("NEPL_PROGRESS_PORT は 1〜65535 の整数を指定する。");
    const endpoint = address + ":" + port;
    const server = createProgressServer(readHtml);
    server.on("error", (error: NodeJS.ErrnoException) => {
        console.error(error.code === "EADDRINUSE" ? endpoint + " は使用中である。" : error.message);
        process.exitCode = 1;
    });
    server.listen(port, address, () => console.log("http://" + endpoint + "/"));
}

module.exports = { livePage, serveProgress, createProgressServer };
