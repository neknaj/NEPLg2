// ブラウザと型検査で同じバージョンの xterm.js を参照する。実行時の CDN 接続は不要である。
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

const target = path.join(__dirname, "dist_ts", "xterm");
fs.mkdirSync(target, { recursive: true });
for (const name of ["xterm", "addon-fit", "addon-unicode-graphemes"]) {
    const root = path.join(__dirname, "node_modules", "@xterm", name);
    const source = path.join(root, "lib", name + ".mjs");
    fs.copyFileSync(source, path.join(target, name + ".mjs"));
    fs.copyFileSync(path.join(root, "LICENSE"), path.join(target, name + ".LICENSE.txt"));
    if (name === "xterm") {
        fs.copyFileSync(path.join(root, "css", "xterm.css"), path.join(target, "xterm.css"));
    }
}
