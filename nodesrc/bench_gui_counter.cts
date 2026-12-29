// node nodesrc/bench_gui_counter.cts [反復回数] [Wasm のパス]
// 初回の比較では Wasm ごとに新しい Node.js プロセスを使用する。
// 比較画像と入力には nepl-cli の counter_device_frames が出力した一組のファイルを用いる。
// NEPL_GUI_FRAME_DIR、NEPL_GUI_FONT_ROOT、NEPL_DIST の設定は test_gui_counter_frames.cts と共通である。
// 画素の計測は Web 機器の転送先で読取スロットを取得するまでとし、Canvas やディスプレイは含めない。
const { replayCounter } = require("./gui_counter_replay.cts");

async function main() {
    const [count = "1", wasm, extra] = process.argv.slice(2);
    if (!/^\d+$/.test(count) || extra !== undefined) {
        throw new Error("usage: node nodesrc/bench_gui_counter.cts [repetitions] [wasm]");
    }
    const startedAt = new Date().toISOString();
    const result = await replayCounter(Number(count), wasm);
    console.log(JSON.stringify({
        ok: true, startedAt, node: process.version, v8: process.versions.v8,
        platform: process.platform, arch: process.arch,
        clock: "performance.now", endpoint: "offscreen-readable-rgba",
        ...result,
    }));
}

main().catch((error: unknown) => {
    console.log(JSON.stringify({ ok: false, error: error instanceof Error ? error.message : String(error) }));
    process.exitCode = 1;
});
