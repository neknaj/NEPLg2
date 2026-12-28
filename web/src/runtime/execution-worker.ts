import type { VFS } from './vfs.js';

type Files = Record<string, string | Uint8Array>;
export type ExecutionFiles = Record<string, string | Uint8Array | null>;
export type PrepareFiles = { type: 'prepare-files'; files: Record<string, string> };

type Pending = { worker: Worker; files: Record<string, string> };
const slots = new WeakMap<VFS, ExecutionWorkers>();

/** 同じ VFS を使う端末で、未使用の実行用 Worker を最大一つ保持する。 */
export class ExecutionWorkers {
    private clients = 0;
    private pending: Pending | null = null;

    private readonly vfs: VFS;

    private constructor(vfs: VFS) {
        this.vfs = vfs;
    }

    static attach(vfs: VFS): ExecutionWorkers {
        const slot = slots.get(vfs) ?? new ExecutionWorkers(vfs);
        slots.set(vfs, slot);
        slot.clients++;
        return slot;
    }

    detach() {
        if (--this.clients !== 0) return;
        this.pending?.worker.terminate();
        this.pending = null;
        slots.delete(this.vfs);
    }

    /** 起動時に読み取り専用のテキストを送る。利用者のコード、端末入力、書き込み権限は渡さない。 */
    prepare(create: () => Worker) {
        if (!this.clients || this.pending) return;
        let worker: Worker | undefined;
        try {
            worker = create();
            const files: Record<string, string> = Object.create(null);
            for (const [path, value] of this.vfs.getAllFiles()) {
                if (typeof value === 'string' && this.vfs.isReadOnly(path)) files[path] = value;
            }
            const pending = { worker, files };
            worker.onerror = () => {
                if (this.pending !== pending) return;
                this.pending = null;
                pending.worker.terminate();
            };
            worker.postMessage({ type: 'prepare-files', files } satisfies PrepareFiles);
            this.pending = pending;
        } catch {
            // 事前の起動に失敗した場合、実行要求時に通常の経路で起動し、失敗を端末へ通知する。
            worker?.terminate();
        }
    }

    /** 最新のファイル一覧を基準とする。変更、削除、バイナリへの置換を取りこぼさない。 */
    take(files: Files): { worker: Worker; files: ExecutionFiles } | null {
        const pending = this.pending;
        if (!pending) return null;
        this.pending = null;
        pending.worker.onerror = null;
        const current: ExecutionFiles = Object.create(null);
        for (const [path, value] of Object.entries(files)) {
            current[path] = typeof value === 'string' && pending.files[path] === value ? null : value;
        }
        return { worker: pending.worker, files: current };
    }
}

/** 受信した一覧に存在するファイルだけを、実行時の順序で復元する。 */
export function executionFiles(files: ExecutionFiles, prepared?: Record<string, string>): Files {
    const result: Files = Object.create(null);
    for (const [path, value] of Object.entries(files)) {
        if (value !== null) {
            result[path] = value;
        } else if (prepared && Object.hasOwn(prepared, path)) {
            result[path] = prepared[path];
        } else {
            throw new Error(`The runtime did not receive the prepared file ${path}.`);
        }
    }
    return result;
}
