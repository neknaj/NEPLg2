import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test, type TestContext } from "node:test";
import { maxProofBytes, ProofCheckpoint } from "./live/checkpoint.mts";

function workspace(t: TestContext) {
    const root = fs.mkdtempSync(join(tmpdir(), "nepl-ram-checkpoint-"));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    return root;
}

const input = {
    id: "/work/main.nepl", source: "first",
    dependencies: new Map([["/work/a.nepl", "a"], ["/work/b.nepl", "b"]]),
};

// ファイル管理だけを検査する。実際のコンパイラを使う検査では .neplproof の内部も照合する。
function fixture(root: string, payload = "one", compiler = "build", library = "library") {
    const checkpoint = ProofCheckpoint.configured(input.id, false, { NEPL_PROOF_CACHE_DIR: root })!;
    checkpoint.bind({
        bundled_stdlib_hash: () => library,
        export_neplproof_for_source: () => Buffer.from(payload),
    }, () => compiler);
    return checkpoint;
}

test("保存先を明示した監視だけが、検査完了後の指定した入力を次回に渡す", t => {
    const root = workspace(t);
    for (const env of [
        {}, { NEPL_PROOF_CACHE_DIR: "target/proof" }, { NEPL_PROOF_CACHE_DIR: "//remote/proofs" },
        { NEPL_PROOF_CACHE_DIR: root, NEPL_DISABLE_PROOF_CACHE: "1" },
    ]) assert.equal(ProofCheckpoint.configured(input.id, false, env), undefined);
    const checkpoint = fixture(root);
    assert.equal(checkpoint.candidate(input), undefined);
    checkpoint.checked(input);
    const edited = { ...input, source: "second" };
    checkpoint.candidate(edited);
    checkpoint.checked(edited);
    assert.equal(fs.existsSync(checkpoint.directory), false);
    assert.ok(checkpoint.save());
    assert.equal(checkpoint.save(), false);
    assert.equal(fixture(root).candidate(input), undefined);
    assert.equal(fixture(root, "one", "other").candidate(edited), undefined);
    assert.equal(fixture(root, "one", "build", "other").candidate(edited), undefined);
    assert.equal(fixture(root).candidate({ ...edited, id: "/work/other.nepl" }), undefined);
    const changed = new Map(input.dependencies).set("/work/b.nepl", "changed");
    assert.equal(fixture(root).candidate({ ...edited, dependencies: changed }), undefined);
    const resumed = fixture(root);
    const reordered = new Map([...input.dependencies].reverse());
    assert.deepEqual(resumed.candidate({ ...edited, dependencies: reordered }), Buffer.from("one"));
    assert.equal(resumed.candidate(edited), undefined);
    assert.equal(resumed.save(), false);
});

test("2 世代を保持し、公開に失敗しても直前の記録と再計算の経路を維持する", t => {
    const root = workspace(t);
    function publish(payload: string) {
        const checkpoint = fixture(root, payload);
        checkpoint.checked(input);
        return checkpoint.save();
    }
    for (const text of ["one", "two", "three"]) assert.ok(publish(text));
    const dir = fixture(root).directory;
    const generations = fs.readdirSync(dir).sort();
    assert.equal(generations.length, 2);
    assert.deepEqual(generations.map(file => fs.readFileSync(join(dir, file), "utf8")), ["two", "three"]);
    const log = t.mock.method(console, "error", () => {});
    const rename = t.mock.method(fs, "renameSync", () => { throw new Error("interrupted"); });
    assert.equal(publish("four"), false);
    rename.mock.restore();
    assert.equal(log.mock.callCount(), 1);
    assert.deepEqual(fs.readdirSync(dir).sort(), generations);
    assert.deepEqual(fixture(root).candidate(input), Buffer.from("three"));
    const latest = join(dir, generations[1]);
    fs.writeFileSync(latest, "wrong");
    assert.deepEqual(fixture(root).candidate(input), Buffer.from("two"));
    fs.unlinkSync(join(dir, generations[0]));
    assert.equal(fixture(root).candidate(input), undefined);
    fs.truncateSync(latest, maxProofBytes + 1);
    const open = t.mock.method(fs, "openSync");
    assert.equal(fixture(root).candidate(input), undefined);
    assert.equal(open.mock.callCount(), 0);
    open.mock.restore();
    assert.equal(publish("x".repeat(maxProofBytes + 1)), false);
    assert.deepEqual(fs.readdirSync(dir), [generations[1]]);
    assert.ok(publish("recomputed"));
    assert.deepEqual(fixture(root).candidate(input), Buffer.from("recomputed"));
    assert.ok(publish("new"));
    const unlink = t.mock.method(fs, "unlinkSync", () => { throw new Error("interrupted"); });
    assert.ok(publish("last"));
    unlink.mock.restore();
    assert.equal(fs.readdirSync(dir).length, 3);
    assert.deepEqual(fixture(root).candidate(input), Buffer.from("last"));
    assert.equal(publish("last"), false);
    assert.equal(fs.readdirSync(dir).length, 2);
    assert.deepEqual(fixture(root).candidate(input), Buffer.from("last"));
});

const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/string" as *
fn main %fn void i32 \void:
    len str_slice "AあB" 1 4
`;

test("前回の Resource IR 検査結果は型検査後に照合し、破損時はソースから再計算する", async () => {
    const require = createRequire(import.meta.url);
    const { loadCompilerFromCandidates } = require("./compiler_loader.js");
    const { candidateDistDirs } = require("./util_paths.js");
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const first = api.CompilerSession.with_proof_cache();
    let expected: Uint8Array;
    let bytes: Uint8Array;
    try {
        expected = first.compile_source_with_vfs_and_profile(input.id, source, {}, "debug");
        bytes = first.export_neplproof_for_source(input.id, source, {}, "debug");
        assert.ok(bytes.length > 10 && bytes.length <= maxProofBytes);
        assert.equal(Buffer.from(bytes.subarray(0, 10)).toString("ascii"), "NEPLPROOF2");
        assert.equal(first.export_neplproof_for_source(input.id, source + "\n", {}, "debug").length, 0);
        assert.equal(first.export_neplproof_for_source(input.id, source, { "/work/a.nepl": "" }, "debug").length, 0);
        assert.equal(first.export_neplproof_for_source(input.id, source, {}, "release").length, 0);
    } finally {
        first.free();
    }
    const transient = new api.CompilerSession();
    try {
        const wasm = transient.compile_source_with_vfs_and_profile(input.id, source, {}, "debug");
        assert.deepEqual(wasm, expected);
        assert.equal(transient.export_neplproof_for_source(input.id, source, {}, "debug").length, 0);
    } finally {
        transient.free();
    }
    const damaged = bytes.slice();
    damaged[damaged.length - 1] ^= 1;
    for (const candidate of [bytes, bytes.subarray(0, 10), damaged]) {
        const next = api.CompilerSession.with_proof_cache();
        try {
            const wasm = next.compile_source_with_vfs_and_neplproof(input.id, source, {}, "debug", candidate);
            assert.deepEqual(wasm, expected);
            const stats = JSON.parse(next.loader_cache_stats_json());
            assert.equal(stats.resource_summary_proof_artifact_preseed_candidates, 1);
            assert.equal(stats.resource_summary_proof_artifact_preseed_accepted_entries > 0, candidate === bytes);
        } finally {
            next.free();
        }
    }
    const incompatible = api.CompilerSession.with_proof_cache();
    try {
        incompatible.compile_source_with_vfs_and_neplproof(input.id, source, {}, "release", bytes);
        const stats = JSON.parse(incompatible.loader_cache_stats_json());
        assert.equal(stats.resource_summary_proof_artifact_last_preseed_reject, "profile");
        assert.equal(stats.resource_summary_proof_artifact_preseed_accepted_entries, 0);
    } finally {
        incompatible.free();
    }
    const rejected = api.CompilerSession.with_proof_cache();
    try {
        const invalid = source.replace("1 4", "true 4");
        assert.throws(() => rejected.compile_source_with_vfs_and_neplproof(input.id, invalid, {}, "debug", bytes));
        assert.equal(rejected.export_neplproof_for_source(input.id, invalid, {}, "debug").length, 0);
    } finally {
        rejected.free();
    }
});

test("監視中は保存せず、正常終了後だけ次の監視で候補を読み込む", t => {
    const root = workspace(t);
    const cache = join(root, "proofs");
    fs.writeFileSync(join(root, "main.nepl"), source);
    const env: NodeJS.ProcessEnv = { ...process.env, NEPL_PROOF_CACHE_DIR: cache };
    delete env.NEPL_DISABLE_PROOF_CACHE;
    delete env.NEPL_RESOURCE_PER_FUNCTION_TIMING;
    delete env.NEPL_RESOURCE_OP_TIMING;
    const watch = new URL("./live/watch.mts", import.meta.url);
    const inputs = new URL("./live/inputs.mts", import.meta.url);
    // 作業ディレクトリと監視用の通信先を分離する。終了処理を明示的に呼び出す。
    function run(statement: string) {
        const result = spawnSync(process.execPath, ["--input-type=module", "--eval", `
            import fs from "node:fs";
            import { watchInputs } from ${JSON.stringify(watch.href)};
            import { inputFiles } from ${JSON.stringify(inputs.href)};
            const stop = await watchInputs(inputFiles(["main.nepl"]), true);
            ${statement}
            stop();
            stop();
        `], { cwd: root, env, encoding: "utf8", windowsHide: true, timeout: 90_000 });
        assert.equal(result.status, 0, result.stderr || String(result.error));
        return result.stderr;
    }
    assert.match(run('if (fs.existsSync(process.env.NEPL_PROOF_CACHE_DIR)) throw Error("early write");'),
        /checkpoint saved bytes=\d+/);
    const [scope] = fs.readdirSync(cache);
    const previous = fs.readdirSync(join(cache, scope));
    assert.equal(previous.length, 1);
    const resumed = run('fs.appendFileSync("main.nepl", "\\n");');
    assert.match(resumed, /checkpoint candidate bytes=\d+/);
    assert.match(resumed, /checkpoint accepted entries=[1-9]\d*/);
    assert.doesNotMatch(resumed, /checkpoint saved/);
    fs.writeFileSync(join(root, "main.nepl"), source.replace("1 4", "true 4"));
    assert.match(run(""), /rejected 1/);
    assert.deepEqual(fs.readdirSync(join(cache, scope)), previous);
});
