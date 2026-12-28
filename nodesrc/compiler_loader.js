// nodesrc/compiler_loader.js
// 目的: Trunk が出力した nepl-web-*.js と *_bg.wasm を探して Node から初期化し、コンパイラ API を返す。
//
// 注意:
// - nepl-web-*.js は wasm-bindgen 生成物（ESM）なので、CommonJS からは dynamic import() で読み込む。

const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

function listFiles(dir) {
    try {
        return fs.readdirSync(dir);
    } catch {
        return [];
    }
}

function pickCompilerPair(distDir) {
    const files = listFiles(distDir);

    const jsCandidates = files.filter(f => /^nepl-web-.*\.js$/.test(f));
    const wasmCandidates = files.filter(f => /^nepl-web-.*_bg\.wasm$/.test(f));

    if (jsCandidates.length === 0 || wasmCandidates.length === 0) {
        return null;
    }

    const pairs = [];
    // 同じプレフィックス（hash 部分）で組にする
    // 例: nepl-web-xxxxx.js と nepl-web-xxxxx_bg.wasm
    for (const js of jsCandidates) {
        const m = js.match(/^(nepl-web-.*)\.js$/);
        if (!m) continue;
        const prefix = m[1];
        const want = prefix + '_bg.wasm';
        if (wasmCandidates.includes(want)) {
            const jsPath = path.join(distDir, js);
            const wasmPath = path.join(distDir, want);
            let mtime = 0;
            try {
                const jsMtime = fs.statSync(jsPath).mtimeMs;
                const wasmMtime = fs.statSync(wasmPath).mtimeMs;
                mtime = Math.max(jsMtime, wasmMtime);
            } catch {}
            pairs.push({
                mtime,
                jsPath: path.join(distDir, js),
                wasmPath: path.join(distDir, want),
                jsFile: js,
                wasmFile: want,
            });
        }
    }

    if (pairs.length > 0) {
        pairs.sort((a, b) => b.mtime - a.mtime);
        return pairs[0];
    }

    // 異なるビルドの JS と Wasm を組み合わせると API の対応が保証されない。
    return null;
}

function findCompilerDistDir(candidateDirs) {
    let best = null;
    for (const d of candidateDirs) {
        const pair = pickCompilerPair(d);
        if (!pair) continue;
        if (!best || pair.mtime > best.pair.mtime) {
            best = { distDir: d, pair };
        }
    }
    return best;
}

// wasm-bindgen の ESM はインスタンスを保持する。トラップ後は同じモジュールを再利用しない。
const compilerGenerations = new Map();
const trappedCompilers = new WeakSet();

function compilerIsInvalid(api) {
    return trappedCompilers.has(api);
}

function invalidateCompiler(api) {
    trappedCompilers.add(api);
}

function isCompilerTrap(error) {
    return error instanceof WebAssembly.RuntimeError || error instanceof RangeError;
}

// トラップで中断した Wasm には、Rust 側の借用が残る場合がある。
// 失敗したインスタンスへの再入を防ぎ、最初の例外をサブテストの外でも確認できるようにする。
function compilerSessionScope(api) {
    let failure;
    function assertActive() {
        if (failure) throw failure;
        if (compilerIsInvalid(api)) throw new Error('コンパイラのインスタンスを再取得する必要がある。');
    }
    function invoke(operation) {
        assertActive();
        try {
            return operation();
        } catch (error) {
            if (isCompilerTrap(error)) {
                failure = error;
                invalidateCompiler(api);
            }
            throw error;
        }
    }
    const session = invoke(() => new api.CompilerSession());
    function free() {
        if (!compilerIsInvalid(api)) invoke(() => session.free());
    }
    return { session, invoke, assertActive, free };
}

async function loadCompilerFromDist(distDir) {
    const pair = pickCompilerPair(distDir);
    if (!pair) {
        throw new Error(`nepl-web-*.js / *_bg.wasm not found in dist: ${distDir}`);
    }

    const wasmBytes = fs.readFileSync(pair.wasmPath);
    const modUrl = pathToFileURL(pair.jsPath).href;

    let generation = compilerGenerations.get(modUrl) || 0;
    let nepl = await import(generation ? `${modUrl}?instance=${generation}` : modUrl);
    if (trappedCompilers.has(nepl)) {
        generation++;
        compilerGenerations.set(modUrl, generation);
        nepl = await import(`${modUrl}?instance=${generation}`);
    }

    // wasm-bindgen init (object 形式)
    if (typeof nepl.initSync !== 'function') {
        throw new Error(`initSync not found in ${pair.jsFile}`);
    }
    nepl.initSync({ module: wasmBytes });

    return {
        api: nepl,
        meta: {
            distDir,
            jsPath: pair.jsPath,
            wasmPath: pair.wasmPath,
            artifactMtimeMs: pair.mtime,
            jsFile: pair.jsFile,
            wasmFile: pair.wasmFile,
        },
    };
}

async function loadCompilerFromCandidates(candidateDirs) {
    const found = findCompilerDistDir(candidateDirs);
    if (!found) {
        const listed = candidateDirs.map(d => `- ${d}`).join('\n');
        throw new Error(
            'nepl-web compiler artifacts were not found in candidate directories.\n'
            + `searched:\n${listed}`
        );
    }
    return loadCompilerFromDist(found.distDir);
}

module.exports = {
    findCompilerDistDir,
    pickCompilerPair,
    loadCompilerFromCandidates,
    loadCompilerFromDist,
    invalidateCompiler,
    compilerIsInvalid,
    isCompilerTrap,
    compilerSessionScope,
};
