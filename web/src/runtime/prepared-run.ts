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

// 編集中の検査結果を Wasm のビルドと実行で共有する。ファイルシステムごとに最後の要求を保持する。
const jobs = new WeakMap<object, Job>();

export function trackPreparation(
    workspace: object,
    input: Analysis,
    analysis: Promise<{ prepared?: PreparedRun }>,
) {
    if (!input.path || !input.vfsSnapshot) return;
    const result = analysis.then(message => message.prepared ?? null, () => null);
    // Worker に送信した時点の入力を保持する。呼び出し側が同じオブジェクトを編集しても追従しない。
    jobs.set(workspace, {
        input: { ...input, compiler: { ...input.compiler }, vfsSnapshot: { ...input.vfsSnapshot } },
        result,
    });
}

function matches(input: Analysis, request: Compilation) {
    if (request.compilerMode !== 'rust' || request.attachSource
        || request.emitValues.length !== 1 || request.emitValues[0] !== 'wasm'
        || input.path !== request.entryPath || input.text !== request.source
        || input.compiler.moduleUrl !== request.compiler.moduleUrl
        || input.compiler.wasmUrl !== request.compiler.wasmUrl) return false;

    // 編集対象の未保存の本文を含め、VFS の追加、変更、削除を検出する。列挙順は比較しない。
    const before = input.vfsSnapshot;
    const after = request.compileVfsData;
    const paths = Object.keys(before);
    return paths.length === Object.keys(after).length
        && paths.every(path => Object.hasOwn(after, path) && before[path] === after[path]);
}

export function preparedRun(workspace: object, request: Compilation): Promise<PreparedRun | null> | null {
    const job = jobs.get(workspace);
    if (!job || !matches(job.input, request)) return null;
    return job.result;
}
