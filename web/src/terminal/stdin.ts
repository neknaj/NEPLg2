// Worker が次の fd_read を開始した時点で、共有領域を再利用できる。
// 先頭の i32 は未転送なら 0、EOF なら -1、それ以外は転送済みのバイト数を表す。
export class TerminalInput {
    readonly buffer: SharedArrayBuffer;
    private readonly length: Int32Array;
    private readonly bytes: Uint8Array;
    private readonly encoder = new TextEncoder();
    private readonly queue: Array<Uint8Array | null> = [];
    private offset = 0;
    private requested = false;

    constructor(capacity = 65536 - Int32Array.BYTES_PER_ELEMENT) {
        if (!Number.isSafeInteger(capacity) || capacity < 1) throw new RangeError('Invalid stdin capacity');
        this.buffer = new SharedArrayBuffer(capacity + Int32Array.BYTES_PER_ELEMENT);
        this.length = new Int32Array(this.buffer, 0, 1);
        this.bytes = new Uint8Array(this.buffer, Int32Array.BYTES_PER_ELEMENT);
    }

    enqueue(text: string | null) {
        if (text === '') return;
        this.queue.push(text === null ? null : this.encoder.encode(text));
        this.transfer();
    }

    request() {
        this.requested = true;
        this.transfer();
    }

    private transfer() {
        if (!this.requested || !this.queue.length || Atomics.load(this.length, 0) !== 0) return;
        const item = this.queue[0];
        let size = -1;
        if (item !== null) {
            size = Math.min(item.length - this.offset, this.bytes.length);
            this.bytes.set(item.subarray(this.offset, this.offset + size));
            this.offset += size;
        }
        if (item === null || this.offset === item.length) {
            this.queue.shift();
            this.offset = 0;
        }
        this.requested = false;
        Atomics.store(this.length, 0, size);
        Atomics.notify(this.length, 0);
    }
}
