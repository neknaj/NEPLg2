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

type Job = { input: Analysis; result: Promise<PreparedRun | null> };

// 準備中の計算を Run と共有する。同じファイルシステムの最後の要求だけを保持する。
const jobs = new WeakMap<object, Job>();

export function trackPreparation(
    workspace: object,
    input: Analysis,
    analysis: Promise<{ prepared?: PreparedRun }>,
) {
    if (!input.path || !input.vfsSnapshot) return;
    const result = analysis.then(message => message.prepared ?? null, () => null);
    jobs.set(workspace, { input, result });
}

function matches(input: Analysis, request: Compilation) {
    if (request.compilerMode !== 'rust' || request.attachSource
        || request.emitValues.length !== 1 || request.emitValues[0] !== 'wasm'
        || input.path !== request.entryPath || input.text !== request.source
        || input.compiler.moduleUrl !== request.compiler.moduleUrl
        || input.compiler.wasmUrl !== request.compiler.wasmUrl) return false;

    // 編集対象は未保存の内容を前段で照合する。ほかの入力については、追加と削除も検出する。
    const before = input.vfsSnapshot;
    const after = request.compileVfsData;
    return Object.keys(before).every(path => path === input.path || before[path] === after[path])
        && Object.keys(after).every(path => path === input.path || Object.hasOwn(before, path));
}

export function preparedRun(workspace: object, request: Compilation): Promise<PreparedRun | null> | null {
    const job = jobs.get(workspace);
    if (!job || !matches(job.input, request)) return null;
    return job.result;
}
