// 基盤のテストではファイルシステム上の実装を仮想ファイルシステムに重ねる。
// 新しい対象や内部モジュールを追加しても、各検査でファイル名を列挙する必要がない。
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

function compilerSources(...dependencies: string[]): Record<string, string> {
    const root = path.resolve(__dirname, "../stdlib");
    const files: Record<string, string> = {};
    function add(file: string) {
        files["/stdlib/" + file] = fs.readFileSync(path.join(root, file), "utf8");
    }
    for (const name of ["compiler/", ...dependencies]) {
        if (name.endsWith("/")) {
            for (const relative of fs.readdirSync(path.join(root, name), {recursive: true, encoding: "utf8"})) {
                if (relative.endsWith(".nepl")) add(name + relative.replaceAll("\\", "/"));
            }
        } else {
            add(name + ".nepl");
        }
    }
    return files;
}

// 逆ポーランド記法の構文は実装例に属する。共通 IR 単独の検査には追加しない。
function rpnSources(): Record<string, string> {
    const file = "examples/compiler/rpn/frontend.nepl";
    return { ["/" + file]: fs.readFileSync(path.resolve(__dirname, "..", file), "utf8") };
}

// 言語ごとの演算と字句規則は、前置式の共通処理や IR から独立に読み込む。
function mixedSources(): Record<string, string> {
    const root = "examples/compiler/mixed";
    const files: Record<string, string> = {};
    for (const name of ["frontend.nepl", "frontend/operations.nepl", "frontend/branch.nepl"]) {
        const file = root + "/" + name;
        files["/" + file] = fs.readFileSync(path.resolve(__dirname, "..", file), "utf8");
    }
    return files;
}

const sources = { compilerSources, rpnSources, mixedSources };
module.exports = sources;
export type CompilerSources = typeof sources;
