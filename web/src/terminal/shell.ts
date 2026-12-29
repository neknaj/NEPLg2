import type { GuiWindowCloseMessage } from '../runtime/gui-device.js';
import type { PlaygroundTerminal } from './terminal.js';
import { resolveCompilerAssets, type CompilerAssetUrls } from '../runtime/compiler-assets.js';
import { VFS } from '../runtime/vfs.js';
import { ExecutionWorkers } from '../runtime/execution-worker.js';
import { preparationCancelled, preparedRun, type PreparedRun } from '../runtime/prepared-run.js';
import { TerminalInput } from './stdin.js';
import { GuiWindowIds } from './gui-window-ids.js';
import { GuiWebStdoutProtocolParser, type GuiWebStdoutProtocolEvent } from '../gui-preview/stdout-protocol.js';
import { closeGuiWebRuntimeHostFrameWindow, presentGuiWebRuntimeFrame, presentGuiWebRuntimeVideoMemory } from '../gui-preview/runtime-bridge.js';
import { registerGuiWebInputEventListener, unregisterGuiWebInputEventListener, type GuiWebInputEvent, type GuiWebInputEventListener } from '../gui-preview/input-bridge.js';
import {
    createGuiWebSharedEventBuffer,
    resetGuiWebSharedEventBuffer,
    writeGuiWebSharedInputEvent,
} from '../gui-preview/shared-event-queue.js';
import {
    GUI_VIDEO_MEMORY_HOST_STATUS_BACKEND_FAILURE,
    GUI_VIDEO_MEMORY_HOST_STATUS_INVALID_ARGUMENT,
    GUI_VIDEO_MEMORY_HOST_STATUS_OK,
    GUI_VIDEO_MEMORY_HOST_STATUS_UNSUPPORTED,
    resolveGuiVideoMemoryHostAck,
} from '../gui-preview/video-memory-host-abi.js';
import {
    GUI_TIMER_HOST_STATUS_INVALID_ARGUMENT,
    GUI_TIMER_HOST_STATUS_OK,
    GUI_TIMER_HOST_STATUS_UNSUPPORTED,
    resolveGuiTimerHostAck,
} from '../gui-preview/timer-host-abi.js';

type WorkerStdoutMessage = {
    type: 'stdout';
    fd: number;
    data: Uint8Array | number[];
};

type WorkerCompileResultMessage = {
    type: 'compile_result';
    outputs: Record<string, string | Uint8Array>;
};

type WorkerExitMessage = {
    type: 'exit';
    code: number;
};

type WorkerErrorMessage = {
    type: 'error';
    message: string;
    phase?: 'compile' | 'runtime' | 'worker' | 'compiler-init';
    recoverable?: boolean;
};

type WorkerGuiVideoMemoryPresentMessage = {
    type: 'gui_video_memory_present';
    requestId: number;
    ack: SharedArrayBuffer;
    windowId: number;
    title: string;
    buffer: SharedArrayBuffer;
};

type WorkerGuiTimerRequestMessage = {
    type: 'gui_timer_request';
    requestId: number;
    ack: SharedArrayBuffer;
    windowId: number;
    timerId: number;
    intervalMs: number;
    repeating: boolean;
};

type WorkerMessage =
    | WorkerStdoutMessage
    | WorkerCompileResultMessage
    | WorkerExitMessage
    | WorkerErrorMessage
    | WorkerGuiVideoMemoryPresentMessage
    | GuiWindowCloseMessage
    | WorkerGuiTimerRequestMessage
    | { type: 'stdin_request' };

type RunWasmWorkerRequest = {
    type: 'run-wasm';
    bin: Uint8Array;
    prepared?: WebAssembly.Module;
    args: string[];
    env: Record<string, string>;
    sab: SharedArrayBuffer | null;
    guiSab: SharedArrayBuffer | null;
};

type ExecuteNeplg2WorkerRequest = {
    type: 'execute-neplg2';
    compilerMode: CompilerMode;
    compiler: CompilerAssetUrls;
    entryPath: string;
    source: string;
    compileVfsData: Record<string, string>;
    runtimeVfsData: Record<string, string | Uint8Array>;
    emitValues: string[];
    attachSource: boolean;
    runAfterBuild: boolean;
    runArgs: string[];
    env: Record<string, string>;
    sab: SharedArrayBuffer | null;
};

type WorkerRequest = RunWasmWorkerRequest | ExecuteNeplg2WorkerRequest;

type WorkerProcessOptions = {
    onCompileResult?: (outputs: Record<string, string | Uint8Array>) => void;
    /** Compile 用 Worker の WASM instance と CompilerSession を次回 compile に再利用する。 */
    keepWorkerAlive?: boolean;
};

type CompilerMode = 'rust' | 'selfhost';

export type ShellOptions = {
    getCompilerMode?: () => string;
    beforeWasmExecution?: () => Promise<string | null>;
};

type InterruptOptions = {
    report?: boolean;
};

type GuiRuntimeTimerHandle = ReturnType<typeof setInterval> | ReturnType<typeof setTimeout>;

type GuiRuntimeTimerState = {
    handle: GuiRuntimeTimerHandle;
    windowId: number;
    timerId: number;
    intervalMs: number;
    repeating: boolean;
    tick: number;
};

type GuiRuntimeTimerRequest = {
    windowId: number;
    timerId: number;
    intervalMs: number;
    repeating: boolean;
};

const GUI_RUNTIME_TIMER_MAX_TICK = 2147483647;

class Interrupted extends Error {}

type ShellOutput = Pick<PlaygroundTerminal, 'clear' | 'write' | 'print' | 'printError'>;

export class Shell {
    terminal: ShellOutput;
    editor: any;
    vfs: VFS;
    env: Map<string, string>;
    history: string[];
    private readonly executionWorkers: ExecutionWorkers;
    private compilerWorker: Worker | null;
    private compilerWorkerAssetKey: string | null;
    private stdin: TerminalInput | null = null;
    private guiInputSab: SharedArrayBuffer | null;
    private guiRuntimeInputActive: boolean;
    private readonly guiRuntimeInputWindowIds = new GuiWindowIds();
    private guiRuntimeTimers: Map<string, GuiRuntimeTimerState>;
    private guiInputUnavailableReported: boolean;
    private cancelProcess: (() => void) | null = null;
    private guiStdoutProtocolParser: GuiWebStdoutProtocolParser;
    private getCompilerModeOption: () => string;
    private beforeWasmExecutionOption: () => Promise<string | null>;
    private guiInputListener: GuiWebInputEventListener;
    private disposed: boolean;

    constructor(terminal: ShellOutput, vfs: VFS, options: ShellOptions = {}) {
        this.terminal = terminal;
        this.vfs = vfs || new VFS();
        this.executionWorkers = ExecutionWorkers.attach(this.vfs);
        this.executionWorkers.prepare(() => this.createWorker());
        this.editor = null;
        this.env = new Map([
            ['USER', 'nepl'],
            ['PATH', '/usr/bin:/bin'],
            ['SHELL', 'nepl-shell'],
        ]);
        this.history = [];
        this.compilerWorker = null;
        this.compilerWorkerAssetKey = null;

        this.guiInputSab = null;
        this.guiRuntimeInputActive = false;
        this.guiRuntimeTimers = new Map();
        this.guiInputUnavailableReported = false;
        this.guiStdoutProtocolParser = new GuiWebStdoutProtocolParser();
        this.getCompilerModeOption = typeof options.getCompilerMode === 'function'
            ? options.getCompilerMode
            : () => 'rust';
        this.beforeWasmExecutionOption = typeof options.beforeWasmExecution === 'function'
            ? options.beforeWasmExecution
            : async () => null;
        this.guiInputListener = {
            kind: 'gui-input-listener',
            onInputEvent: (event) => {
                const windowId = this.guiRuntimeInputWindowIds.guestId(event.windowId);
                if (windowId !== undefined) this.handleGuiInputEvent({ ...event, windowId });
            },
        };
        this.disposed = false;
        registerGuiWebInputEventListener(this.guiInputListener);
    }

    async executeLine(line: string) {
        const trimmed = line.trim();
        if (!trimmed) {
            return;
        }

        this.stdin = null;
        this.history.push(trimmed);

        const parts = trimmed.split(/\s+/);
        const cmd = parts[0];
        const args = parts.slice(1);

        let result: any;
        try {
            switch (cmd) {
                case 'help':
                    result = this.cmdHelp();
                    break;
                case 'ls':
                    result = this.cmdLs(args);
                    break;
                case 'cat':
                    result = this.cmdCat(args);
                    break;
                case 'pwd':
                    result = '/';
                    break;
                case 'echo':
                    result = args.join(' ');
                    break;
                case 'clear':
                    this.terminal.clear();
                    return;
                case 'neplg2':
                    result = await this.cmdNeplg2(args);
                    break;
                case 'wasmi':
                    result = await this.cmdWasmi(args);
                    break;
                case 'tree':
                    result = this.renderTree(args[0] || '/');
                    break;
                default:
                    result = `Command not found: ${cmd}`;
            }
        } catch (error: any) {
            result = `Error: ${error.message}`;
        }

        this.stdin = null;
        if (result !== undefined && result !== null) {
            this.terminal.print(result);
        }
    }

    cmdHelp() {
        return `Available commands:
  help          - Show this help
  ls [path]     - List directory contents
  cat <file>    - Display file contents
  pwd           - Print working directory
  clear         - Clear the terminal
  neplg2 [run|build] [-i input] [-o output] [--emit wasm|wat|wat-min|all] [--compiler rust|selfhost] [--attach-source]
                - Compile NEPLg2 code (WASM/WAT) and optionally run (WASM)
  wasmi <file>  - Run a WebAssembly module in the browser
  tree [path]   - Show directory tree structure
  echo [text]   - Display text

  Ctrl+C interrupts a running command. Ctrl+D sends pending input without a newline,
  or EOF if the line is empty. Ctrl+L clears the screen.`;
    }

    cmdLs(args: string[]) {
        const path = args[0] || '/';
        try {
            const entries = this.vfs.listDir(path);
            return entries.join('  ');
        } catch (error: any) {
            return `ls: ${path}: ${error.message}`;
        }
    }

    cmdCat(args: string[]) {
        if (args.length === 0) {
            return 'cat: missing file';
        }
        const path = args[0];
        try {
            const content = this.vfs.readFile(path);
            if (content instanceof Uint8Array) {
                return `cat: ${path}: Binary file`;
            }
            return content;
        } catch (error: any) {
            return `cat: ${path}: ${error.message}`;
        }
    }

    async cmdNeplg2(args: string[]): Promise<any> {
        const parsed = this.parseFlags(args);
        const wantsRun = args.includes('run');
        const wantsBuild = args.includes('build');
        if (!wantsRun && !wantsBuild) {
            return 'Unknown neplg2 command.';
        }

        this.syncCurrentEditorToVfs();

        const sourceInput = this.resolveCompileInput(parsed);
        if (typeof sourceInput === 'string') {
            return sourceInput;
        }

        this.terminal.print(`Source: ${sourceInput.inputPath}`);

        const compiler = this.resolveCompilerAssetUrls();
        if (!compiler) {
            return 'Error: Compiler assets are not ready yet.';
        }
        const compilerModeResult = this.resolveCompilerMode(parsed.flags);
        if (compilerModeResult.kind === 'err') {
            return `Error: ${compilerModeResult.message}`;
        }
        const compilerMode = compilerModeResult.mode;
        this.terminal.print(`Compiler: ${compilerMode === 'rust' ? 'Rust implementation' : 'Self-host implementation (experimental)'}`);

        const emitValues = this.normalizeEmit(parsed.flags['--emit']);
        if (wantsRun && !emitValues.includes('wasm')) {
            emitValues.push('wasm');
        }
        const attachSource = Boolean(parsed.flags['--attach-source'] || parsed.flags['--attach_source']);
        const outArg = (parsed.flags['-o'] as any) || (parsed.flags['--output'] as any);
        const outBase = this.outputBaseFromArg(typeof outArg === 'string' ? outArg : 'out');
        const wasmOutFile = emitValues.includes('wasm') ? this.outputPath(outBase, 'wasm') : null;

        const request: ExecuteNeplg2WorkerRequest = {
            type: 'execute-neplg2',
            compilerMode,
            compiler,
            entryPath: sourceInput.inputPath,
            source: sourceInput.source,
            compileVfsData: this.vfs.serializeForCompile(),
            // 実行用ファイルは、資源の取得後に実行用 Worker にだけ渡す。
            runtimeVfsData: {},
            emitValues,
            attachSource,
            runAfterBuild: false,
            runArgs: [],
            env: Object.fromEntries(this.env),
            sab: this.ensureStdinBuffer(),
        };

        let prepared: PreparedRun | null = null;
        let wasmOutput: Uint8Array | undefined;
        try {
            const pending = preparedRun(this.vfs, request, () => {
                this.terminal.print('Preparing Wasm with the editor...');
            });
            if (pending) {
                const cancelled = new Promise<never>((_, reject) => {
                    this.cancelProcess = () => reject(new Interrupted());
                });
                try {
                    const result = await Promise.race([pending, cancelled]);
                    if (result === preparationCancelled) return 'Build cancelled because the editor input changed.';
                    prepared = result;
                } finally {
                    this.cancelProcess = null;
                }
            }
            if (prepared) {
                wasmOutput = prepared.wasm.slice();
                this.persistCompileOutputs(outBase, { wasm: wasmOutput });
                this.terminal.print('Using the checked program from the editor.');
            } else {
                this.terminal.print('Compiling...');
                await this.runWorkerProcess(request, {
                    keepWorkerAlive: true,
                    onCompileResult: (outputs) => {
                        this.persistCompileOutputs(outBase, outputs);
                        if (outputs.wasm instanceof Uint8Array) wasmOutput = outputs.wasm;
                        this.terminal.print('Compilation finished.');
                    },
                });
            }
            if (!wantsRun) {
                return 'Build complete.';
            }
        } catch (error: any) {
            if (error instanceof Interrupted) return;
            return error?.message ? `Compilation Failed: ${error.message}` : `Compilation Failed: ${error}`;
        }

        if (!wasmOutFile || !wasmOutput) {
            return 'Compilation Failed: compiled outputs do not contain a runnable wasm binary';
        }

        this.terminal.print(`Executing ${wasmOutFile} ...`);
        try {
            return await this.runWorkerProcess({
                type: 'run-wasm',
                bin: wasmOutput,
                prepared: prepared?.module,
                args: [wasmOutFile],
                env: Object.fromEntries(this.env),
                sab: this.ensureStdinBuffer(),
                guiSab: this.ensureGuiInputBuffer(),
            });
        } catch (error: any) {
            if (error instanceof Interrupted) return;
            return `Execution Failed: ${error?.message ? error.message : error}`;
        }
    }

    async cmdWasmi(args: string[]): Promise<any> {
        if (args.length === 0) {
            return 'wasmi: missing file';
        }
        const filename = args[0];
        if (!this.vfs.exists(filename)) {
            return `wasmi: file not found: ${filename}`;
        }

        const bin = this.vfs.readFile(filename);
        if (!(bin instanceof Uint8Array)) {
            return 'wasmi: invalid binary format';
        }

        this.terminal.print(`Executing ${filename} ...`);

        try {
            return await this.runWorkerProcess({
                type: 'run-wasm',
                bin,
                args,
                env: Object.fromEntries(this.env),
                sab: this.ensureStdinBuffer(),
                guiSab: this.ensureGuiInputBuffer(),
            });
        } catch (error: any) {
            if (error instanceof Interrupted) return;
            return `Execution Failed: ${error?.message ? error.message : error}`;
        }
    }

    private syncCurrentEditorToVfs() {
        if (!(this as any).tabManager) {
            return;
        }
        (this as any).tabManager.saveCurrentTab();
    }

    private resolveCompileInput(parsed: { flags: Record<string, string | boolean>; positional: string[] }) {
        let inputFile: string | boolean | undefined = parsed.flags['-i'] || parsed.flags['--input'];
        if (!inputFile || inputFile === true) {
            const lastPositional = parsed.positional[parsed.positional.length - 1];
            if (lastPositional && lastPositional !== 'run' && lastPositional !== 'build') {
                inputFile = lastPositional;
            } else {
                inputFile = undefined;
            }
        }

        let source = '';
        let inputPath = 'editor';

        if (this.editor) {
            const editorPath = typeof this.editor.getPath === 'function'
                ? this.editor.getPath()
                : (this.editor as any).path;
            const editorText = typeof this.editor.getText === 'function'
                ? this.editor.getText()
                : (this.editor as any).text;

            if (editorText !== undefined) {
                const normalizedEditorPath = editorPath && editorPath.startsWith('/') ? editorPath : editorPath ? `/${editorPath}` : editorPath;
                const normalizedInputFile = typeof inputFile === 'string'
                    ? (inputFile.startsWith('/') ? inputFile : `/${inputFile}`)
                    : null;
                const isTargetFile = normalizedInputFile && normalizedEditorPath === normalizedInputFile;
                const editorEditable = typeof this.editor.getEditable === 'function'
                    ? this.editor.getEditable()
                    : true;

                if (!inputFile || isTargetFile) {
                    source = editorText;
                    inputPath = editorPath || 'editor';
                    if (editorPath && editorEditable) {
                        this.vfs.writeFile(editorPath, editorText);
                        this.terminal.print(`(Using synced editor content for ${editorPath})`);
                    } else if (editorPath) {
                        this.terminal.print(`(Using read-only editor view for ${editorPath})`);
                    } else {
                        this.terminal.print('(Using editor content)');
                    }
                }
            }
        }

        if (!source) {
            if (typeof inputFile === 'string') {
                let resolvedInputFile = inputFile;
                if (!this.vfs.exists(resolvedInputFile)) {
                    const withSlash = resolvedInputFile.startsWith('/') ? resolvedInputFile : `/${resolvedInputFile}`;
                    if (this.vfs.exists(withSlash)) {
                        resolvedInputFile = withSlash;
                    } else {
                        return `Error: File not found '${inputFile}'`;
                    }
                }
                source = this.vfs.readFile(resolvedInputFile) as string;
                inputPath = resolvedInputFile;
            } else if (this.editor) {
                source = typeof this.editor.getText === 'function'
                    ? this.editor.getText()
                    : (this.editor as any).text;
                inputPath = (typeof this.editor.getPath === 'function'
                    ? this.editor.getPath()
                    : (this.editor as any).path) || 'editor';
            } else {
                return 'Error: No input file and editor not connected';
            }
        }

        return { source, inputPath };
    }

    private resolveCompilerAssetUrls(): CompilerAssetUrls | null {
        return resolveCompilerAssets(window as any, typeof document !== 'undefined' ? document : null);
    }

    private normalizeCompilerMode(value: unknown): CompilerMode | null {
        const raw = String(value || '').trim().toLowerCase();
        if (!raw || raw === 'rust' || raw === 'rust-impl' || raw === 'rust_impl') {
            return 'rust';
        }
        if (raw === 'selfhost' || raw === 'self-host' || raw === 'self_host') {
            return 'selfhost';
        }
        return null;
    }

    private resolveCompilerMode(flags: Record<string, string | boolean>): { kind: 'ok'; mode: CompilerMode } | { kind: 'err'; message: string } {
        const explicit = flags['--compiler'] || flags['--compiler-mode'] || flags['--compiler_mode'];
        if (explicit === true) {
            return { kind: 'err', message: '--compiler requires rust or selfhost' };
        }
        const mode = this.normalizeCompilerMode(explicit || this.getCompilerModeOption());
        if (!mode) {
            return { kind: 'err', message: `unknown compiler mode '${String(explicit || this.getCompilerModeOption())}'` };
        }
        return { kind: 'ok', mode };
    }

    private ensureStdinBuffer(): SharedArrayBuffer | null {
        if (typeof SharedArrayBuffer === 'undefined') return null;
        this.stdin ??= new TerminalInput();
        return this.stdin.buffer;
    }

    private ensureGuiInputBuffer(): SharedArrayBuffer | null {
        if (this.guiInputSab) {
            return this.guiInputSab;
        }

        const created = createGuiWebSharedEventBuffer();
        if (created.kind === 'err') {
            return null;
        }
        this.guiInputSab = created.value;
        return this.guiInputSab;
    }

    private resetGuiInputBuffer() {
        const buffer = this.ensureGuiInputBuffer();
        if (!buffer) {
            return;
        }
        resetGuiWebSharedEventBuffer(buffer);
    }

    private handleGuiInputEvent(event: GuiWebInputEvent) {
        if (!this.guiRuntimeInputActive) {
            return;
        }
        if (!this.guiRuntimeInputWindowIds.has(event.windowId)) {
            return;
        }
        const buffer = this.ensureGuiInputBuffer();
        if (!buffer) {
            if (!this.guiInputUnavailableReported) {
                this.guiInputUnavailableReported = true;
                this.printGuiProtocolError('GUI input unavailable: SharedArrayBuffer is not available');
            }
            return;
        }
        const queued = writeGuiWebSharedInputEvent(buffer, event);
        if (queued.kind === 'err') {
            this.printGuiProtocolError(`GUI input dropped: ${queued.error.kind} ${queued.error.path}`);
        }
    }

    private createWorker(): Worker {
        return new Worker(new URL('../runtime/worker.js', import.meta.url), { type: 'module' });
    }

    /** Compiler artifact が変わったかを判定するための session identity を作る。 */
    private compilerAssetKey(compiler: CompilerAssetUrls): string {
        return `${compiler.moduleUrl}\n${compiler.wasmUrl}`;
    }

    /**
     * Compile 専用 Worker は、同じ artifact を使う限り複数 compile にまたがって保持する。
     * Worker 内の wasm-bindgen module と CompilerSession が温まることで、次段階の
     * parsed stdlib / typecheck cache を UI 側の API 変更なしに利用できる。
     */
    private compilerWorkerForSession(compiler: CompilerAssetUrls): Worker {
        const key = this.compilerAssetKey(compiler);
        if (this.compilerWorker && this.compilerWorkerAssetKey !== key) {
            this.compilerWorker.terminate();
            this.compilerWorker = null;
            this.compilerWorkerAssetKey = null;
        }
        if (!this.compilerWorker) {
            this.compilerWorker = this.createWorker();
            this.compilerWorkerAssetKey = key;
        }
        return this.compilerWorker;
    }

    // 同じ出力先を別の端末が更新しても、実行対象とそのファイルには同じバイナリを渡す。
    private executionFiles(request: RunWasmWorkerRequest) {
        const files = this.vfs.serialize();
        const path = request.args[0];
        files[path.startsWith('/') ? path : '/' + path] = request.bin;
        return files;
    }

    private async runWorkerProcess(request: WorkerRequest, options: WorkerProcessOptions = {}): Promise<any> {
        if (request.type === 'run-wasm') {
            const cancelled = new Promise<never>((_, reject) => {
                this.cancelProcess = () => reject(new Interrupted());
            });
            try {
                const blockedMessage = await Promise.race([this.beforeWasmExecutionOption(), cancelled]);
                if (blockedMessage) throw new Error(blockedMessage);
            } finally {
                this.cancelProcess = null;
            }
        }
        const stdout = new TextDecoder('utf-8', { ignoreBOM: true });
        const stderr = new TextDecoder('utf-8', { ignoreBOM: true });
        if (request.type === 'run-wasm') {
            this.clearGuiRuntimeTimers();
            this.guiRuntimeInputActive = true;
            this.guiInputUnavailableReported = false;
            this.resetGuiInputBuffer();
        }
        this.guiStdoutProtocolParser.reset();

        return new Promise((resolve, reject) => {
            // フォントを含む実行用ファイルは、資源の取得が完了した時点で確定する。
            const files = request.type === 'run-wasm' ? this.executionFiles(request) : null;
            const ready = files ? this.executionWorkers.take(files) : null;
            const worker = request.type === 'execute-neplg2' && options.keepWorkerAlive
                ? this.compilerWorkerForSession(request.compiler)
                : ready?.worker ?? this.createWorker();

            const shouldKeepWorker = options.keepWorkerAlive && worker === this.compilerWorker;
            let finished = false;
            const finish = (forceTerminate: boolean = false) => {
                finished = true;
                this.cancelProcess = null;
                if (forceTerminate && worker === this.compilerWorker) {
                    this.compilerWorker = null;
                    this.compilerWorkerAssetKey = null;
                }
                this.handleGuiStdoutProtocolEvents(this.guiStdoutProtocolParser.pushText(stdout.decode()));
                this.handleGuiStdoutProtocolEvents(this.guiStdoutProtocolParser.flush());
                const tail = stderr.decode();
                if (tail) this.terminal.write(tail);
                if (request.type === 'run-wasm') {
                    this.clearGuiRuntimeTimers();
                    this.closeGuiRuntimeWindows();
                    this.guiRuntimeInputActive = false;
                }
                worker.onmessage = null;
                worker.onmessageerror = null;
                worker.onerror = null;
                if (forceTerminate || !shouldKeepWorker) {
                    worker.terminate();
                }
                if (request.type === 'run-wasm' && !this.disposed) {
                    this.executionWorkers.prepare(() => this.createWorker());
                }
            };
            const fail = (error: unknown) => {
                if (finished) return;
                finish(true);
                reject(error);
            };
            this.cancelProcess = () => fail(new Interrupted());

            worker.onmessage = (event: MessageEvent<WorkerMessage>) => {
                if (finished) return;
                const message = event.data;
                switch (message.type) {
                    case 'stdout': {
                        const data = message.data instanceof Uint8Array ? message.data : Uint8Array.from(message.data);
                        const decoder = message.fd === 1 ? stdout : stderr;
                        const text = decoder.decode(data, { stream: true });
                        if (!text) break;
                        if (message.fd === 1) {
                            this.handleGuiStdoutProtocolEvents(this.guiStdoutProtocolParser.pushText(text));
                        } else {
                            this.terminal.write(text);
                        }
                        break;
                    }
                    case 'compile_result':
                        try {
                            options.onCompileResult?.(message.outputs);
                        } catch (error) {
                            fail(error);
                        }
                        break;
                    case 'exit':
                        finish();
                        resolve(message.code === 0 ? null : `Program exited with code ${message.code}`);
                        break;
                    case 'error':
                        if (worker === this.compilerWorker && !message.recoverable) {
                            this.compilerWorker = null;
                            this.compilerWorkerAssetKey = null;
                            finish(true);
                        } else {
                            finish();
                        }
                        reject(new Error(message.message));
                        break;
                    case 'stdin_request':
                        this.handleGuiStdoutProtocolEvents(this.guiStdoutProtocolParser.beforeInput());
                        this.stdin?.request();
                        break;
                    case 'gui_window_close':
                        this.closeGuiRuntimeWindow(message);
                        break;
                    case 'gui_video_memory_present':
                        this.handleGuiVideoMemoryPresentMessage(message);
                        break;
                    case 'gui_timer_request':
                        this.handleGuiTimerRequestMessage(message);
                        break;
                }
            };

            worker.onerror = (event) => fail(new Error(`Worker error: ${event.message}`));
            worker.onmessageerror = () => fail(new Error('Could not receive a message from the worker.'));

            try {
                if (request.type === 'run-wasm') {
                    const { prepared, ...runtime } = request;
                    worker.postMessage({ ...runtime, bin: prepared ?? runtime.bin, vfsData: ready?.files ?? files });
                } else {
                    worker.postMessage(request);
                }
            } catch (error) {
                fail(error);
            }
        });
    }

    private handleGuiStdoutProtocolEvents(events: GuiWebStdoutProtocolEvent[]) {
        for (const event of events) {
            if (event.kind === 'text') {
                this.terminal.write(event.text);
            } else if (event.kind === 'frame') {
                const presented = this.guiRuntimeInputActive
                    ? this.guiRuntimeInputWindowIds.present(event.frame.windowId, windowId =>
                        presentGuiWebRuntimeFrame({ ...event.frame, windowId }))
                    : presentGuiWebRuntimeFrame(event.frame);
                if (presented.kind === 'err') {
                    this.printGuiProtocolError(`GUI frame rejected: ${presented.error.kind} ${presented.error.path}`);
                }
            } else if (event.kind === 'session-state') {
                continue;
            } else if (event.kind === 'animation-timer') {
                this.configureGuiRuntimeTimer(event);
            } else {
                this.printGuiProtocolError(`GUI stdout protocol error: ${event.error.kind} ${event.error.path}`);
            }
        }
    }

    private handleGuiVideoMemoryPresentMessage(message: WorkerGuiVideoMemoryPresentMessage) {
        if (!this.guiRuntimeInputActive) {
            resolveGuiVideoMemoryHostAck(message.ack, GUI_VIDEO_MEMORY_HOST_STATUS_UNSUPPORTED);
            return;
        }
        const presented = this.guiRuntimeInputWindowIds.present(message.windowId, windowId =>
            presentGuiWebRuntimeVideoMemory({ windowId, title: message.title, buffer: message.buffer }));
        if (presented.kind === 'ok') {
            resolveGuiVideoMemoryHostAck(message.ack, GUI_VIDEO_MEMORY_HOST_STATUS_OK);
            return;
        }
        this.printGuiProtocolError(`GUI video memory rejected: ${presented.error.kind} ${presented.error.path}`);
        resolveGuiVideoMemoryHostAck(message.ack, guiVideoMemoryHostStatusFromRuntimeError(presented.error.kind));
    }

    private handleGuiTimerRequestMessage(message: WorkerGuiTimerRequestMessage) {
        const status = this.applyGuiRuntimeTimerRequest({
            windowId: message.windowId,
            timerId: message.timerId,
            intervalMs: message.intervalMs,
            repeating: message.repeating,
        });
        if (status !== GUI_TIMER_HOST_STATUS_OK && status !== GUI_TIMER_HOST_STATUS_UNSUPPORTED) {
            this.printGuiProtocolError(`GUI timer request rejected: window=${message.windowId} timer=${message.timerId} interval=${message.intervalMs}`);
        }
        resolveGuiTimerHostAck(message.ack, status);
    }

    private configureGuiRuntimeTimer(event: Extract<GuiWebStdoutProtocolEvent, { kind: 'animation-timer' }>) {
        const status = this.applyGuiRuntimeTimerRequest({
            windowId: event.windowId,
            timerId: event.timerId,
            intervalMs: event.intervalMs,
            repeating: true,
        });
        if (status !== GUI_TIMER_HOST_STATUS_OK && status !== GUI_TIMER_HOST_STATUS_UNSUPPORTED) {
            this.printGuiProtocolError(`GUI timer rejected: window ${event.windowId} is not active`);
        }
    }

    private applyGuiRuntimeTimerRequest(request: GuiRuntimeTimerRequest): number {
        if (
            !Number.isInteger(request.windowId)
            || request.windowId <= 0
            || !Number.isInteger(request.timerId)
            || request.timerId <= 0
            || !Number.isInteger(request.intervalMs)
            || request.intervalMs < 0
            || typeof request.repeating !== 'boolean'
        ) {
            return GUI_TIMER_HOST_STATUS_INVALID_ARGUMENT;
        }
        const key = this.guiRuntimeTimerKey(request.windowId, request.timerId);
        if (!this.guiRuntimeInputActive) {
            this.clearGuiRuntimeTimer(key);
            return GUI_TIMER_HOST_STATUS_UNSUPPORTED;
        }
        if (!this.guiRuntimeInputWindowIds.has(request.windowId)) {
            this.clearGuiRuntimeTimer(key);
            return GUI_TIMER_HOST_STATUS_INVALID_ARGUMENT;
        }
        if (request.intervalMs === 0) {
            this.clearGuiRuntimeTimer(key);
            return GUI_TIMER_HOST_STATUS_OK;
        }
        const existing = this.guiRuntimeTimers.get(key);
        if (existing && existing.intervalMs === request.intervalMs && existing.repeating === request.repeating) {
            return GUI_TIMER_HOST_STATUS_OK;
        }
        this.clearGuiRuntimeTimer(key);
        const handle = request.repeating
            ? setInterval(() => this.queueGuiRuntimeTimerTick(key), request.intervalMs)
            : setTimeout(() => this.queueGuiRuntimeTimerTick(key), request.intervalMs);
        this.guiRuntimeTimers.set(key, {
            handle,
            windowId: request.windowId,
            timerId: request.timerId,
            intervalMs: request.intervalMs,
            repeating: request.repeating,
            tick: 0,
        });
        return GUI_TIMER_HOST_STATUS_OK;
    }

    private queueGuiRuntimeTimerTick(key: string) {
        const timer = this.guiRuntimeTimers.get(key);
        if (!timer) {
            return;
        }
        if (!this.guiRuntimeInputActive || !this.guiRuntimeInputWindowIds.has(timer.windowId)) {
            this.clearGuiRuntimeTimer(key);
            return;
        }
        const nextTick = timer.tick >= GUI_RUNTIME_TIMER_MAX_TICK ? 0 : timer.tick + 1;
        const event: GuiWebInputEvent = {
            kind: 'timer',
            windowId: timer.windowId,
            timerId: timer.timerId,
            tick: nextTick,
        };
        if (timer.repeating) {
            timer.tick = nextTick;
        } else {
            this.clearGuiRuntimeTimer(key);
        }
        this.handleGuiInputEvent(event);
    }

    private clearGuiRuntimeTimer(key: string) {
        const timer = this.guiRuntimeTimers.get(key);
        if (!timer) {
            return;
        }
        if (timer.repeating) {
            clearInterval(timer.handle);
        } else {
            clearTimeout(timer.handle);
        }
        this.guiRuntimeTimers.delete(key);
    }

    private clearGuiRuntimeTimers() {
        for (const key of this.guiRuntimeTimers.keys()) {
            this.clearGuiRuntimeTimer(key);
        }
    }

    private guiRuntimeTimerKey(windowId: number, timerId: number): string {
        return `${windowId}:${timerId}`;
    }

    private printGuiProtocolError(message: string) {
        if (typeof this.terminal.printError === 'function') {
            this.terminal.printError(message);
        } else {
            this.terminal.write(`${message}\n`);
        }
    }

    private persistCompileOutputs(outBase: string, outputs: Record<string, string | Uint8Array>) {
        if (outputs.wasm instanceof Uint8Array) {
            const wasmPath = this.outputPath(outBase, 'wasm');
            this.vfs.writeFile(wasmPath, outputs.wasm);
            this.terminal.print(`Generated ${wasmPath}`);
        }
        if (typeof outputs.wat === 'string') {
            const watPath = this.outputPath(outBase, 'wat');
            this.vfs.writeFile(watPath, outputs.wat);
            this.terminal.print(`Generated ${watPath}`);
        }
        if (typeof outputs['wat-min'] === 'string') {
            const watMinPath = this.outputPath(outBase, 'wat-min');
            this.vfs.writeFile(watMinPath, outputs['wat-min']);
            this.terminal.print(`Generated ${watMinPath}`);
        }
    }

    normalizeEmit(flagValue: any): string[] {
        const raw: string[] = [];
        if (typeof flagValue === 'string') {
            raw.push(flagValue);
        }
        if (Array.isArray(flagValue)) {
            raw.push(...flagValue.map((value) => String(value)));
        }
        if (raw.length === 0) {
            raw.push('wasm');
        }

        const expanded: string[] = [];
        for (const item of raw) {
            for (const part of item.split(',')) {
                const value = part.trim();
                if (!value) {
                    continue;
                }
                if (value === 'all') {
                    expanded.push('wasm', 'wat', 'wat-min');
                } else {
                    expanded.push(value);
                }
            }
        }

        const seen = new Set<string>();
        const normalized: string[] = [];
        for (const value of expanded) {
            if (!seen.has(value)) {
                seen.add(value);
                normalized.push(value);
            }
        }
        return normalized;
    }

    outputBaseFromArg(output: string): string {
        if (output.endsWith('.min.wat')) {
            return output.slice(0, -'.min.wat'.length);
        }
        if (output.endsWith('.wasm')) {
            return output.slice(0, -'.wasm'.length);
        }
        if (output.endsWith('.wat')) {
            return output.slice(0, -'.wat'.length);
        }
        return output;
    }

    outputPath(base: string, emit: 'wasm' | 'wat' | 'wat-min'): string {
        if (emit === 'wasm') {
            return `${base}.wasm`;
        }
        if (emit === 'wat') {
            return `${base}.wat`;
        }
        return `${base}.min.wat`;
    }

    parseFlags(args: string[]) {
        const flags: Record<string, string | boolean> = {};
        const positional: string[] = [];

        for (let index = 0; index < args.length; index++) {
            const token = args[index];
            if (token.startsWith('-')) {
                const eqIndex = token.indexOf('=');
                if (eqIndex !== -1) {
                    const key = token.slice(0, eqIndex);
                    const rawValue = token.slice(eqIndex + 1);
                    if (rawValue === '' || rawValue === 'true') {
                        flags[key] = true;
                    } else if (rawValue === 'false') {
                        flags[key] = false;
                    } else {
                        flags[key] = rawValue;
                    }
                    continue;
                }

                if (index + 1 < args.length && !args[index + 1].startsWith('-')) {
                    flags[token] = args[index + 1];
                    index++;
                } else {
                    flags[token] = true;
                }
            } else {
                positional.push(token);
            }
        }

        return { flags, positional };
    }

    interrupt(options: InterruptOptions = {}) {
        if (!this.cancelProcess) return;
        this.cancelProcess();
        this.stdin = null;
        if (options.report !== false) this.terminal.printError('\nProcess interrupted.');
    }

    dispose() {
        if (this.disposed) {
            return;
        }
        this.disposed = true;
        if (this.cancelProcess) {
            this.interrupt({ report: false });
        } else {
            this.closeGuiRuntimeWindows();
            this.clearGuiRuntimeTimers();
            this.guiRuntimeInputActive = false;
        }
        if (this.compilerWorker) {
            this.compilerWorker.terminate();
            this.compilerWorker = null;
            this.compilerWorkerAssetKey = null;
        }
        this.executionWorkers.detach();
        unregisterGuiWebInputEventListener(this.guiInputListener);
    }

    private closeGuiRuntimeWindow(message: GuiWindowCloseMessage) {
        let status = GUI_VIDEO_MEMORY_HOST_STATUS_BACKEND_FAILURE;
        try {
            if (!this.guiRuntimeInputActive) {
                status = GUI_VIDEO_MEMORY_HOST_STATUS_UNSUPPORTED;
                return;
            }
            const closed = this.guiRuntimeInputWindowIds.close(message.windowId, windowId =>
                closeGuiWebRuntimeHostFrameWindow({ windowId }).kind === 'ok');
            if (closed) {
                for (const [key, timer] of this.guiRuntimeTimers) {
                    if (timer.windowId === message.windowId) this.clearGuiRuntimeTimer(key);
                }
                status = GUI_VIDEO_MEMORY_HOST_STATUS_OK;
            }
        } finally {
            resolveGuiVideoMemoryHostAck(message.ack, status);
        }
    }

    private closeGuiRuntimeWindows() {
        this.guiRuntimeInputWindowIds.closeAll(windowId => {
            const closed = closeGuiWebRuntimeHostFrameWindow({ windowId });
            if (closed.kind === 'err') {
                this.printGuiProtocolError(`GUI window cleanup failed: ${closed.error.kind} ${closed.error.path}`);
            }
        });
    }

    handleStdin(text: string | null) {
        if (this.stdin) this.stdin.enqueue(text);
    }

    get isRunning() {
        return this.cancelProcess !== null;
    }

    renderTree(rootPath: string) {
        let normalizedRoot = rootPath;
        if (!normalizedRoot.startsWith('/')) {
            normalizedRoot = `/${normalizedRoot}`;
        }
        const results: string[] = [];
        results.push(normalizedRoot);

        const build = (path: string, prefix: string) => {
            const entries = this.vfs.listDir(path);
            for (let index = 0; index < entries.length; index++) {
                const entry = entries[index];
                const isLast = index === entries.length - 1;
                const fullPath = `${path.endsWith('/') ? path : `${path}/`}${entry}`;
                const isDir = this.vfs.isDir(fullPath);

                results.push(`${prefix}${isLast ? '└─ ' : '├─ '}${isDir ? `${entry}/` : entry}`);

                if (isDir) {
                    build(fullPath, `${prefix}${isLast ? '   ' : '│  '}`);
                }
            }
        };

        build(normalizedRoot, '');
        return results.join('\n');
    }
}

function guiVideoMemoryHostStatusFromRuntimeError(kind: string): number {
    if (kind === 'presenter-missing') {
        return GUI_VIDEO_MEMORY_HOST_STATUS_UNSUPPORTED;
    }
    if (kind === 'invalid-video-memory-frame' || kind === 'invalid-frame-state' || kind === 'invalid-install-target') {
        return GUI_VIDEO_MEMORY_HOST_STATUS_INVALID_ARGUMENT;
    }
    if (kind === 'video-memory-open-failed' || kind === 'video-memory-present-failed') {
        return GUI_VIDEO_MEMORY_HOST_STATUS_BACKEND_FAILURE;
    }
    return GUI_VIDEO_MEMORY_HOST_STATUS_BACKEND_FAILURE;
}
