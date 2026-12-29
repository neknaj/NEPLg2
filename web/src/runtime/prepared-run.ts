import type { CompilerAssetUrls } from './compiler-assets.js';

export type PreparedRun = { wasm: Uint8Array; module: WebAssembly.Module };

type Analysis = {
    path: string;
    text: string;
    vfsSnapshot: Record<string, string>;
    compiler: CompilerAssetUrls;
};

type Compilation = {
    entryPath: string;
    source: string;
    compileVfsData: Record<string, string>;
    compiler: CompilerAssetUrls;
    compilerMode: string;
    emitValues: string[];
    attachSource: boolean;
};

export const preparationCancelled = Symbol('preparation cancelled');

type Job = {
    input: Analysis;
    result: Promise<PreparedRun | typeof preparationCancelled | null>;
    pending: boolean;
};
type Scheduled = { path: string; text: string; start: () => void };
type Workspace = { scheduled: Set<Scheduled>; jobs: Set<Job> };
const workspaces = new WeakMap<object, Workspace>();

// 開いているエディタごとに、直近の予約または解析結果だけを保持する。
function preparations(workspace: object): Workspace {
    let entry = workspaces.get(workspace);
    if (!entry) {
        entry = { scheduled: new Set(), jobs: new Set() };
        workspaces.set(workspace, entry);
    }
    return entry;
}

/** Run が編集後の待ち時間内に届いた場合も、同じ解析を一度だけ開始する。 */
export function schedulePreparation(workspace: object, path: string, text: string, start: () => void) {
    const { scheduled } = preparations(workspace);
    const task = { path, text, start };
    scheduled.add(task);
    return () => scheduled.delete(task);
}

export function trackPreparation(
    workspace: object,
    input: Analysis,
    analysis: Promise<{ prepared?: PreparedRun }>,
) {
    if (!input.path || !input.vfsSnapshot) return;
    const { jobs } = preparations(workspace);
    // Worker に送信した時点の入力を保持する。呼び出し側が同じオブジェクトを編集しても追従しない。
    const job: Job = {
        input: { ...input, compiler: { ...input.compiler }, vfsSnapshot: { ...input.vfsSnapshot } },
        pending: true,
        result: analysis.then(message => {
            job.pending = false;
            // 同じ文書を開く別ペインの有効な結果を、準備できなかった要求で隠さない。
            if (!message.prepared) jobs.delete(job);
            return message.prepared ?? null;
        }, error => {
            job.pending = false;
            jobs.delete(job);
            // 文書を切り替えた後に、古い入力で通常のコンパイルを開始しない。
            return error?.name === 'AbortError' ? preparationCancelled : null;
        }),
    };
    jobs.add(job);
    return () => jobs.delete(job);
}

function matches(input: Analysis, request: Compilation) {
    if (input.path !== request.entryPath || input.text !== request.source
        || input.compiler.moduleUrl !== request.compiler.moduleUrl
        || input.compiler.wasmUrl !== request.compiler.wasmUrl) return false;

    // 編集対象の未保存の本文を含め、VFS の追加、変更、削除を検出する。列挙順は比較しない。
    const before = input.vfsSnapshot;
    const after = request.compileVfsData;
    const paths = Object.keys(before);
    return paths.length === Object.keys(after).length
        && paths.every(path => Object.hasOwn(after, path) && before[path] === after[path]);
}

export function preparedRun(workspace: object, request: Compilation, onPending?: () => void): Job['result'] | null {
    if (request.compilerMode !== 'rust' || request.attachSource
        || request.emitValues.length !== 1 || request.emitValues[0] !== 'wasm') return null;
    const entry = workspaces.get(workspace);
    if (!entry) return null;
    const matchingJob = () => {
        let pending: Job | null = null;
        for (const job of entry.jobs) {
            if (!matches(job.input, request)) continue;
            if (!job.pending) return job;
            pending ??= job;
        }
        return pending;
    };
    let job = matchingJob();
    if (!job) {
        for (const task of entry.scheduled) {
            if (task.path !== request.entryPath || task.text !== request.source) continue;
            task.start();
            job = matchingJob();
            break;
        }
    }
    if (!job) return null;
    if (job.pending) onPending?.();
    return job.result;
}
