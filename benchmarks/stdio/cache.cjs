// 実行せずに V8 のコードキャッシュを保存する。再利用時には元のソースも必要である。
const fs = require("node:fs");
const vm = require("node:vm");
const [src, out, mode] = process.argv.slice(2);
const code = fs.readFileSync(src, "utf8");
if (mode === "run") {
    const script = new vm.Script(code, { filename: src, cachedData: fs.readFileSync(out) });
    if (script.cachedDataRejected) throw Error("V8 rejected the code cache");
    script.runInThisContext();
} else {
    const script = new vm.Script(code, { filename: src });
    fs.writeFileSync(out, script.createCachedData());
}
