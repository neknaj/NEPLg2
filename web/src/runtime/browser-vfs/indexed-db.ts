import type { Backend, Entries } from "./storage.js";

const databaseName = "neplg2-vfs";
const files = "entries";

function open(factory: IDBFactory): Promise<IDBDatabase> {
    return new Promise((resolve, reject) => {
        const request = factory.open(databaseName, 1);
        let blocked = false;
        request.onupgradeneeded = () => request.result.createObjectStore(files);
        request.onblocked = () => {
            blocked = true;
            reject(new Error("ほかの接続が IndexedDB の更新を保留している。"));
        };
        request.onerror = () => reject(request.error);
        request.onsuccess = () => {
            const db = request.result;
            if (blocked) {
                db.close();
                return;
            }
            db.onversionchange = () => db.close();
            resolve(db);
        };
    });
}

function request<T>(source: IDBRequest<T>): Promise<T> {
    return new Promise((resolve, reject) => {
        source.onsuccess = () => resolve(source.result);
        source.onerror = () => reject(source.error);
    });
}

function entries(table: IDBObjectStore): Entries {
    return {
        async has(key) { return await request(table.getKey(key)) !== undefined; },
        async get(key) {
            const data: unknown = await request(table.get(key));
            if (data === undefined || data instanceof Uint8Array) return data;
            throw new Error("保存したファイルの値がバイト列と一致しない。");
        },
        async put(key, data) { await request(table.put(data, key)); },
        async remove(key) { await request(table.delete(key)); },
        async keys(prefix) {
            // 末尾の / の次の文字は 0 である。この半開区間は同じ接頭辞のキーだけを含む。
            const next = prefix.slice(0, -1) + "0";
            const range = IDBKeyRange.bound(prefix, next, false, true);
            const keys = await request(table.getAllKeys(range));
            return keys.filter((key): key is string => typeof key === "string");
        },
    };
}

/**
 * 親の確認と書き込みには同じトランザクションを使う。
 * action 内の待機はこのトランザクションに属する要求に限る。
 * 最後の要求が成功してもコミット中に中止され得るため、完了イベントまで待つ。
 */
export async function indexed(factory: IDBFactory): Promise<Backend> {
    const db = await open(factory);
    return {
        async run<T>(write: boolean, action: (entries: Entries) => Promise<T>): Promise<T> {
            const tx = db.transaction(files, write ? "readwrite" : "readonly");
            const finished = new Promise<boolean>(resolve => {
                tx.oncomplete = () => resolve(true);
                tx.onabort = () => resolve(false);
            });
            let result: T;
            try {
                result = await action(entries(tx.objectStore(files)));
            } catch (error) {
                try { tx.abort(); } catch { /* 既に中止された要求の原因を保持する。 */ }
                await finished;
                throw error;
            }
            if (!await finished) throw tx.error ?? new DOMException("保存を中止した。", "AbortError");
            return result;
        },
        close() { db.close(); },
    };
}
