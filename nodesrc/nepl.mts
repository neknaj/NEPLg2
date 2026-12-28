import { inputFiles } from "./live/inputs.mts";
import { checkOnce, jit, type RunOptions } from "./live/run.mts";
import { watchInputs } from "./live/watch.mts";

const usage = `Usage:
  nepl check [--watch] [--compiler NAME] [FILES...]
  nepl jit [--compiler NAME] [FILES...] [-- ARGS...]
  nepl jit [--value I32] [--loop | --frames N | --interactive | --gui] [--interval MS]

check           Check and prepare the inputs without running the program.
check --watch   Recheck changed inputs and publish successful revisions.
jit             Use this directory's watcher, or check once if no watcher is running.
--compiler      rust (single NEPL command), selfhost (i32 function), or a compiler.wasm.
                A .rpn input uses the reverse Polish notation frontend by default.
--value         Set the initial i32 argument (default 0).
--loop          Repeat until interrupted. The first function updates the state.
--frames        Run a fixed number of iterations. Further functions transform the output.
--interval      Wait between iterations (default 16 ms).
--gui           Show the changing values in a local browser window.
--interactive   Read run or quit from stdin. An empty line runs one frame.
--verbose       Report checks, reuse and loaded functions on stderr.

For a single Rust-compiled input, check --watch can retain the last two verified
Resource IR proof records on clean shutdown. Set NEPL_PROOF_CACHE_DIR to an
absolute path to a private local directory. Each record is limited to 8 MiB.
Set NEPL_DISABLE_PROOF_CACHE to disable persistence.`;

function number(name: string, text: string, min: number, max: number) {
    const value = Number(text);
    if (!/^-?\d+$/.test(text) || !Number.isSafeInteger(value) || value < min || value > max) {
        throw new Error(`${name} expects an integer from ${min} to ${max}.`);
    }
    return value;
}

async function main([command, ...args]: string[]) {
    if (!command || command === "--help" || command === "-h" || command === "help") {
        console.log(usage);
        return 0;
    }
    if (command !== "jit" && command !== "check") throw new Error(`Unknown command ${command}.\n${usage}`);
    const options: RunOptions = {
        paths: [], args: [], verbose: false, interactive: false, frames: 1, interval: 16,
    };
    let watch = false;
    let mode = "";
    const seen = new Set<string>();
    for (let i = 0; i < args.length; ++i) {
        const option = args[i];
        if (option === "--help" || option === "-h") {
            console.log(usage);
            return 0;
        }
        if (!option.startsWith("-")) {
            options.paths.push(option);
            continue;
        }
        if (seen.has(option)) throw new Error(`Duplicate option ${option}.`);
        seen.add(option);
        function argument() {
            const value = args[++i];
            if (!value || value.startsWith("--")) throw new Error(`Missing argument for ${option}.`);
            return value;
        }
        if (option === "--verbose") options.verbose = true;
        else if (option === "--compiler") options.compiler = argument();
        else if (command === "check" && option === "--watch") watch = true;
        else if (command === "jit" && option === "--") {
            options.args = args.slice(i + 1);
            break;
        } else if (command === "jit" && option === "--value") {
            options.value = number(option, argument(), -2147483648, 2147483647);
        } else if (command === "jit" && option === "--interval") {
            options.interval = number(option, argument(), 0, 2147483647);
        } else if (command === "jit" && ["--frames", "--loop", "--interactive", "--gui"].includes(option)) {
            if (mode) throw new Error(`Specify only one of ${mode} and ${option}.`);
            mode = option;
            if (option === "--frames") options.frames = number(option, argument(), 1, Number.MAX_SAFE_INTEGER);
            if (option === "--loop") options.frames = Infinity;
            if (option === "--interactive") options.interactive = true;
        } else throw new Error(`Unknown option ${option} for nepl ${command}. Run nepl --help to see the options.`);
    }
    if (options.compiler === "rust" && options.paths.length > 1) {
        throw new Error("The Rust bootstrap compiler expects a single command.");
    }
    if (mode === "--gui") {
        const { liveView } = await import("./live/view.mts");
        return liveView(options);
    }
    if (command === "jit") return jit(options);
    const entries = inputFiles(options.paths.length ? options.paths : ["main.nepl"], options.compiler);
    if (watch) await watchInputs(entries, options.verbose);
    else await checkOnce(entries, options.verbose);
    return 0;
}

try {
    process.exitCode = await main(process.argv.slice(2));
} catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exitCode = 1;
}
