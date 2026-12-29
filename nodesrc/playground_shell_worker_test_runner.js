#!/usr/bin/env node

const assert = require('node:assert/strict');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

async function loadModules() {
    const shellModulePath = path.resolve(__dirname, '..', 'web', 'dist_ts', 'terminal', 'shell.js');
    const vfsModulePath = path.resolve(__dirname, '..', 'web', 'dist_ts', 'runtime', 'vfs.js');
    const compilerAssetsPath = path.resolve(__dirname, '..', 'web', 'dist_ts', 'runtime', 'compiler-assets.js');
    const [shellModule, vfsModule, compilerAssetsModule] = await Promise.all([
        import(pathToFileURL(shellModulePath).href),
        import(pathToFileURL(vfsModulePath).href),
        import(pathToFileURL(compilerAssetsPath).href),
    ]);
    return { Shell: shellModule.Shell, VFS: vfsModule.VFS, compilerAssetsModule };
}

function createTerminalStub() {
    return {
        printed: [],
        written: [],
        errors: [],
        print(value) {
            this.printed.push(value);
        },
        write(value) {
            this.written.push(value);
        },
        printError(value) {
            this.errors.push(value);
        },
        clear() {},
    };
}

class FakeWorker {
    static instances = [];
    static executeResponses = [];

    constructor() {
        this.onmessage = null;
        this.onerror = null;
        this.terminated = false;
        this.messages = [];
        FakeWorker.instances.push(this);
    }

    postMessage(message) {
        this.messages.push(message);
        queueMicrotask(() => {
            if (message.type === 'execute-neplg2') {
                const scripted = FakeWorker.executeResponses.shift();
                if (scripted?.type === 'error') {
                    this.onmessage?.({ data: scripted });
                    return;
                }
                this.onmessage?.({
                    data: {
                        type: 'compile_result',
                        outputs: {
                            wasm: new Uint8Array([0, 97, 115, 109]),
                            wat: '(module)',
                        },
                    },
                });
                this.onmessage?.({ data: { type: 'exit', code: 0 } });
                return;
            }
            if (message.type === 'run-wasm') {
                this.onmessage?.({
                    data: {
                        type: 'stdout',
                        fd: 1,
                        data: Array.from(new TextEncoder().encode('ok\n')),
                    },
                });
                this.onmessage?.({ data: { type: 'exit', code: 0 } });
            }
        });
    }

    terminate() {
        this.terminated = true;
    }
}

async function runShellWorkerRegression() {
    const { Shell, VFS, compilerAssetsModule } = await loadModules();
    const { executionFiles } = await import(pathToFileURL(
        path.join(__dirname, '../web/dist_ts/runtime/execution-worker.js'),
    ).href);
    const compilerWorkers = () => FakeWorker.instances.filter(worker => worker.messages[0]?.type === 'execute-neplg2');
    function pendingRuntime() {
        const pending = FakeWorker.instances.filter(worker =>
            !worker.terminated && worker.messages[0]?.type === 'prepare-files');
        assert.equal(pending.length, 1);
        assert.equal(pending[0].messages.length, 1);
        return pending[0];
    }
    function executed(worker) {
        assert.equal(worker.terminated, true);
        assert.deepEqual(worker.messages.map(message => message.type), ['prepare-files', 'run-wasm']);
        const [prepare, request] = worker.messages;
        assert.equal(request.vfsData['/stdlib/std/io.nepl'], null);
        return { request, files: executionFiles(request.vfsData, prepare.files) };
    }
    const originalWorker = global.Worker;
    const originalWindow = global.window;
    const originalDocument = global.document;

    try {
        global.Worker = FakeWorker;
        global.window = {
            NEPLg2CompilerAssets: {
                moduleUrl: 'https://example.invalid/nepl-web.js',
                wasmUrl: 'https://example.invalid/nepl-web_bg.wasm',
            },
            wasmBindings: {
                compile_outputs_with_vfs() {
                    throw new Error('main-thread compile path must not be used');
                },
            },
        };
        global.document = {
            querySelector() {
                return null;
            },
        };

        const terminal = createTerminalStub();
        const vfs = new VFS();
        vfs.writeFile('/examples/demo.nepl', 'print "demo"\n');
        vfs.writeFile('/stdlib/std/io.nepl', 'fn io', { force: true });
        vfs.setReadOnly('/stdlib/std/io.nepl', true);
        vfs.writeFile('/data/input.txt', 'runtime data\n');
        vfs.writeFile('/out/cache.bin', new Uint8Array([1, 2, 3]));
        let runtimeSnapshots = 0;
        const serialize = vfs.serialize.bind(vfs);
        vfs.serialize = () => {
            runtimeSnapshots++;
            return serialize();
        };
        const shell = new Shell(terminal, vfs);
        const firstRuntime = pendingRuntime();
        assert.deepEqual({ ...firstRuntime.messages[0].files }, { '/stdlib/std/io.nepl': 'fn io' });

        const compilerAssets = compilerAssetsModule.resolveCompilerAssets(global.window, global.document);
        assert.deepEqual(compilerAssets, global.window.NEPLg2CompilerAssets);

        const buildResult = await shell.cmdNeplg2(['build', '-i', '/examples/demo.nepl', '--emit', 'wasm,wat']);
        assert.equal(buildResult, 'Build complete.');
        assert.equal(compilerWorkers().length, 1);
        const [compiler] = compilerWorkers();
        assert.equal(compiler.messages[0].type, 'execute-neplg2');
        assert.equal(compiler.messages[0].compilerMode, 'rust');
        assert.equal(compiler.messages[0].compiler.moduleUrl, global.window.NEPLg2CompilerAssets.moduleUrl);
        assert.deepEqual(compiler.messages[0].compileVfsData, {
            '/examples/demo.nepl': 'print "demo"\n',
        });
        assert.equal(compiler.messages[0].runAfterBuild, false);
        assert.deepEqual(compiler.messages[0].runtimeVfsData, {});
        assert.equal(runtimeSnapshots, 0);
        assert.ok(vfs.readFile('/out.wasm') instanceof Uint8Array);
        assert.equal(vfs.readFile('/out.wat'), '(module)');
        assert.equal(compiler.terminated, false);

        const secondBuildResult = await shell.cmdNeplg2(['build', '-i', '/examples/demo.nepl', '--emit', 'wasm']);
        assert.equal(secondBuildResult, 'Build complete.');
        assert.equal(compilerWorkers().length, 1);
        assert.equal(compiler.messages[1].type, 'execute-neplg2');
        assert.equal(compiler.messages[1].compilerMode, 'rust');

        const selfhostBuildResult = await shell.cmdNeplg2(['build', '-i', '/examples/demo.nepl', '--compiler', 'selfhost']);
        assert.equal(selfhostBuildResult, 'Build complete.');
        assert.equal(compilerWorkers().length, 1);
        assert.equal(compiler.messages[2].type, 'execute-neplg2');
        assert.equal(compiler.messages[2].compilerMode, 'selfhost');
        assert.equal(runtimeSnapshots, 0);

        const runResult = await shell.cmdWasmi(['/out.wasm']);
        assert.equal(runResult, null);
        const first = executed(firstRuntime);
        const secondRuntime = pendingRuntime();

        const compileAndRunResult = await shell.cmdNeplg2(['run', '-i', '/examples/demo.nepl']);
        assert.equal(compileAndRunResult, null);
        assert.equal(compiler.messages[3].type, 'execute-neplg2');
        assert.equal(compiler.messages[3].compilerMode, 'rust');
        assert.equal(compiler.messages[3].runAfterBuild, false);
        const second = executed(secondRuntime);
        assert.equal(terminal.written.join(''), 'ok\nok\n');
        assert.equal(runtimeSnapshots, 2);
        function verifyRuntimeFiles(files) {
            assert.equal(files['/data/input.txt'], 'runtime data\n');
            assert.equal(files['/stdlib/std/io.nepl'], 'fn io');
            assert.deepEqual(Array.from(files['/out/cache.bin']), [1, 2, 3]);
            assert.deepEqual(files['/out.wasm'], vfs.readFile('/out.wasm'));
        }
        verifyRuntimeFiles(first.files);
        verifyRuntimeFiles(second.files);

        const { trackPreparation } = await import(pathToFileURL(
            path.join(__dirname, '../web/dist_ts/runtime/prepared-run.js'),
        ).href);
        const entry = '/examples/demo.nepl';
        const text = '#entry main\n#target core\n#no_prelude\nfn main %fn void i32 \\void: 23\n';
        const wasm = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0);
        const prepared = { wasm, module: new WebAssembly.Module(wasm) };
        shell.editor = { getPath: () => entry, getText: () => text, getEditable: () => true };
        const input = { path: entry, text, compiler: compilerAssets, vfsSnapshot: { ...vfs.serializeForCompile(), [entry]: text } };
        trackPreparation(vfs, input, Promise.resolve({ prepared }));
        const compileCount = compiler.messages.length;
        assert.notEqual(vfs.readFile(entry), text);
        assert.equal(await shell.cmdNeplg2(['build', '-i', entry]), 'Build complete.');
        assert.equal(compiler.messages.length, compileCount);
        assert.equal(runtimeSnapshots, 2);
        assert.equal(vfs.readFile(entry), text);
        assert.deepEqual(vfs.readFile('/out.wasm'), wasm);
        assert.notStrictEqual(vfs.readFile('/out.wasm'), wasm);
        const preparedRuntime = pendingRuntime();
        assert.equal(await shell.cmdNeplg2(['run', '-i', entry]), null);
        const { request: runtime, files } = executed(preparedRuntime);
        assert.equal(compiler.messages.length, compileCount);
        assert.equal(runtimeSnapshots, 3);
        assert.equal(runtime.type, 'run-wasm');
        assert.equal(runtime.bin, prepared.module);
        assert.equal(files[entry], text);
        verifyRuntimeFiles(files);
        vfs.writeFile('/examples/other.nepl', '#no_prelude\n');
        assert.equal(await shell.cmdNeplg2(['build', '-i', entry]), 'Build complete.');
        assert.equal(compiler.messages.length, compileCount + 1);
        assert.equal(compiler.messages.at(-1).compileVfsData[entry], text);
        assert.equal(runtimeSnapshots, 3);

        const unused = pendingRuntime();
        shell.dispose();
        assert.equal(compiler.terminated, true);
        assert.equal(unused.terminated, true);

        const initRecoveryStart = compilerWorkers().length;
        const initRecoveryTerminal = createTerminalStub();
        const initRecoveryVfs = new VFS();
        initRecoveryVfs.writeFile('/examples/recover.nepl', 'print "recover"\n');
        const initRecoveryShell = new Shell(initRecoveryTerminal, initRecoveryVfs);
        FakeWorker.executeResponses.push({
            type: 'error',
            message: 'compiler initialization failed: transient asset load failure',
            phase: 'compiler-init',
            recoverable: false,
        });
        const initFailureResult = await initRecoveryShell.cmdNeplg2(['build', '-i', '/examples/recover.nepl', '--emit', 'wasm']);
        assert.match(initFailureResult, /Compilation Failed: compiler initialization failed/);
        assert.equal(compilerWorkers()[initRecoveryStart].terminated, true);
        const initRetryResult = await initRecoveryShell.cmdNeplg2(['build', '-i', '/examples/recover.nepl', '--emit', 'wasm']);
        assert.equal(initRetryResult, 'Build complete.');
        assert.equal(compilerWorkers().length, initRecoveryStart + 2);
        assert.equal(compilerWorkers()[initRecoveryStart + 1].messages[0].type, 'execute-neplg2');

        initRecoveryShell.dispose();
        const compileRecoveryStart = compilerWorkers().length;
        const compileRecoveryTerminal = createTerminalStub();
        const compileRecoveryVfs = new VFS();
        compileRecoveryVfs.writeFile('/examples/compile-error.nepl', 'missing_symbol\n');
        const compileRecoveryShell = new Shell(compileRecoveryTerminal, compileRecoveryVfs);
        FakeWorker.executeResponses.push({
            type: 'error',
            message: 'undefined identifier',
            phase: 'compile',
            recoverable: true,
        });
        const compileFailureResult = await compileRecoveryShell.cmdNeplg2(['build', '-i', '/examples/compile-error.nepl', '--emit', 'wasm']);
        assert.match(compileFailureResult, /Compilation Failed: undefined identifier/);
        assert.equal(compilerWorkers()[compileRecoveryStart].terminated, false);
        const compileRetryResult = await compileRecoveryShell.cmdNeplg2(['build', '-i', '/examples/compile-error.nepl', '--emit', 'wasm']);
        assert.equal(compileRetryResult, 'Build complete.');
        assert.equal(compilerWorkers().length, compileRecoveryStart + 1);
        assert.equal(compilerWorkers()[compileRecoveryStart].messages[1].type, 'execute-neplg2');

        compileRecoveryShell.dispose();
        assert.ok(FakeWorker.instances.every(worker => worker.terminated));

        return {
            ok: true,
            checks: [
                'compiler asset urls resolve from the explicit window snapshot',
                'neplg2 build uses the worker compile protocol instead of main-thread bindings',
                'compile worker requests separate source overlay from runtime VFS state',
                'runtime preparation only receives read-only text and execution receives the latest files',
                'disposing the shell releases the standby and compiler workers',
                'build and run share matching prepared Wasm with unsaved source',
                'compile requests carry an explicit rust/selfhost compiler mode',
                'neplg2 build reuses one compiler worker across compile requests',
                'neplg2 run compiles through the persistent worker and executes through an ephemeral runtime worker',
                'compile outputs are written back to the VFS on the main thread',
                'wasmi execution also uses the worker protocol and streams stdout',
                'compiler initialization failure discards the persistent compiler worker',
                'recoverable compile errors keep the persistent compiler worker reusable',
            ],
        };
    } finally {
        global.Worker = originalWorker;
        global.window = originalWindow;
        global.document = originalDocument;
        FakeWorker.instances.length = 0;
        FakeWorker.executeResponses.length = 0;
    }
}

if (require.main === module) {
    runShellWorkerRegression()
        .then((result) => process.stdout.write(JSON.stringify(result, null, 2) + '\n'))
        .catch((error) => {
            console.error(error && error.stack ? error.stack : String(error));
            process.exit(1);
        });
}

module.exports = {
    runShellWorkerRegression,
};
