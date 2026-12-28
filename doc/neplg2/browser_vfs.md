# Web 版 VFS の保存先

[BrowserVfs](../../web/src/runtime/browser-vfs.ts) は保存先と領域名を指定して開く。各操作の対象はその領域の相対パスである。
[Playground の VFS](../../web/src/runtime/vfs.ts) は編集中のファイル、配布した標準ライブラリ、実行用のデータをメモリに保持する。
ブラウザ用の保存 API はこの VFS を自動で列挙、保存、復元しない。編集中の文書とモジュール解決に使うファイルは呼び出し側が明示して選ぶ。

| 保存先 | 保存単位 | 開き直したときの状態 |
|---|---|---|
| `memory` | 領域ごとに独立したメモリ上のバイト列 | 常に空である。ビルド中の一時領域に使う |
| `indexedDB` | `neplg2-vfs` データベースの `entries` に格納した `Uint8Array` | 同じオリジンと領域名のデータを利用する |
| `localStorage` | ファイル単位の Base64 文字列 | 同じオリジンと領域名の小規模なデータを利用する |

## 保存と復元

`memory` だけを開く場合はブラウザの永続ストレージへ接続しない。
次の例ではビルド中に必要な入力を一度読み込み、生成物を含む作業途中の変更をメモリ内に限定する。

```ts
import { BrowserVfs } from "./runtime/browser-vfs.js";

const documents = await BrowserVfs.open("indexedDB", "project");
const build = await BrowserVfs.open("memory", "build");
try {
    const source = await documents.read("main.nepl");
    await build.write("main.nepl", source);
    const text = await build.readText("main.nepl");
    // コンパイラに text を渡し、生成物は build に書き込む。
} finally {
    build.close();
    documents.close();
}
```

`write` は本文を `Uint8Array` または文字列で受け取る。書き込みの完了を待ってから保存済みと表示する。
`read` は呼び出し側が所有する `Uint8Array` を返す。空ファイルは長さ 0、欠落したパスは `NotFound` となる。
`readText` は UTF-8 を検査し、先頭の BOM と改行を保持する。不正なバイト列の診断は `InvalidUtf8` である。

NEPL の `ByteBuf` を受け渡す境界では、実際の本文に対応する範囲だけを `Uint8Array` で渡す。
`write` は呼び出し中に入力を複製するため、呼び出し元は最初の待機中にも Wasm の領域を再利用できる。
読み込みでは、ホストが `read` の完了を待ち、受け取り側に確保したバイト列へ本文を複製する。
Wasm メモリの拡張後は新しいバッファから転送先を取得する。
このアダプターの非同期操作は JavaScript 側で完了させる。NEPL の同期関数に `Promise` やブラウザの接続を渡さない。

## NEPL からの利用

[ホスト](../../web/src/runtime/browser-vfs/host.ts)は実行ごとに `BrowserVfs` と権限を選ぶ。
`read` は読み取りだけを、`read-write` は読み取りと全量の書き込みを許可する。
通常の Playground の実行では接続を付与しない。ホストが保存領域を開き、[Worker](../../web/src/runtime/worker.ts) の
`run-wasm` または `execute-neplg2` に専用の `MessagePort` を渡した場合だけ、NEPL から操作できる。
次の例では、`worker` を一つの要求に専用とし、`request` にプログラムと引数を渡す。

```ts
import { grantBrowserVfs } from "./runtime/browser-vfs/host.js";

const grant = grantBrowserVfs(documents, "read-write");
try {
    const code = await new Promise<number>((resolve, reject) => {
        worker.onmessage = ({ data }) => {
            if (data.type === "exit") resolve(data.code);
            if (data.type === "error") reject(new Error(data.message));
        };
        worker.onerror = event => reject(new Error(event.message));
        worker.postMessage({ ...request, browserVfs: grant.connection }, [grant.connection.port]);
    });
} finally {
    await grant.close();
}
```

`grant.close` は新しい要求を拒否し、受理済みの操作が完了してからポートを閉じる。
`BrowserVfs` の所有者はホストに残る。実行の終了後も同じ領域を参照できる。
ゲストが指定できるのは領域内の相対パスと本文だけである。ホストはポートごとに保持する更新権限を検査する。
プログラムを中断しても、保存先が既に受理した更新は反映される場合がある。

NEPL の起動処理は [std/fs/browser/host](../../stdlib/std/fs/browser/host.nepl) の `directory` から許可を受け取る。
要求する権限は `Result BrowserReader VfsError` または `Result BrowserFs VfsError` で指定する。
接続を付与していない場合、または更新権限が不足する場合は `PermissionDenied` を返す。
通常の処理には [std/fs/browser](../../stdlib/std/fs/browser.nepl) の対象だけを渡す。
以下の例は読み取り権限を借用し、入力の全バイトを別のファイルへ保存する。保存の成否にかかわらず所有者を解放する。

```neplg2
#entry main
#target std
#no_prelude
#import "std/fs/browser" as *
#import "std/fs/browser/host" as host
#import "alloc/io/bytebuf" as bytes
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/result" as *

fn main %impure fn void i32 \void:
    match %Result BrowserFs VfsError host::directory:
        Result::Err _: 1
        Result::Ok fs:
            match %Result ByteBuf VfsError read read_only &fs "入力.bin":
                Result::Err _:
                    free fs
                    2
                Result::Ok data:
                    let result write fs "出力.bin" &data
                    bytes::free data
                    match result:
                        Result::Err cause:
                            free into_owner cause
                            3
                        Result::Ok saved:
                            free saved
                            0
```

### Wasm の呼び出し規約

[Worker のアダプター](../../web/src/runtime/browser-vfs/guest.ts)は `nepl_browser_fs` の読み書きを
[WebAssembly.Suspending](https://developer.mozilla.org/en-US/docs/WebAssembly/Reference/JavaScript_interface/Suspending) で包む。
Worker は [WebAssembly.promising](https://developer.mozilla.org/en-US/docs/WebAssembly/Reference/JavaScript_interface/promising_static) を通じて
`_start` または `main` の完了を待つ。待機中もホストと Worker のイベントループを処理できる。
JSPI に対応しない環境では、接続を要求した NEPL 側に `Unsupported` を返す。

| import | 引数と結果 |
|---|---|
| `access` | 読み取りは 1、読み取りと更新は 2 |
| `read` | パスの先頭と長さを受け取り、取得した本文のバイト数を返す。空なら転送は不要 |
| `copy` | 確保済みの転送先と長さを受け取り、`read` が取得した本文を一度だけ転送する |
| `discard` | NEPL 側の領域確保に失敗した場合に保留中の本文を解放する |
| `write` | パスの先頭と長さ、本文の先頭と長さを受け取り、保存先の処理が完了した時点で 0 を返す |

引数と結果には `i32` を使い、長さはバイト数で表す。失敗は[負の番号](../../web/src/runtime/browser-vfs/protocol.ts)で通知し、
[NEPL の境界](../../stdlib/platforms/web/fs.nepl)で `VfsError` に変換する。
読み取り時には一つの本文を保持し、長さ取得後に保存先を再度開かない。
この接続はファイルの読み書きに限定する。ディレクトリ操作と保存領域の管理はホストが行う。
[Chrome での NEPL 検査](../../web/test_browser_vfs_worker.cts)では、コンパイル直後の実行、生成済みバイト列、準備済みモジュールの三経路を使う。

## パスとディレクトリ

パスは [VFS の規則](virtual_file_system.md#vfs) に従う。空成分と `.` を取り除き、`..` は直前の成分を取り除く。
空文字列、`.`、`src/..` はルートを示す。絶対パス、ルートを越える移動、逆斜線、コロン、NUL、UTF-16 の単独サロゲートは `InvalidPath` となる。
大文字と小文字を区別し、Unicode の正規化や URL の復号は行わない。

| 操作 | 結果 |
|---|---|
| `exists`、`isFile`、`isDir` | 該当する項目があれば `true`、欠落時は `false` |
| `createDir` | 既存の親の下にディレクトリを一つ作成する。既存の項目と同名なら `AlreadyExists` |
| `readDir` | 直下の名前だけを UTF-8 バイト列の辞書順で返す |
| `removeFile`、`removeDir`、`remove` | 指定した種別の項目を削除する。`remove` はどちらの種別も扱う。空でないディレクトリとルートは削除できない |

永続ストレージのキーは `neplg2:vfs:1/`、領域名、`/`、正規化済みパスの順である。
領域名は一成分に限定し、ディレクトリのキーに限り末尾に `/` を加える。
この規則で同名ファイルと [パネル配置の保存キー](../../web/src/workspace/panel-manager.ts) を区別する。
同一オリジンで実行されるスクリプトによるストレージへの直接アクセスはこの API の管理外である。

## 完了と失敗

[IndexedDB のアダプター](../../web/src/runtime/browser-vfs/indexed-db.ts) は親の確認から更新までを同じトランザクションで行う。
[complete](https://developer.mozilla.org/en-US/docs/Web/API/IDBTransaction/complete_event) を受け取った時点で成功を返す。
個別の要求が成功した後も [abort](https://developer.mozilla.org/en-US/docs/Web/API/IDBTransaction/abort_event) を検出し、更新前のデータを保持する。

[localStorage のアダプター](../../web/src/runtime/browser-vfs/storage.ts) は変更するキーを一つに限定する。
[Web Storage の setItem](https://html.spec.whatwg.org/multipage/webstorage.html#dom-storage-setitem) で `QuotaExceededError` が発生した場合は、旧データを保持し、`LimitExceeded` を返す。
[Web Locks](https://developer.mozilla.org/en-US/docs/Web/API/LockManager/request) が利用可能な場合は同じ保存領域の操作をタブ間でも調停する。利用できない場合の順序保証は一つの接続内に限る。
`localStorage` の変換と入出力は同期処理のため、大きなファイルには `indexedDB` を使う。

失敗時の `BrowserVfsError` は `code` と `path` を持ち、ブラウザ由来の例外は `cause` に保持する。
失敗時に別の保存先へ自動で切り替えない。複数ファイルの一括公開と版管理はスナップショット側で扱う。

[Chrome の検査](../../web/test_browser_vfs.cts) は配布用の TypeScript 出力を独立したオリジンから読み込む。
メモリだけのビルド、Wasm メモリの再利用、保存失敗、領域の分離、再読み込みを検査する。
