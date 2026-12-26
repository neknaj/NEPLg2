import { VFS } from './vfs.js';

/** WASI の明示的な終了を Wasm のトラップと区別する。 */
export class WasiExit {
    constructor(readonly code: number) {}
}

export abstract class WASI {
    args: string[];
    env: Map<string, string>;
    vfs: VFS;
    imports: any;
    memory: WebAssembly.Memory | null;

    constructor(args: string[], env: Map<string, string>, vfs: VFS) {
        this.args = args;
        this.env = env;
        this.vfs = vfs;
        this.imports = {
            wasi_snapshot_preview1: {
                fd_write: this.fd_write.bind(this),
                fd_read: this.fd_read.bind(this),
                fd_close: () => 0,
                fd_seek: () => 0,
                fd_fdstat_get: this.fd_fdstat_get.bind(this),
                environ_get: this.environ_get.bind(this),
                environ_sizes_get: this.environ_sizes_get.bind(this),
                args_get: this.args_get.bind(this),
                args_sizes_get: this.args_sizes_get.bind(this),
                proc_exit: this.proc_exit.bind(this),
                clock_time_get: () => 0, // Mock
                random_get: (bufPtr: number, bufLen: number) => {
                    if (!this.memory) return 5;
                    const mem = new Uint8Array(this.memory.buffer);
                    for (let i = 0; i < bufLen; i++) {
                        mem[bufPtr + i] = Math.floor(Math.random() * 256);
                    }
                    return 0;
                }
            }
        };
        this.memory = null;
    }

    setMemory(memory: WebAssembly.Memory) {
        this.memory = memory;
    }

    // System Calls

    abstract fd_write(fd: number, iovs: number, iovs_len: number, nwritten: number): number;

    abstract fd_read(fd: number, iovs: number, iovs_len: number, nread: number): number;

    fd_fdstat_get(fd: number, stat: number): number {
        // Mock
        return 0;
    }

    // Args & Env
    args_sizes_get(argc: number, argv_buf_size: number): number {
        if (!this.memory) return 5;
        const view = new DataView(this.memory.buffer);
        view.setUint32(argc, this.args.length, true);
        const size = this.args.reduce((acc, arg) => acc + new TextEncoder().encode(arg).length + 1, 0);
        view.setUint32(argv_buf_size, size, true);
        return 0;
    }

    args_get(argv: number, argv_buf: number): number {
        if (!this.memory) return 5;
        const view = new DataView(this.memory.buffer);
        const memory = new Uint8Array(this.memory.buffer);
        let currentPtr = argv_buf;

        for (let i = 0; i < this.args.length; i++) {
            view.setUint32(argv + i * 4, currentPtr, true);
            const arg = new TextEncoder().encode(this.args[i]);
            memory.set(arg, currentPtr);
            memory[currentPtr + arg.length] = 0; // null terminator
            currentPtr += arg.length + 1;
        }
        return 0;
    }

    environ_sizes_get(count: number, buf_size: number): number {
        if (!this.memory) return 5;
        const view = new DataView(this.memory.buffer);
        view.setUint32(count, 0, true);
        view.setUint32(buf_size, 0, true);
        return 0;
    }

    environ_get(environ: number, environ_buf: number): number {
        return 0;
    }

    proc_exit(rval: number) {
        throw new WasiExit(rval);
    }
}
