import { readFileSync } from "node:fs";
import { resolve, dirname, extname, sep } from "node:path";
import type { Frontend, FunctionLoader, InputUnit } from "../../web/src/runtime/live-program.ts";
import { frontend, functionFrontend, references, signatureLoader } from "./assets.mts";
import type { ProofCheckpoint } from "./checkpoint.mts";

const decoder = new TextDecoder("utf-8", { fatal: true });
export function virtualPath(path: string) {
    const absolute = resolve(path).split(sep).join("/");
    return absolute.startsWith("/") ? absolute : "/" + absolute;
}

export type UnitFile = { path: string; compiler: string };

export function inputFiles(paths: string[], compiler?: string): UnitFile[] {
    return paths.map(name => {
        const path = resolve(name);
        if (compiler && compiler !== "selfhost" && compiler !== "rust") {
            return { path, compiler: resolve(compiler) };
        }
        if (extname(path) === ".rpn") return { path, compiler: "rpnc" };
        return { path, compiler: compiler === "selfhost" || paths.length > 1 ? "neplc" : "rust" };
    });
}

// 読み込んだ全ファイルの実体を保持する。検査中に保存された場合は通知の到着順にかかわらず結果を破棄する。
export class FileInputs {
    readonly entries: readonly UnitFile[];
    readonly sources = new Map<string, Buffer | undefined>();
    #external = new Map<string, { bytes: Buffer; frontend: Frontend }>();
    #validate: FunctionLoader | undefined;
    #frontends = new Map<string, Frontend>();
    #references = new Map<string, { source: string; paths: string[] }>();

    constructor(entries: readonly UnitFile[]) {
        this.entries = entries;
    }

    async initialize(checkpoint?: ProofCheckpoint) {
        for (const { compiler } of this.entries) {
            if (compiler === "neplc" || compiler === "rpnc" || compiler === "rust") {
                if (!this.#frontends.has(compiler)) this.#frontends.set(compiler, await frontend(compiler, checkpoint));
            } else this.#validate ??= await signatureLoader();
        }
    }

    read(): InputUnit[] {
        this.sources.clear();
        const bytes = (path: string) => {
            const known = this.sources.get(path);
            if (known) return known;
            this.sources.set(path, undefined);
            const data = readFileSync(path);
            this.sources.set(path, data);
            return data;
        };
        const read = (path: string) => {
            const data = bytes(path);
            try {
                return decoder.decode(data);
            } catch {
                throw new Error("Invalid UTF-8 in " + path);
            }
        };
        const compilerFor = (path: string) => {
            const builtin = this.#frontends.get(path);
            if (builtin) return builtin;
            const data = bytes(path);
            const previous = this.#external.get(path);
            if (previous?.bytes.equals(data)) return previous.frontend;
            const compiler = functionFrontend(new WebAssembly.Module(data), this.#validate!);
            this.#external.set(path, { bytes: data, frontend: compiler });
            return compiler;
        };
        const inputs = this.entries.map(({ path, compiler }) => {
            const source = read(path);
            const dependencies = new Map<string, string>();
            const pending = new Set(compiler === "rust" ? [path] : []);
            for (const current of pending) {
                const text = current === path ? source : read(current);
                if (current !== path) dependencies.set(virtualPath(current), text);
                let found = this.#references.get(current);
                if (found?.source !== text) {
                    found = { source: text, paths: references(text) };
                    this.#references.set(current, found);
                }
                for (const spec of found.paths) {
                    if (!spec.startsWith(".") && !spec.startsWith("/")) continue;
                    const name = extname(spec) ? spec : spec + ".nepl";
                    pending.add(resolve(dirname(current), name));
                }
            }
            return { id: virtualPath(path), source, dependencies, frontend: compilerFor(compiler) };
        });
        for (const path of this.#references.keys()) {
            if (!this.sources.has(path)) this.#references.delete(path);
        }
        return inputs;
    }

    unchanged(): boolean {
        if (!this.sources.size) return false;
        for (const [path, source] of this.sources) {
            let current: Buffer;
            try {
                current = readFileSync(path);
            } catch {
                if (source !== undefined) return false;
                continue;
            }
            if (!source?.equals(current)) return false;
        }
        return true;
    }
}
