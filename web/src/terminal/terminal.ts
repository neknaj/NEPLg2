import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import { UnicodeGraphemesAddon } from '@xterm/addon-unicode-graphemes';
import type { VFS } from '../runtime/vfs.js';
import { InputLine } from './input-line.js';
import { Shell, type ShellOptions } from './shell.js';

export interface Span {
    text: string;
    color?: string;
    bg?: string;
}

const reset = '\x1b[0m';
const prompt = '\x1b[38;2;234;94;0m[\x1b[97mnepl\x1b[38;2;234;94;0m][\x1b[32m/\x1b[38;2;234;94;0m]> ' + reset;
const save = '\x1b7';
const restore = '\x1b8';
const eraseInput = restore + '\x1b[J';

function color(code: number, value?: string): string {
    if (!value || !/^#[0-9a-f]{6}$/i.test(value)) return '';
    const rgb = Number.parseInt(value.slice(1), 16);
    return '\x1b[' + code + ';2;' + (rgb >> 16) + ';' + ((rgb >> 8) & 255) + ';' + (rgb & 255) + 'm';
}

function styledLine(spans: Span[]): string {
    return spans.map(span => color(38, span.color) + color(48, span.bg) + span.text + reset).join('');
}

function terminalTheme(light: boolean) {
    return light ? {
        background: '#ffffff', foreground: '#151515', cursor: '#a64a00',
        selectionBackground: '#cdeaff', red: '#aa2030', green: '#006620', yellow: '#805000',
        blue: '#005980', magenta: '#6c3893', cyan: '#006468', white: '#333333', brightWhite: '#151515',
    } : {
        background: '#000000', foreground: '#eeeeee', cursor: '#ffa500',
        selectionBackground: '#123345', red: '#ff7b72', green: '#7ee787', yellow: '#d29922',
        blue: '#9cdbff', magenta: '#bc8cff', cyan: '#39c5cf', white: '#eeeeee',
    };
}

export type CommandOrigin = 'terminal' | 'run-button';

export class PlaygroundTerminal {
    readonly shell: Shell;
    readonly screen: Terminal;
    private readonly host: HTMLElement;
    private readonly fit = new FitAddon();
    private readonly line = new InputLine();
    private readonly observer: ResizeObserver;
    private opened = false;
    private disposed = false;
    private executing: CommandOrigin | null = null;
    private nextRun?: string;
    private pendingResize: string[] | undefined;

    constructor(host: HTMLElement, options: ShellOptions & { vfs: VFS }) {
        this.host = host;
        this.screen = new Terminal({
            allowProposedApi: true,
            // WASI の出力には PTY による ONLCR 変換がない。単独の CR は行頭復帰として扱う。
            convertEol: true,
            reflowCursorLine: true,
            cursorBlink: true,
            cursorStyle: 'bar',
            cursorInactiveStyle: 'outline',
            fontSize: 14,
            fontFamily: '"HackGenConsoleNF", "JetBrains Mono", Consolas, monospace',
            lineHeight: 1.2,
            scrollback: 5000,
            minimumContrastRatio: 4.5,
            theme: terminalTheme(document.documentElement.dataset.theme === 'light'),
        });
        this.screen.loadAddon(this.fit);
        this.screen.loadAddon(new UnicodeGraphemesAddon());
        this.shell = new Shell(this, options.vfs, options);
        this.screen.onData(data => this.onData(data));
        this.observer = new ResizeObserver(() => this.resize());
        this.observer.observe(host);
        void document.fonts.ready.then(() => this.resize());
    }

    resize() {
        if (this.disposed || !this.host.isConnected || !this.host.clientWidth || !this.host.clientHeight) return;
        if (!this.opened) {
            this.opened = true;
            this.screen.open(this.host);
            this.fit.fit();
            this.emit('\x1b[34mNEPLg2 Playground' + reset + "   Type 'help' for commands.\r\n" + prompt);
            return;
        }
        const size = this.fit.proposeDimensions();
        if (!size || this.pendingResize || (size.cols === this.screen.cols && size.rows === this.screen.rows)) return;
        if (!this.line.text) {
            this.fit.fit();
            return;
        }
        // 折り返しで保存済みのカーソル位置も移動するため、入力行を除いてから端末の寸法を変更する。
        const pending = [this.editingText()];
        this.pendingResize = pending;
        this.screen.write(eraseInput, () => {
            if (this.disposed) return;
            this.fit.fit();
            this.pendingResize = undefined;
            this.screen.write(pending.join(''));
        });
    }

    private emit(text: string) {
        if (this.disposed) return;
        if (this.pendingResize) this.pendingResize.push(text);
        else this.screen.write(text);
    }

    setTheme(light: boolean) {
        this.screen.options.theme = terminalTheme(light);
    }

    setFontSize(size: number) {
        this.screen.options.fontSize = size;
        this.resize();
    }

    focus() {
        this.resize();
        this.screen.focus();
    }

    blur() {
        this.screen.blur();
    }

    // 入力欄の開始位置は端末自身に記録させる。全角文字の桁数と折り返しの判定を描画側に統一する。
    private editingText(): string {
        if (!this.line.text) return '';
        const position = this.line.cursor === this.line.text.length ? '' : restore + this.line.prefix;
        return save + this.line.text + position;
    }

    private edit(change: () => void) {
        const erase = this.line.text ? eraseInput : '';
        change();
        this.emit(erase + this.editingText());
    }

    write(text: string) {
        if (this.disposed || !text) return;
        this.emit(this.line.text ? eraseInput + text + this.editingText() : text);
    }

    print(content: string | Span[]) {
        const text = typeof content === 'string' ? content : styledLine(content);
        this.write(text.endsWith('\n') ? text : text + '\n');
    }

    printError(text: string) {
        this.print([{ text, color: '#ff7b72' }]);
    }

    printWarning(text: string) {
        this.print([{ text, color: '#e3b341' }]);
    }

    clear() {
        this.emit('\x1b[2J\x1b[3J\x1b[H' + (this.executing ? '' : prompt) + this.editingText());
    }

    async copyAll() {
        const buffer = this.screen.buffer.active;
        let text = '';
        for (let i = 0; i <= buffer.baseY + buffer.cursorY; i++) {
            const row = buffer.getLine(i);
            if (row) text += (i && !row.isWrapped ? '\n' : '') + row.translateToString(true);
        }
        await navigator.clipboard.writeText(text);
    }


    private onData(data: string) {
        switch (data) {
            case '\r':
            case '\n':
                void this.submit();
                return;
            case '\x03':
                if (this.line.text) this.emit(eraseInput + this.line.take());
                this.emit('^C\r\n');
                if (this.executing) this.shell.interrupt({ report: false });
                else this.emit(prompt);
                return;
            case '\x04':
                if (this.executing) {
                    // 行の途中の EOF は、改行を加えずにそれまでの入力を渡す。
                    const input = this.line.take();
                    if (input) this.emit(eraseInput + input);
                    this.shell.handleStdin(input || null);
                } else {
                    this.edit(() => this.line.delete());
                }
                return;
            case '\x0c':
                this.clear();
                return;
            case '\x7f':
            case '\b':
                return this.edit(() => this.line.backspace());
            case '\x1b[3~':
                return this.edit(() => this.line.delete());
            case '\x02':
            case '\x1b[D':
            case '\x1bOD':
                return this.edit(() => this.line.left());
            case '\x06':
            case '\x1b[C':
            case '\x1bOC':
                return this.edit(() => this.line.right());
            case '\x01':
            case '\x1b[H':
            case '\x1bOH':
            case '\x1b[1~':
                return this.edit(() => this.line.home());
            case '\x05':
            case '\x1b[F':
            case '\x1bOF':
            case '\x1b[4~':
                return this.edit(() => this.line.end());
            case '\x15':
                return this.edit(() => this.line.eraseToStart());
            case '\x0b':
                return this.edit(() => this.line.eraseToEnd());
            case '\x10':
            case '\x1b[A':
            case '\x1bOA':
                if (!this.executing) this.edit(() => this.line.recall(this.shell.history, -1));
                return;
            case '\x0e':
            case '\x1b[B':
            case '\x1bOB':
                if (!this.executing) this.edit(() => this.line.recall(this.shell.history, 1));
                return;
        }
        if (data.startsWith('\x1b[200~') && data.endsWith('\x1b[201~')) {
            data = data.slice(6, -6);
        } else if (data.startsWith('\x1b')) {
            return;
        }
        // 貼り付けたコマンドは Enter を押して確定する。実行中のプログラムには行ごとに渡す。
        const text = data.replace(/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/g, '').replace(/\r\n?/g, '\n');
        const lines = this.executing ? text.split('\n') : [text.replaceAll('\n', ' ')];
        for (let index = 0; index < lines.length; ++index) {
            if (index) void this.submit();
            if (lines[index]) this.edit(() => this.line.insert(lines[index]));
        }
    }

    executeCommand(command: string, origin: CommandOrigin = 'terminal') {
        if (this.disposed) return;
        if (this.executing) {
            if (origin !== 'run-button') return;
            if (this.executing !== 'run-button') {
                this.printWarning('A command is still running. Stop it before using Run.');
                return;
            }
            // 旧プロセスが GUI、タイマー、標準入力を解放してから、最後の Run 要求だけを処理する。
            this.nextRun = command;
            this.shell.interrupt({ report: false });
            return;
        }
        this.edit(() => {
            this.line.take();
            this.line.insert(command);
        });
        void this.submit(origin);
    }

    private async submit(origin: CommandOrigin = 'terminal') {
        const command = this.line.take();
        this.emit((command ? eraseInput : '') + command + '\r\n');
        if (this.executing) {
            this.shell.handleStdin(command + '\n');
            return;
        }
        this.executing = origin;
        try {
            await this.shell.executeLine(command);
        } finally {
            this.executing = null;
            this.write(reset + '\x1b[?25h' + prompt);
            const next = this.nextRun;
            this.nextRun = undefined;
            if (next && !this.disposed) this.executeCommand(next, 'run-button');
        }
    }

    dispose() {
        if (this.disposed) return;
        this.disposed = true;
        this.observer.disconnect();
        this.shell.dispose();
        this.screen.dispose();
    }
}
