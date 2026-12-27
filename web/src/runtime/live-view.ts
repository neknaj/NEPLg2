import { Decoder, type LiveEvent } from "./live-protocol.js";
import { integerFunctionLoader, RunningProgram } from "./live-program.js";

const element = (id: string) => document.getElementById(id)!;
const pause = element("pause") as HTMLButtonElement;
const step = element("step") as HTMLButtonElement;
const reset = element("reset") as HTMLButtonElement;
const canvas = document.querySelector("canvas")!;
const ctx = canvas.getContext("2d")!;
const initial = Number(document.body.dataset.initial);
const interval = Number(document.body.dataset.interval);
const samples: { output: number; revision: number }[] = [];
const capacity = 160;
let state = initial;
let count = 0;
let paused = false;

// ブラウザの表示倍率と表示幅に合わせて座標を求め、版の境界を縦線で示す。
function plot() {
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    const ratio = devicePixelRatio;
    if (!width || !height) return;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
        canvas.width = Math.round(width * ratio);
        canvas.height = Math.round(height * ratio);
    }
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, width, height);
    if (!samples.length) return;
    const values = samples.map(p => p.output);
    const min = Math.min(...values);
    const max = Math.max(...values);
    const bottom = height - 21;
    const top = 21;
    ctx.font = "12px monospace";
    const left = Math.max(35, ctx.measureText(String(min)).width + 20, ctx.measureText(String(max)).width + 20);
    const x = (index: number) => left + index * (width - left - 16) / (capacity - 1);
    const y = (n: number) => min === max ? height / 2 : bottom - (n - min) / (max - min) * (bottom - top);
    ctx.lineWidth = 1;
    ctx.strokeStyle = "#cfdfda";
    ctx.fillStyle = "#4e666b";
    ctx.textBaseline = "middle";
    for (const n of new Set([min, max])) {
        ctx.fillText(String(n), 9, y(n));
        ctx.beginPath();
        ctx.moveTo(left, y(n));
        ctx.lineTo(width - 16, y(n));
        ctx.stroke();
    }
    ctx.strokeStyle = "#b65517";
    ctx.setLineDash([5, 4]);
    for (let i = 1; i < samples.length; ++i) {
        if (samples[i].revision === samples[i - 1].revision) continue;
        ctx.beginPath();
        ctx.moveTo(x(i), 6);
        ctx.lineTo(x(i), height - 6);
        ctx.stroke();
    }
    ctx.setLineDash([]);
    ctx.beginPath();
    values.forEach((n, i) => ctx.lineTo(x(i), y(n)));
    ctx.strokeStyle = "#006d64";
    ctx.lineJoin = "round";
    ctx.lineWidth = 2.5;
    ctx.stroke();
    const last = values.length - 1;
    ctx.lineTo(x(last), height);
    ctx.lineTo(left, height);
    ctx.fillStyle = "#006d6417";
    ctx.fill();
    ctx.beginPath();
    ctx.arc(x(last), y(values[last]), 4, 0, Math.PI * 2);
    ctx.fillStyle = "#006d64";
    ctx.fill();
}
new ResizeObserver(plot).observe(canvas);

function status(phase: string, message: string, diagnostic = "") {
    const output = element("status");
    output.dataset.phase = phase;
    output.textContent = message;
    element("error").hidden = !diagnostic;
    element("error").textContent = diagnostic;
}

function initialize(program: RunningProgram) {
    let lastTime = -Infinity;
    let latest = 0;
    let connected = true;

    function controls() {
        const available = program.activeRevision || program.readyRevision;
        pause.disabled = reset.disabled = !available;
        pause.textContent = paused ? "再開" : "一時停止";
        step.disabled = !available || !paused;
    }

    function execute() {
        if (!program.activeRevision && !program.readyRevision) return;
        try {
            program.frame(([update, ...views], revision) => {
                const next = update(state);
                const output = views.reduce((value, draw) => draw(value), next);
                state = next;
                ++count;
                samples.push({ output, revision });
                if (samples.length > capacity) samples.shift();
                element("state").textContent = String(state);
                element("value").textContent = String(output);
                element("revision").textContent = String(revision);
                element("frame").textContent = String(count);
                plot();
            });
        } catch (error) {
            paused = true;
            controls();
            status("error", "実行を停止", String(error));
        }
    }
    function animate(time: number) {
        if (!paused && time - lastTime >= interval) {
            lastTime = time;
            execute();
        }
        requestAnimationFrame(animate);
    }
    pause.onclick = () => {
        paused = !paused;
        controls();
    };
    step.onclick = execute;
    reset.onclick = () => {
        state = initial;
        count = 0;
        samples.length = 0;
        element("state").textContent = String(state);
        element("frame").textContent = "0";
        element("value").textContent = "—";
        plot();
    };
    requestAnimationFrame(animate);

    // 読み込み中も後続の編集通知を処理し、古い版の読み込みが遅れて完了しても適用しない。
    function receive(event: LiveEvent) {
        if (event.type === "inputs") {
            element("files").textContent = event.entries.map(e => e.path).join(" → ");
            return;
        }
        const revision = event.type === "ready" ? event.batch.revision : event.revision;
        latest = revision;
        if (event.type === "pending") {
            program.pending(revision);
            status("pending", "版 " + revision + " を検査中");
        } else if (event.type === "failed") {
            program.reject(revision, event.diagnostic);
            status("error", "版 " + revision + " を却下", event.diagnostic);
        } else {
            status("pending", "版 " + revision + " を準備中");
            void program.stage(event.batch).then(() => {
                if (program.readyRevision === revision) {
                    status("ready", "版 " + revision + " を準備済み");
                    controls();
                }
            }, error => {
                if (latest === revision) status("error", "版 " + revision + " の読み込みに失敗", String(error));
                controls();
            });
        }
        controls();
    }

    return async () => {
        const response = await fetch("/updates");
        if (!response.ok || !response.body) throw new Error(await response.text());
        const reader = response.body.getReader();
        const decoder = new Decoder();
        while (connected) {
            const { value, done } = await reader.read();
            if (done) {
                decoder.end();
                connected = false;
                element("hint").textContent = "監視プロセスとの接続はない。編集後はページを再読み込みする。";
            } else {
                for (const event of decoder.push(value)) receive(event);
            }
        }
    };
}

async function start() {
    const signature = await WebAssembly.compileStreaming(fetch("/signature.wasm"));
    const receive = initialize(new RunningProgram(integerFunctionLoader(signature)));
    await receive();
}

void start().catch(error => status("error", "更新の受信に失敗", String(error)));
