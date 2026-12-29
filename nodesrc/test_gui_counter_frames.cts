// nepl-cli の counter_device_frames と同じ NEPL_GUI_COUNTER_WASM、
// NEPL_GUI_FONT_ROOT、NEPL_GUI_FRAME_DIR を指定し、Rust の検査後に実行する。
const { test }: typeof import("node:test") = require("node:test");
const { replayCounter } = require("./gui_counter_replay.cts");

test("the Web device and the CLI present the same 11 counter images byte for byte", async () => {
    await replayCounter(0);
});
