import { compilerSources } from "./sources.mts";
import { createHash } from "node:crypto";
import type { ProofCheckpoint } from "./checkpoint.mts";
import { createRequire } from "node:module";
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { integerFunctionLoader, type FunctionLoader } from "../../web/src/runtime/live-program.ts";
import { WasmFrontend } from "../../web/src/runtime/wasm-frontend.ts";
import type { Frontend } from "../../web/src/runtime/live-program.ts";

const require = createRequire(import.meta.url);
const { loadCompilerFromCandidates, findCompilerDistDir } = require("../compiler_loader.js");
const { candidateDistDirs } = require("../util_paths.js");
const root = resolve(import.meta.dirname, "../..");
const candidates = () => candidateDistDirs(join(root, "dist"));

// 各言語のフロントエンドの構築と NEPL の検査で初期コンパイラを共有する。
let bootstrap: Promise<any> | undefined;
function loadBootstrap() {
    return bootstrap ??= loadCompilerFromCandidates(candidates());
}

export function distDirectory(): string {
    const found = findCompilerDistDir(candidates());
    if (!found) throw new Error("Build the playground with trunk build before using the live view.");
    return found.distDir;
}

let bootstrapDigest: string | undefined;
function compilerDigest(pair: { wasmPath: string; jsPath: string }) {
    return createHash("sha256").update(readFileSync(pair.wasmPath))
        .update(readFileSync(pair.jsPath)).digest("hex");
}

export async function compilerArtifact(name: "neplc" | "rpnc" | "signature") {
    const dir = process.env.NEPL_LIVE_COMPILERS;
    if (dir) return readFileSync(join(dir, name + ".wasm"));
    const found = findCompilerDistDir(candidates());
    if (!found) throw new Error("Build the bootstrap compiler with trunk build before using nepl jit.");
    const pair = found.pair;
    const entry = "/examples/compiler/" + (name === "rpnc" ? "rpn/main" : name) + ".nepl";
    // 署名検査用のモジュールには標準ライブラリも外部のソースも含まれない。
    // 起動ごとに初期コンパイラを読み直さず、Trunk の成果物名と署名のソースを照合する。
    const version = name === "signature" ? pair.wasmFile + "/" + pair.jsFile
        : bootstrapDigest ??= compilerDigest(pair);
    const imports = name === "signature" ? () => [] : (await loadBootstrap()).api.source_imports;
    const { source, files, key } = compilerSources(entry, version, imports,
        path => readFileSync(join(root, path), "utf8"));
    const path = join(root, "target/nepl-live", key, name + ".wasm");
    if (existsSync(path)) return readFileSync(path);
    const compiler = new (await loadBootstrap()).api.CompilerSession();
    try {
        const bytes = compiler.compile_source_with_vfs_and_profile(entry, source, files, "release");
        if (!WebAssembly.validate(bytes)) throw new Error("The bootstrap compiler did not produce a valid module.");
        mkdirSync(dirname(path), { recursive: true });
        const temporary = path + "." + process.pid;
        writeFileSync(temporary, bytes);
        renameSync(temporary, path);
        return Uint8Array.from(bytes);
    } finally {
        compiler.free();
    }
}

let resolveImports: ((source: string) => string[]) | undefined;

export function references(text: string): string[] {
    if (!resolveImports) throw new Error("The compiler does not expose import resolution. Rebuild with trunk build.");
    return resolveImports(text);
}

export async function frontend(name: string, checkpoint?: ProofCheckpoint): Promise<Frontend> {
    if (name === "rust") {
        const { api, meta } = await loadBootstrap();
        const persist = checkpoint && typeof api.CompilerSession.with_proof_cache === "function";
        const session = persist ? api.CompilerSession.with_proof_cache() : new api.CompilerSession();
        resolveImports = api.source_imports;
        if (persist && typeof session.compile_source_with_vfs_and_neplproof === "function") {
            checkpoint?.bind(session, () => compilerDigest(meta));
        }
        return {
            check(input) {
                const files = Object.fromEntries(input.dependencies);
                const candidate = checkpoint?.candidate(input);
                const bytes = candidate
                    ? session.compile_source_with_vfs_and_neplproof(input.id, input.source, files, "debug", candidate)
                    : session.compile_source_with_vfs_and_profile(input.id, input.source, files, "debug");
                checkpoint?.checked(input, candidate !== undefined);
                return { ok: true, value: bytes };
            },
        };
    }
    if (name !== "neplc" && name !== "rpnc") throw new Error("Unrecognized built-in compiler.");
    const module = await WebAssembly.compile(await compilerArtifact(name));
    return functionFrontend(module, await signatureLoader());
}

let loader: Promise<FunctionLoader> | undefined;
export function signatureLoader() {
    return loader ??= compilerArtifact("signature").then(bytes => WebAssembly.compile(bytes)).then(integerFunctionLoader);
}

// 署名を確認してから版を公開する。互換性のない出力を次の差分の基準に含めない。
export function functionFrontend(module: WebAssembly.Module, validate: FunctionLoader): Frontend {
    const compiler = new WasmFrontend(module);
    return {
        async check(input) {
            const result = compiler.check(input);
            if (result.ok) await validate(Uint8Array.from(result.value));
            return result;
        },
    };
}
