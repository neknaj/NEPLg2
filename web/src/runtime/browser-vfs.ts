import { indexed } from "./browser-vfs/indexed-db.js";
import { local, memory } from "./browser-vfs/storage.js";
import type { Backend, Entries } from "./browser-vfs/storage.js";

export type BrowserStorage = "memory" | "indexedDB" | "localStorage";

const messages = {
    NotFound: "指定した項目が見つからない。",
    AlreadyExists: "同名の項目が存在する。",
    NotDirectory: "ディレクトリを指定する必要がある。",
    IsDirectory: "ファイルを指定する必要がある。",
    DirectoryNotEmpty: "ディレクトリに項目が残っている。",
    InvalidPath: "保存領域内の相対パスを指定する必要がある。",
    InvalidUtf8: "文字列を UTF-8 として扱えない。",
    InvalidOperation: "この操作を適用できない。",
    LimitExceeded: "保存領域の容量を超過した。",
    PermissionDenied: "ブラウザが保存領域へのアクセスを拒否した。",
    Storage: "ブラウザの保存領域で入出力に失敗した。",
};

export class BrowserVfsError extends Error {
    readonly code: keyof typeof messages;
    readonly path: string;

    constructor(code: keyof typeof messages, path: string, cause?: unknown) {
        super(`${messages[code]} 対象は「${path}」である。`, { cause });
        this.name = "BrowserVfsError";
        this.code = code;
        this.path = path;
    }
}

function failure(error: unknown, path: string): BrowserVfsError {
    if (error instanceof BrowserVfsError) return error;
    if (error instanceof DOMException) {
        if (error.name === "QuotaExceededError") return new BrowserVfsError("LimitExceeded", path, error);
        if (error.name === "SecurityError" || error.name === "NotAllowedError") {
            return new BrowserVfsError("PermissionDenied", path, error);
        }
    }
    return new BrowserVfsError("Storage", path, error);
}

// UTF-16 の単独サロゲートは UTF-8 への変換で別名と衝突するため拒否する。
const unpaired = /[\uD800-\uDFFF]/u;
const invalid = /[\0\\:]/u;

/** alloc/fs/path と同じ相対パスを使う。内部ではルートを空文字列で表す。 */
function relative(path: string): string {
    if (path.startsWith("/") || invalid.test(path) || unpaired.test(path)) {
        throw new BrowserVfsError("InvalidPath", path);
    }
    const parts: string[] = [];
    for (const part of path.split("/")) {
        if (!part || part === ".") continue;
        if (part === "..") {
            if (!parts.pop()) throw new BrowserVfsError("InvalidPath", path);
        } else {
            parts.push(part);
        }
    }
    return parts.join("/");
}

/** 正規化で消える末尾のディレクトリ指定を元の入力から判定する。 */
function directorySpelling(path: string): boolean {
    return !path || path.endsWith("/") || path.endsWith("/.") || path.endsWith("/..");
}

// 妥当な Unicode スカラー値の順序は UTF-8 のバイト列の辞書順に一致する。
function compareNames(a: string, b: string): number {
    for (let i = 0; i < Math.min(a.length, b.length); i++) {
        const diff = a.codePointAt(i)! - b.codePointAt(i)!;
        if (diff) return diff;
    }
    return a.length - b.length;
}

const utf8 = new TextEncoder();
const text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });

/**
 * Playground の編集中のファイルと独立した保存領域を開く。
 * 永続ストレージへ接続するのは該当する保存先を明示した場合だけである。
 */
export class BrowserVfs {
    readonly #backend: Backend;
    readonly #root: string;
    #closed = false;

    private constructor(backend: Backend, root: string) {
        this.#backend = backend;
        this.#root = root;
    }

    static async open(storage: BrowserStorage, area: string): Promise<BrowserVfs> {
        if (!area || area === "." || area === ".." || area.includes("/") || invalid.test(area) || unpaired.test(area)) {
            throw new BrowserVfsError("InvalidPath", area);
        }
        const root = `neplg2:vfs:1/${area}/`;
        try {
            switch (storage) {
                case "memory": return new BrowserVfs(memory(), root);
                case "localStorage": return new BrowserVfs(local(globalThis.localStorage, root), root);
                case "indexedDB": return new BrowserVfs(await indexed(globalThis.indexedDB), root);
                default: throw new BrowserVfsError("InvalidOperation", area);
            }
        } catch (error) {
            throw failure(error, area);
        }
    }

    close(): void {
        this.#closed = true;
        this.#backend.close();
    }

    async #run<T>(
        path: string, write: boolean, action: (entries: Entries, key: string) => Promise<T>,
        target: "any" | "file" | "directory" = "any",
    ): Promise<T> {
        if (this.#closed) throw new BrowserVfsError("InvalidOperation", path);
        const key = this.#root + relative(path);
        if (target === "file" && key !== this.#root && directorySpelling(path)) {
            throw new BrowserVfsError("InvalidPath", path);
        }
        try {
            return await this.#backend.run(write, entries => action(entries, key));
        } catch (error) {
            throw failure(error, path);
        }
    }

    async #directory(entries: Entries, key: string): Promise<boolean> {
        return key === this.#root || await entries.has(key + "/");
    }

    #parent(key: string): string {
        const end = key.lastIndexOf("/");
        return end < this.#root.length ? this.#root : key.slice(0, end);
    }

    async #requireDirectory(entries: Entries, key: string): Promise<void> {
        if (await this.#directory(entries, key)) return;
        const code = await entries.has(key) ? "NotDirectory" : "NotFound";
        throw new BrowserVfsError(code, key.slice(this.#root.length));
    }

    /** 入力とは独立したバイト列を返す。空ファイルは長さ 0、欠落は NotFound である。 */
    read(path: string): Promise<Uint8Array> {
        return this.#run(path, false, async (entries, key) => {
            if (key !== this.#root) {
                const data = await entries.get(key);
                if (data !== undefined) return data;
            }
            const code = await this.#directory(entries, key) ? "IsDirectory" : "NotFound";
            throw new BrowserVfsError(code, path);
        }, "file");
    }

    async readText(path: string): Promise<string> {
        const data = await this.read(path);
        try {
            return text.decode(data);
        } catch (error) {
            throw new BrowserVfsError("InvalidUtf8", path, error);
        }
    }

    /** 最初の待機より前に入力を複製する。呼び出し元は直後に Wasm の領域を再利用できる。 */
    async write(path: string, source: Uint8Array | string): Promise<void> {
        if (typeof source === "string" && unpaired.test(source)) throw new BrowserVfsError("InvalidUtf8", path);
        const data = typeof source === "string" ? utf8.encode(source) : new Uint8Array(source);
        return this.#run(path, true, async (entries, key) => {
            if (await this.#directory(entries, key)) throw new BrowserVfsError("IsDirectory", path);
            await this.#requireDirectory(entries, this.#parent(key));
            await entries.put(key, data);
        }, "file");
    }

    exists(path: string): Promise<boolean> {
        return this.#run(path, false, async (entries, key) =>
            await this.#directory(entries, key) || await entries.has(key));
    }

    isFile(path: string): Promise<boolean> {
        return this.#run(path, false, async (entries, key) => key !== this.#root && await entries.has(key));
    }

    isDir(path: string): Promise<boolean> {
        return this.#run(path, false, (entries, key) => this.#directory(entries, key));
    }

    createDir(path: string): Promise<void> {
        return this.#run(path, true, async (entries, key) => {
            if (await this.#directory(entries, key) || await entries.has(key)) {
                throw new BrowserVfsError("AlreadyExists", path);
            }
            await this.#requireDirectory(entries, this.#parent(key));
            await entries.put(key + "/", new Uint8Array());
        });
    }

    readDir(path: string): Promise<string[]> {
        return this.#run(path, false, async (entries, key) => {
            await this.#requireDirectory(entries, key);
            const prefix = key === this.#root ? key : key + "/";
            const names: string[] = [];
            for (const item of await entries.keys(prefix)) {
                const name = item.slice(prefix.length).replace(/\/$/, "");
                if (name && !name.includes("/")) names.push(name);
            }
            return names.sort(compareNames);
        });
    }

    remove(path: string): Promise<void> { return this.#remove(path, "any"); }
    removeFile(path: string): Promise<void> { return this.#remove(path, "file"); }
    removeDir(path: string): Promise<void> { return this.#remove(path, "directory"); }

    #remove(path: string, kind: "any" | "file" | "directory"): Promise<void> {
        return this.#run(path, true, async (entries, key) => {
            if (key === this.#root) throw new BrowserVfsError("InvalidOperation", path);
            if (await entries.has(key)) {
                if (kind === "directory" || directorySpelling(path)) {
                    throw new BrowserVfsError("NotDirectory", path);
                }
                return entries.remove(key);
            }
            const prefix = key + "/";
            if (!await entries.has(prefix)) throw new BrowserVfsError("NotFound", path);
            if (kind === "file") throw new BrowserVfsError("IsDirectory", path);
            if ((await entries.keys(prefix)).some(item => item !== prefix)) {
                throw new BrowserVfsError("DirectoryNotEmpty", path);
            }
            await entries.remove(prefix);
        }, kind);
    }
}
