// ゲストのウィンドウ番号は実行ごとに独立する。表示と入力の境界でページ内の番号に対応付ける。
const inUse = new Set<number>();

export class GuiWindowIds {
    private readonly hostByGuest = new Map<number, number>();
    private readonly guestByHost = new Map<number, number>();

    has(guest: number) {
        return this.hostByGuest.has(guest);
    }

    guestId(host: number) {
        return this.guestByHost.get(host);
    }

    present<T extends { kind: 'ok' | 'err' }>(guest: number, show: (host: number) => T): T {
        const current = this.hostByGuest.get(guest);
        if (current !== undefined) return show(current);
        let host = guest;
        if (inUse.has(host)) {
            host = 1;
            while (inUse.has(host)) host++;
        }
        // 初回の描画が失敗した場合も、予約した番号は再利用可能にする。
        inUse.add(host);
        try {
            const result = show(host);
            if (result.kind === 'ok') {
                this.hostByGuest.set(guest, host);
                this.guestByHost.set(host, guest);
            }
            return result;
        } finally {
            if (!this.guestByHost.has(host)) inUse.delete(host);
        }
    }

    close(guest: number, release: (host: number) => boolean): boolean {
        const host = this.hostByGuest.get(guest);
        // 表示前に解放した場合、ページには対応するウィンドウが存在しない。
        if (host === undefined) return true;
        if (!release(host)) return false;
        this.hostByGuest.delete(guest);
        this.guestByHost.delete(host);
        inUse.delete(host);
        return true;
    }

    closeAll(close: (host: number) => void) {
        for (const host of this.guestByHost.keys()) {
            close(host);
            inUse.delete(host);
        }
        this.hostByGuest.clear();
        this.guestByHost.clear();
    }
}
