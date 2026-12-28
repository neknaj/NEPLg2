/** ファイルのキーは相対パスで終わり、ディレクトリだけ末尾に / を持つ。 */
export interface Entries {
    has(key: string): Promise<boolean>;
    get(key: string): Promise<Uint8Array | undefined>;
    put(key: string, data: Uint8Array): Promise<void>;
    remove(key: string): Promise<void>;
    keys(prefix: string): Promise<string[]>;
}

export interface Backend {
    run<T>(write: boolean, action: (entries: Entries) => Promise<T>): Promise<T>;
    close(): void;
}

// 親の検査と更新を一つの操作として実行する。失敗後も次の操作を受け付ける。
function ordered(entries: Entries, release?: () => void): Backend {
    let tail = Promise.resolve();
    return {
        run(_write, action) {
            const result = tail.then(() => action(entries));
            tail = result.then(() => undefined, () => undefined);
            return result;
        },
        close() { if (release) void tail.then(release); },
    };
}

/** 同名の領域を再び開いた場合も、別のビルドには変更を引き継がない。 */
export function memory(): Backend {
    const files = new Map<string, Uint8Array>();
    return ordered({
        async has(key) { return files.has(key); },
        async get(key) { return files.get(key)?.slice(); },
        async put(key, data) { files.set(key, data); },
        async remove(key) { files.delete(key); },
        async keys(prefix) { return [...files.keys()].filter(key => key.startsWith(prefix)); },
    }, () => files.clear());
}

// localStorage は文字列だけを格納する。小規模なバイト列を改行なしの Base64 へ変換する。
function encode(data: Uint8Array): string {
    let binary = "";
    for (let i = 0; i < data.length; i += 8192) {
        binary += String.fromCharCode(...data.subarray(i, i + 8192));
    }
    return btoa(binary);
}

function decode(text: string): Uint8Array {
    const binary = atob(text);
    if (btoa(binary) !== text) throw new Error("保存した Base64 の表現が不正である。");
    return Uint8Array.from(binary, c => c.charCodeAt(0));
}

/** 一つの変更につき、一つのキーだけを置換または削除する。 */
export function local(storage: Storage, area: string): Backend {
    const entries: Entries = {
        async has(key) { return storage.getItem(key) !== null; },
        async get(key) {
            const text = storage.getItem(key);
            return text === null ? undefined : decode(text);
        },
        async put(key, data) { storage.setItem(key, encode(data)); },
        async remove(key) { storage.removeItem(key); },
        async keys(prefix) {
            const result: string[] = [];
            for (let i = 0; i < storage.length; i++) {
                const key = storage.key(i);
                if (key?.startsWith(prefix)) result.push(key);
            }
            return result;
        },
    };
    // Web Locks を利用できる場合は同じ保存領域を開いた別のタブとも排他制御する。
    const locks = navigator.locks;
    if (!locks) return ordered(entries);
    return {
        async run<T>(write: boolean, action: (entries: Entries) => Promise<T>): Promise<T> {
            const mode = write ? "exclusive" : "shared";
            return locks.request(area, { mode }, () => action(entries));
        },
        close() {},
    };
}
