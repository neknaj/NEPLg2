// LLVM テストの全ケースで、同じビルドのコンパイラを実行する。
const { execFile }: typeof import("node:child_process") = require("node:child_process");
const { promisify }: typeof import("node:util") = require("node:util");
const { randomUUID }: typeof import("node:crypto") = require("node:crypto");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

function cliArtifact(messages: string): string {
    for (const line of messages.split(/\r?\n/)) {
        if (!line.startsWith("{")) continue;
        const entry = JSON.parse(line);
        if (entry.reason === "compiler-artifact" && entry.target?.name === "nepl-cli"
            && entry.target.kind?.includes("bin") && typeof entry.executable === "string") {
            return entry.executable;
        }
    }
    throw new Error("Cargo did not report an executable for the nepl-cli binary");
}

async function buildCli(profile: string): Promise<string> {
    if (profile !== "debug" && profile !== "release") {
        throw new Error("NEPL_LLVM_CLI_PROFILE must be debug or release");
    }
    const args = ["build", "--quiet", "--message-format=json-render-diagnostics", "-p", "nepl-cli", "--bin", "nepl-cli"];
    if (profile === "release") args.push("--release");
    // Wasm 側の完了通知とタイマーを Cargo の終了まで保留しない。
    const result = await promisify(execFile)("cargo", args, {
        encoding: "utf8", env: { ...process.env, NO_COLOR: "true" },
        maxBuffer: 20 * 1024 * 1024, windowsHide: true,
    });
    return cliArtifact(result.stdout);
}

async function withCliCopy<T>(executable: string, run: (filename: string) => Promise<T>): Promise<T> {
    // 実行中のファイルは Windows 上で置換できない。同じディレクトリで
    // 別名に複製し、標準ライブラリの探索位置を維持する。
    const { dir, name, ext } = path.parse(executable);
    const filename = path.join(dir, `${name}-llvm-${randomUUID()}${ext}`);
    fs.copyFileSync(executable, filename, fs.constants.COPYFILE_EXCL);
    try {
        return await run(filename);
    } finally {
        fs.unlinkSync(filename);
    }
}

const compiler = { cliArtifact, buildCli, withCliCopy };
export type LlvmCli = typeof compiler;
module.exports = compiler;
