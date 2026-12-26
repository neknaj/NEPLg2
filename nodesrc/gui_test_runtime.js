// 子プロセスの正常終了と、全ケースの照合に必要なデータの両方を要求する。
const assert = require("node:assert/strict");
const { execFile } = require("node:child_process");
const path = require("node:path");
const { promisify } = require("node:util");
const { loadCompilerFromCandidates } = require("./compiler_loader");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache");
const { candidateDistDirs } = require("./util_paths");

async function compileGuiTest(source) {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    try {
        const stdlib = loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib"));
        return new WebAssembly.Module(session.compile_source_with_vfs_stdlib_and_profile_test_mode(
            "/virtual/entry.nepl", source, {}, stdlib, "debug", true,
        ));
    } finally {
        session.free();
    }
}

function instantiateGuiTest(module, host) {
    const imports = { nepl_gui_web: host, wasi_snapshot_preview1: {} };
    for (const item of WebAssembly.Module.imports(module)) {
        assert.equal(item.kind, "function");
        const group = imports[item.module];
        assert.ok(group, item.module);
        group[item.name] ??= () => assert.fail(`unexpected call to ${item.module}.${item.name}`);
    }
    return new WebAssembly.Instance(module, imports).exports;
}

async function verifyChild(args, expected) {
    const { stdout } = await promisify(execFile)(process.execPath, args, { encoding: "utf8", windowsHide: true });
    assert.ok(stdout.trim(), "the GUI test exited without reporting any results");
    const results = JSON.parse(stdout);
    assert.deepEqual(results, expected);
    return results;
}

function runGuiTest(source, runCases, run) {
    const task = process.argv[2] === "--child" ? compileGuiTest(source).then(runCases) : run();
    task.then(value => process.stdout.write(JSON.stringify(value) + "\n")).catch(error => {
        console.error(error.stack || error);
        process.exitCode = 1;
    });
}

module.exports = { instantiateGuiTest, verifyChild, runGuiTest };
