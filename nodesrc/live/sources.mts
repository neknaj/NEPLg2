import { createHash } from "node:crypto";
import { posix } from "node:path";

// 初期コンパイラと同じ import 解析を使い、実際にコンパイルする内容をキーの計算にも使用する。
// 入力は #no_prelude を指定した同梱のフロントエンドと署名検査器に限定する。
export function compilerSources(entry: string, version: string, references: (text: string) => string[],
    read: (name: string) => string) {
    const files: Record<string, string> = {};
    const pending = new Set([entry]);
    const hash = createHash("sha256").update(version).update("\0");
    for (const path of pending) {
        const text = read(path);
        files[path] = text;
        // 長さをバイト単位で記録し、名前や内容の境界が変われば入力列も変わるようにする。
        for (const value of [path, text]) hash.update(String(Buffer.byteLength(value))).update(":").update(value);
        for (const spec of references(text)) {
            const base = spec.startsWith(".") ? posix.dirname(path) : "/stdlib";
            const file = posix.resolve(base, spec);
            pending.add(posix.extname(file) ? file : file + ".nepl");
        }
    }
    const source = files[entry];
    delete files[entry];
    return { source, files, key: hash.digest("hex") };
}
