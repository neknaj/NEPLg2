// 進捗ページが参照するファイルと Markdown の見出しを生成時と配信時で照合する。
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const root = path.resolve(__dirname, "..");

function headings(source: string) {
    const ids = new Set<string>();
    const lines = new Map<number, string>();
    let fence = "";
    for (const [index, line] of source.split(/\r?\n/).entries()) {
        if (fence) {
            if (line.trim().startsWith(fence) && !line.trim().replace(/^`+|^~+/, "")) fence = "";
            continue;
        }
        fence = line.match(/^ {0,3}(`{3,}|~{3,})/)?.[1] || "";
        const title = line.match(/^ {0,3}#{1,6}\s+(.+)$/)?.[1];
        if (!title) continue;
        const base = title.trim().toLowerCase().replace(/[^\p{L}\p{N}\p{M}_ -]/gu, "").replaceAll(" ", "-");
        let id = base;
        for (let n = 1; ids.has(id); n++) id = base+"-"+n;
        ids.add(id);
        lines.set(index, id);
    }
    return { ids, lines };
}

/** コードとリンクを区別し、参照先を HTML の出力ディレクトリからの相対 URL に変換する。 */
function linkedDocuments(text: string, documentPath: string, target?: string) {
    const files: Record<string, string> = Object.create(null);
    for (const [, link] of text.matchAll(/`[^`\n]+`|\[[^\]\n]+\]\(([^)\n]+)\)/g)) {
        if (!link || /^https?:\/\//i.test(link)) continue;
        const [relative, anchor] = link.split("#", 2);
        const file = path.resolve(path.dirname(documentPath), decodeURIComponent(relative));
        if (!file.startsWith(root+path.sep) || !fs.statSync(file, { throwIfNoEntry: false })?.isFile() ||
            !fs.realpathSync(file).startsWith(root+path.sep)) {
            throw Error("参照先のファイルがない。 " + link);
        }
        const id = anchor && decodeURIComponent(anchor);
        if (id && (!file.endsWith(".md") || !headings(fs.readFileSync(file, "utf8")).ids.has(id))) {
            throw Error("参照先の見出しがない。 " + link);
        }
        if (target) {
            files[link] = path.relative(path.dirname(target), file).split(path.sep).map(encodeURIComponent).join("/") +
                (id ? "#"+encodeURIComponent(id) : "");
        }
    }
    return files;
}

/** Markdown の原文を保持し、見出しへの移動に必要なアンカーだけを付与する。 */
function documentView(source: string, name: string) {
    const { lines } = headings(source);
    const escape = (s: string) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
    const body = source.split(/\r?\n/).map((line, i) => {
        const id = lines.get(i);
        return id ? '<span id="'+id+'">'+escape(line)+'</span>' : escape(line);
    }).join("\n");
    return '<!doctype html><html lang="ja"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">' +
        '<title>'+escape(name)+'</title><style>:root{color-scheme:dark light}pre{white-space:pre-wrap;overflow-wrap:anywhere;' +
        'max-width:76em;line-height:1.65;margin:1em auto}span{font-weight:bold;scroll-margin:1em}span:target{background:#784500;color:white}</style>' +
        '<pre>'+body+'</pre></html>';
}

module.exports = { linkedDocuments, documentView };
