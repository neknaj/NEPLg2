// 1 回の編集で得た検査結果をまとめて扱う。言語固有の構文やファイルシステムには依存しない。
export type Checked<T> =
    | { ok: true; value: T }
    | { ok: false; diagnostic: string };

export type InputUnit = {
    id: string;
    source: string;
    // 名前解決に使う入力と設定。見つからなかった候補が後から現れる場合も含める。
    dependencies: ReadonlyMap<string, string | undefined>;
    frontend: Frontend;
};

export interface Frontend {
    // コンパイラの版、出力対象、ビルド設定を変更した場合は別のインスタンスを用いる。
    check(input: Readonly<InputUnit>): Checked<Uint8Array> | Promise<Checked<Uint8Array>>;
}

type ValidUnit = { input: InputUnit; bytes: Uint8Array<ArrayBuffer> };
export type ChangedUnit = Pick<ValidUnit, "bytes"> & { id: string; slot: number };
export type CheckedBatch = {
    revision: number;
    base: number;
    count: number;
    changes: readonly ChangedUnit[];
};

export type Preparation =
    | { status: "ready"; batch: CheckedBatch }
    | { status: "failed"; revision: number; diagnostic: string }
    | { status: "obsolete"; revision: number };

function sameInput(a: InputUnit, b: InputUnit) {
    if (a.id !== b.id || a.frontend !== b.frontend || a.source !== b.source
        || a.dependencies.size !== b.dependencies.size) return false;
    for (const [name, source] of a.dependencies) {
        if (!b.dependencies.has(name) || b.dependencies.get(name) !== source) return false;
    }
    return true;
}

function snapshot(input: InputUnit): InputUnit {
    return { ...input, dependencies: new Map(input.dependencies) };
}

function change({ input, bytes }: ValidUnit, slot: number): ChangedUnit {
    return { id: input.id, slot, bytes: bytes.slice() };
}

// 独立に検査できる単位はフロントエンドが決める。結果は全件が検査を通過した版だけを公開する。
export class EditSession {
    #revision = 0;
    #published = 0;
    #valid: ValidUnit[] = [];
    #current: InputUnit[] = [];
    #job: Promise<Preparation> | undefined;
    #checks = 0;
    #skips = 0;

    get revision() { return this.#revision; }
    get counters() { return { checked: this.#checks, reused: this.#skips }; }

    // 同じ入力に対する実行要求は、進行中の検査または完了済みの結果を利用する。
    update(inputs: readonly InputUnit[]): Promise<Preparation> {
        if (this.#job && inputs.length === this.#current.length
            && inputs.every((input, index) => sameInput(this.#current[index], input))) return this.#job;
        const current = inputs.map(snapshot);
        this.#current = current;
        const revision = ++this.#revision;
        this.#job = Promise.resolve().then(() => this.#prepare(revision, current));
        return this.#job;
    }

    // 読み込みに失敗した版や編集中の版に、以前の実行可能コードを対応させない。
    invalidate() {
        this.#current = [];
        this.#job = undefined;
        return ++this.#revision;
    }

    // 新しく接続した実行環境には現在の版を一括で渡す。
    current(): CheckedBatch | null {
        if (this.#published === 0 || this.#published !== this.#revision) return null;
        return { revision: this.#published, base: 0, count: this.#valid.length, changes: this.#valid.map(change) };
    }

    async #prepare(revision: number, inputs: InputUnit[]): Promise<Preparation> {
        const stale = () => revision !== this.#revision;
        const obsolete = { status: "obsolete", revision } as const;
        if (stale()) return obsolete;
        const next: ValidUnit[] = [];
        const changes: ChangedUnit[] = [];
        const base = this.#published;
        if (!inputs.length || new Set(inputs.map(input => input.id)).size !== inputs.length) {
            return { status: "failed", revision, diagnostic: "Expected at least one function and distinct function IDs." };
        }
        for (const [slot, input] of inputs.entries()) {
            const old = this.#valid[slot];
            if (old && sameInput(old.input, input)) {
                ++this.#skips;
                next.push(old);
                continue;
            }
            try {
                ++this.#checks;
                const result = await input.frontend.check(snapshot(input));
                if (stale()) return obsolete;
                if (!result.ok) return { status: "failed", revision, diagnostic: result.diagnostic };
                const bytes = Uint8Array.from(result.value);
                if (!bytes.length) throw new Error("No executable code was produced.");
                const item = { input, bytes };
                next.push(item);
                changes.push(change(item, slot));
            } catch (error) {
                if (stale()) return obsolete;
                return { status: "failed", revision, diagnostic: String(error) };
            }
        }
        this.#valid = next;
        this.#published = revision;
        return { status: "ready", batch: { revision, base, count: inputs.length, changes } };
    }
}

// 新版の読み込みは非同期で行う。最新版の全関数が揃うまで現在の呼び出し先は変更しない。
export type LoadedFunction = (value: number) => number;
export type FunctionLoader = (bytes: Uint8Array<ArrayBuffer>) => Promise<LoadedFunction>;
type FunctionSet = {
    revision: number;
    ids: readonly string[];
    functions: readonly LoadedFunction[];
};

export class RunningProgram {
    #latest = 0;
    #active: FunctionSet | undefined;
    #staged: FunctionSet | undefined;
    #loading: Promise<void> = Promise.resolve();
    #load: FunctionLoader;
    #inFrame = false;
    #loads = 0;
    #failure: string | null = null;

    constructor(load: FunctionLoader) {
        this.#load = load;
    }

    get activeRevision() { return this.#active?.revision ?? 0; }
    get readyRevision() { return this.#failure === null && this.#staged?.revision === this.#latest ? this.#latest : 0; }
    get loads() { return this.#loads; }
    get failure() { return this.#failure; }

    pending(revision: number) {
        if (revision > this.#latest) {
            this.#latest = revision;
            this.#failure = null;
        }
    }

    reject(revision: number, diagnostic: string) {
        if (revision < this.#latest) return;
        this.pending(revision);
        this.#failure = diagnostic;
    }

    stage(batch: CheckedBatch): Promise<void> {
        if (batch.revision < this.#latest || (batch.revision === this.#latest && this.#failure !== null)) {
            return Promise.reject(new Error("Out-of-order code update."));
        }
        this.pending(batch.revision);
        // 中間の版をまだ表示していなくても、次の差分はその版を基準に復元する。
        const load = this.#loading.then(() => this.#loadBatch(batch));
        this.#loading = load.catch(error => this.reject(batch.revision, String(error)));
        return load;
    }

    async #loadBatch({ revision, base, count, changes }: CheckedBatch) {
        const previous = this.#staged;
        if (!Number.isSafeInteger(revision) || revision <= 0 || revision <= (previous?.revision ?? 0)) {
            throw new Error("Out-of-order code update.");
        }
        if (base !== 0 && base !== previous?.revision) throw new Error("Missing base revision.");
        if (!Number.isSafeInteger(count) || count <= 0 || (previous && count !== previous.ids.length)
            || (!base && changes.length !== count)) throw new Error("Function set changed. Restart the program.");
        const ids = base && previous ? previous.ids.slice() : [];
        const functions = base && previous ? previous.functions.slice() : [];
        const slots = new Set<number>();
        for (const { slot, id, bytes } of changes) {
            if (!Number.isInteger(slot) || slot < 0 || slot >= count || slots.has(slot)
                || id.length === 0 || (previous && previous.ids[slot] !== id)) {
                throw new Error("Incompatible function ID or slot. Restart the program.");
            }
            slots.add(slot);
            ids[slot] = id;
            ++this.#loads;
            functions[slot] = await this.#load(bytes);
        }
        if (new Set(ids).size !== count) throw new Error("Duplicate function ID.");
        this.#staged = { revision, ids: Object.freeze(ids), functions: Object.freeze(functions) };
    }

    // 一回の反復中は同じ配列を使う。実行を開始する場合は、最新版の検査と読み込みが必須である。
    frame<T>(run: (functions: readonly LoadedFunction[], revision: number) => T): T {
        if (this.#inFrame) throw new Error("A frame is already active.");
        if (this.readyRevision) this.#active = this.#staged;
        if (!this.#active) throw new Error(this.#failure ?? "The latest revision is not ready.");
        this.#inFrame = true;
        try {
            return run(this.#active.functions, this.#active.revision);
        } finally {
            this.#inFrame = false;
        }
    }
}

// インスタンス化に伴って利用者のコードを実行しないよう、検証済みのモジュールの
// セクション長をたどり、start セクションを含む関数を拒否する。
function rejectStartSection(bytes: Uint8Array) {
    let offset = 8;
    while (offset < bytes.length) {
        if (bytes[offset++] === 8) throw new Error("A reloadable function cannot have a start section.");
        let length = 0;
        let shift = 0;
        for (;;) {
            const byte = bytes[offset++];
            length += (byte & 127) * 2 ** shift;
            if (!(byte & 128)) break;
            shift += 7;
        }
        offset += length;
    }
}

// 署名の照合は Wasm のリンク時に行う。引数の個数だけでは i32 と f32 を判別できない。
// 検査中に利用者の関数を呼び出すことはない。
export function integerFunctionLoader(signature: WebAssembly.Module): FunctionLoader {
    return async bytes => {
        const module = await WebAssembly.compile(bytes);
        rejectStartSection(bytes);
        const exports = WebAssembly.Module.exports(module);
        if (WebAssembly.Module.imports(module).length || exports.length !== 1
            || exports[0].kind !== "function" || exports[0].name !== "main") {
            throw new Error("Expected a standalone function exporting main(i32) -> i32.");
        }
        const instance = new WebAssembly.Instance(module);
        const body = instance.exports.main as LoadedFunction;
        new WebAssembly.Instance(signature, { live: { body } });
        return body;
    };
}
