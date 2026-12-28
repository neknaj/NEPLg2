# WASI の作業ディレクトリと権限

[NEPL CLI](../../nepl-cli/src/wasi_fs.rs) は WASI と WASIX の実行時に、ゲストのファイル操作の起点を一つに限定する。コンパイラがソースや標準ライブラリを読み込む位置と、実行するプログラムがファイルを読み書きする位置は独立している。

| 実行時の指定 | 起点 | 読み取り・属性照会・列挙 | ファイルの作成・置換 | ディレクトリの作成・項目の削除 |
|---|---|---|---|---|
| 指定なし | カレントディレクトリ | 許可 | 許可 | 拒否 |
| `--wasi-dir DIR` | 指定した既存のディレクトリ | 許可 | 拒否 | 拒否 |
| `--wasi-work-dir DIR` | 指定した既存のディレクトリ | 許可 | 許可 | 許可 |

二つの指定は相互排他的であり、どちらも `--run` と併用する。指定したディレクトリを開けない場合は実行を中止する。実際に使える権限はホスト OS が許可する範囲に限る。

```sh
nepl-cli --run --wasi-dir ./input -i example.nepl
nepl-cli --run --wasi-work-dir ./work -i example.nepl
```

## ディレクトリに対する操作

ホストは起動時に指定されたディレクトリを [cap-std の Dir](https://docs.rs/cap-std/latest/cap_std/fs/struct.Dir.html) として開き、ゲストの記述子 3 に対応付ける。ゲストはファイル名を UTF-8 の相対パスで渡す。[VFS](virtual_file_system.md#vfs) は `.` と `..` を正規化し、ルートの外側を指すパスを拒否する。ホストの ABI に直接渡すパスには `..`、絶対パス、逆斜線、コロン、NUL を認めない。

[WASI Preview 1 の処理](../../nepl-cli/src/wasi_fs/abi.rs)はゲストから受け取ったメモリ範囲、記述子、操作の許可を検査する。ディレクトリの作成は一階層に限る。削除の対象は通常ファイル一つまたは空ディレクトリ一つである。非空ディレクトリには `DirectoryNotEmpty`、起動時に付与されなかった操作には `PermissionDenied` を返す。ホストのエラー番号は VFS の診断に記録する。

[読み取り専用の値](../../stdlib/platforms/fs.nepl)を受け取る関数には、型検査によって更新操作の選択を禁止する。ホスト側の権限は外部関数を直接呼び出した場合にも適用する。これらの条件はファイル操作の許可を定める。標準入出力や GUI のフォント資源などは個別の接続先を使用する。

## 列挙と再開位置

[WASI Preview 1](https://github.com/WebAssembly/WASI/blob/snapshot-01/phases/snapshot/witx/wasi_snapshot_preview1.witx) の `fd_readdir` では出力が容量未満なら列挙が完了する。満杯の場合は末尾の項目が途中まで返ることがある。[標準ライブラリ](../../stdlib/std/fs/dir/read_fd.nepl) は完全な最後の項目から読み取った 64 ビットの `d_next` を次回の開始位置に使う。

## 検査の範囲

[CLI の検査](../../nepl-cli/tests/wasi_directory.rs)と [Node.js の検査](../../nodesrc/test_wasi_directory.cts)は[同じ NEPL プログラム](../../tests/fixtures/fs/wasi_work.nepl)を実行する。各検査は専用の一時ディレクトリに入力を作成し、ファイルの読み書き、列挙、非空ディレクトリの削除失敗、所有者の回収、項目の削除を照合する。

[Node.js のランナー](../../nodesrc/run_test.js)は [node:wasi](https://nodejs.org/api/wasi.html) が提供する Preview 1 の処理を使用する。Node.js の試験は独立したプロセスのカレントディレクトリを一時ディレクトリに指定する。CLI の起動引数と権限表は NEPL CLI のみに適用する。
