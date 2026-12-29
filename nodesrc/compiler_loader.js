// nodesrc/compiler_loader.js
// 目的: Trunk が出力した nepl-web-*.js と *_bg.wasm を探して Node から初期化し、コンパイラ API を返す。
//
// 注意:
// - nepl-web-*.js は wasm-bindgen 生成物（ESM）なので、CommonJS からは dynamic import() で読み込む。

const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

function compilerPair(distDir, jsFile, wasmFile) {
    const jsPath = path.join(distDir, jsFile);
    const wasmPath = path.join(distDir, wasmFile);
    try {
        const js = fs.statSync(jsPath);
        const wasm = fs.statSync(wasmPath);
        if (!js.isFile() || !wasm.isFile()) return null;
        return { jsPath, wasmPath, jsFile, wasmFile, mtime: Math.max(js.mtimeMs, wasm.mtimeMs) };
    } catch {
        return null;
    }
}

// Trunk は JS と Wasm の内容から個別にハッシュを求める。
// Web 版と同様に、同じ HTML の modulepreload と preload で組を特定する。
function compilerPreloads(html) {
    const files = new Map();
    let base;
    for (const [tag] of html.matchAll(/<!--[\s\S]*?-->|<script\b[^>]*>[\s\S]*?<\/script\s*>|<link\s[^>]*>/gi)) {
        if (!/^<link\s/i.test(tag)) continue;
        const attrs = {};
        for (const [, key, quoted, single, bare] of tag.matchAll(/\s+(rel|href)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi)) {
            attrs[key.toLowerCase()] = quoted ?? single ?? bare;
        }
        const match = attrs.href?.match(/^([^?#]*\/)?(nepl-web-[\w.-]+(?:\.js|_bg\.wasm))(?:[?#].*)?$/);
        if (!match) continue;
        const [, prefix = '', file] = match;
        const rel = file.endsWith('.js') ? 'modulepreload' : 'preload';
        if (attrs.rel?.toLowerCase() !== rel) continue;
        if (base !== undefined && prefix !== base) return null;
        if (files.has(rel) && files.get(rel) !== file) return null;
        base = prefix;
        files.set(rel, file);
    }
    return files;
}

function pickCompilerPair(distDir) {
    let entries;
    try {
        entries = new Set(fs.readdirSync(distDir));
        if (entries.has('index.html')) {
            const files = compilerPreloads(fs.readFileSync(path.join(distDir, 'index.html'), 'utf8'));
            if (!files || files.size === 1) return null;
            if (files.size === 2) return compilerPair(distDir, files.get('modulepreload'), files.get('preload'));
        }
    } catch {
        return null;
    }

    // 参照を含まない従来の出力では、同じハッシュの組だけを受理する。
    let latest = null;
    for (const jsFile of entries) {
        if (!/^nepl-web-[\w.-]+\.js$/.test(jsFile)) continue;
        const wasmFile = jsFile.slice(0, -3) + '_bg.wasm';
        if (!entries.has(wasmFile)) continue;
        const pair = compilerPair(distDir, jsFile, wasmFile);
        if (pair && (!latest || pair.mtime > latest.mtime)) latest = pair;
    }
    return latest;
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

async function loadCompilerFromDist(distDir, expectedPair = null) {
    const pair = pickCompilerPair(distDir);
    if (!pair) {
        throw new Error(`nepl-web-*.js / *_bg.wasm not found in dist: ${distDir}`);
    }
    if (expectedPair && (pair.jsFile !== expectedPair.jsFile || pair.wasmFile !== expectedPair.wasmFile)) {
        throw new Error('compiler artifact changed while recovering from a trap');
    }

    return loadCompilerPair(distDir, pair);
}

async function loadCompilerPair(distDir, pair) {
    const wasmBytes = fs.readFileSync(pair.wasmPath);
    const modUrl = pathToFileURL(pair.jsPath).href;

    // JS が同一でも Wasm が変化した場合は、初期化済みのインスタンスを共有できない。
    const wasmId = '#' + encodeURIComponent(pair.wasmFile);
    const key = modUrl + wasmId;
    let generation = compilerGenerations.get(key) || 0;
    const load = () => import(modUrl + (generation ? `?instance=${generation}` : '') + wasmId);
    let nepl = await load();
    if (trappedCompilers.has(nepl)) {
        generation++;
        compilerGenerations.set(key, generation);
        nepl = await load();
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
    return loadCompilerPair(found.distDir, found.pair);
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
