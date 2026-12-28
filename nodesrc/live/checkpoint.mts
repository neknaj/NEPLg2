import { createHash, randomUUID } from "node:crypto";
import fs from "node:fs";
import { isAbsolute, join, resolve } from "node:path";
import type { InputUnit } from "../../web/src/runtime/live-program.ts";

// 1 プログラムの直近 2 世代を残す。ファイルの内容は CLI と同じ .neplproof である。
export const maxProofBytes = 8 * 1024 * 1024;
const retainedGenerations = 2;
const fileName = /^([0-9a-f]{16})-([0-9a-f]{64})-([0-9a-f]{64})\.neplproof$/;
type Generation = { path: string; number: bigint; key: string; digest: string };
type Source = Pick<InputUnit, "id" | "source" | "dependencies">;
type Session = {
    bundled_stdlib_hash(): string;
    loader_cache_stats_json?(): string;
    export_neplproof_for_source(id: string, text: string, vfs: object, profile: string): Uint8Array;
};

function hash(bytes: string | Uint8Array) {
    return createHash("sha256").update(bytes).digest("hex");
}

function inputKey(build: string, input: Source) {
    const digest = createHash("sha256");
    function field(value: string) {
        digest.update(String(Buffer.byteLength(value))).update(":").update(value);
    }
    field(build);
    field(input.id);
    field(input.source);
    for (const name of [...input.dependencies.keys()].sort()) {
        const text = input.dependencies.get(name);
        field(name);
        field(text === undefined ? "missing" : "present");
        if (text !== undefined) field(text);
    }
    return digest.digest("hex");
}

// 各監視対象の専用ディレクトリだけを調べる。書き込み途中のファイルは対象から除外する。
function generations(directory: string): Generation[] {
    const info = fs.lstatSync(directory, { throwIfNoEntry: false });
    if (!info) return [];
    if (!info.isDirectory() || (process.getuid && (info.uid !== process.getuid() || (info.mode & 0o022)))) {
        throw new Error("The proof directory must be private to the local user.");
    }
    const entries: Generation[] = [];
    const dir = fs.opendirSync(directory);
    try {
        for (let file = dir.readSync(); file; file = dir.readSync()) {
            const match = fileName.exec(file.name);
            if (!match || !file.isFile()) continue;
            entries.push({ path: join(directory, file.name), number: BigInt("0x" + match[1]),
                key: match[2], digest: match[3] });
            // 公開直後に停止した場合は、整理前の 1 世代が残る。
            if (entries.length > retainedGenerations + 1) throw new Error("Too many proof generations.");
        }
    } finally {
        dir.closeSync();
    }
    return entries.sort((a, b) => a.number > b.number ? -1 : a.number < b.number ? 1 : 0);
}

// サイズを確定してから必要な分だけ読む。途中でファイルが伸縮した場合も破棄する。
function readProof(entry: Generation) {
    const file = fs.lstatSync(entry.path, { throwIfNoEntry: false });
    if (!file?.isFile() || file.size <= 0 || file.size > maxProofBytes) return;
    const fd = fs.openSync(entry.path, fs.constants.O_RDONLY | (fs.constants.O_NOFOLLOW ?? 0));
    try {
        const opened = fs.fstatSync(fd);
        if (!opened.isFile() || opened.size !== file.size || opened.ino !== file.ino || opened.dev !== file.dev) return;
        const bytes = Buffer.allocUnsafe(file.size);
        let offset = 0;
        while (offset < bytes.length) {
            const count = fs.readSync(fd, bytes, offset, bytes.length - offset, offset);
            if (!count) return;
            offset += count;
        }
        if (fs.fstatSync(fd).size !== bytes.length || hash(bytes) !== entry.digest) return;
        return bytes;
    } finally {
        fs.closeSync(fd);
    }
}

// 検査済みの直前分は、新しいファイルの書き込み、同期、再読、公開が完了するまで変更しない。
function storeProof(directory: string, key: string, bytes: Uint8Array) {
    if (!bytes.length || bytes.length > maxProofBytes) return false;
    fs.mkdirSync(directory, { recursive: true, mode: 0o700 });
    const entries = generations(directory);
    const previous = entries.find(entry => readProof(entry) !== undefined);
    const superseded = entries.filter(entry => entry !== previous);
    if (entries.length > retainedGenerations) fs.unlinkSync(superseded.pop()!.path);
    const digest = hash(bytes);
    if (previous?.key === key && previous.digest === digest) return false;
    const generation = (entries[0]?.number ?? 0n) + 1n;
    const sequence = generation.toString(16).padStart(16, "0");
    if (sequence.length !== 16) throw new Error("Proof generation limit reached.");
    const next = join(directory, [sequence, key, digest].join("-") + ".neplproof");
    const temporary = join(directory, randomUUID() + ".part");
    const fd = fs.openSync(temporary, "wx", 0o600);
    try {
        try {
            fs.writeFileSync(fd, bytes);
            fs.fsyncSync(fd);
        } finally {
            fs.closeSync(fd);
        }
        if (!readProof({ path: temporary, number: generation, key, digest })) {
            throw new Error("The saved proof is incomplete.");
        }
        fs.renameSync(temporary, next);
    } catch (error) {
        try { fs.unlinkSync(temporary); } catch {}
        throw error;
    }
    for (const entry of superseded) {
        try {
            fs.unlinkSync(entry.path);
        } catch (error) {
            console.error("Saved the compiler checkpoint, but could not remove an older generation.", error);
        }
    }
    return true;
}

export class ProofCheckpoint {
    readonly directory: string;
    #verbose: boolean;
    #version = "";
    #session: Session | undefined;
    #attempted = false;
    #latest: Source | undefined;

    static configured(path: string, verbose: boolean, env = process.env) {
        const root = env.NEPL_PROOF_CACHE_DIR;
        if (!root || !isAbsolute(root) || /^[\\/]{2}/.test(root)
            || (process.platform === "win32" && !/^[A-Za-z]:[\\/]/.test(root))
            || env.NEPL_DISABLE_PROOF_CACHE !== undefined
            || env.NEPL_RESOURCE_PER_FUNCTION_TIMING !== undefined
            || env.NEPL_RESOURCE_OP_TIMING !== undefined) return;
        const scope = hash(process.cwd() + "\0" + resolve(path));
        return new ProofCheckpoint(join(root, "live-" + scope.slice(0, 32)), verbose);
    }

    private constructor(directory: string, verbose: boolean) {
        this.directory = directory;
        this.#verbose = verbose;
    }

    bind(session: Session, compiler: () => string) {
        try {
            const library = session.bundled_stdlib_hash();
            if (!library || typeof session.export_neplproof_for_source !== "function") return;
            this.#version = ["rust", "auto", "debug", "regular", compiler(), library].join("\0");
            this.#session = session;
        } catch (error) {
            if (this.#verbose) console.error("checkpoint disabled", error);
        }
    }

    // 最初の検査だけがディスクを参照する。以後は CompilerSession が検査結果を保持する。
    candidate(input: Source) {
        this.#latest = undefined;
        if (this.#attempted || !this.#session) return;
        this.#attempted = true;
        try {
            const key = inputKey(this.#version, input);
            for (const record of generations(this.directory)) {
                if (record.key !== key) continue;
                const bytes = readProof(record);
                if (!bytes) continue;
                if (this.#verbose) console.error("checkpoint candidate bytes=" + bytes.length);
                return bytes;
            }
        } catch (error) {
            if (this.#verbose) console.error("checkpoint unavailable", error);
        }
    }

    checked(input: Source, attempted = false) {
        if (!this.#session) return;
        this.#latest = input;
        if (!attempted || !this.#verbose || !this.#session.loader_cache_stats_json) return;
        try {
            const stats = JSON.parse(this.#session.loader_cache_stats_json());
            console.error("checkpoint accepted entries=" + stats.resource_summary_proof_artifact_last_preseed_accepted_entries);
        } catch (error) {
            console.error("checkpoint statistics unavailable", error);
        }
    }

    save() {
        const source = this.#latest;
        this.#latest = undefined;
        if (!this.#session || !source) return false;
        try {
            const bytes = this.#session.export_neplproof_for_source(
                source.id, source.source, Object.fromEntries(source.dependencies), "debug");
            if (!storeProof(this.directory, inputKey(this.#version, source), bytes)) return false;
            if (this.#verbose) console.error("checkpoint saved bytes=" + bytes.length);
            return true;
        } catch (error) {
            console.error("Could not save the compiler checkpoint.", error);
            return false;
        }
    }
}
