# ファイル記述子への書き込みと再試行

`StreamWriter` はホストが受理したバイト数を基準に出力を再開する。例えば、`"AあB"` の UTF-8 表現は `41 e3 81 82 42` である。最初の `fd_write` が 2 バイトを受理し、次の呼び出しが失敗した場合、エラーが保持するバッファには `81 82 42` が残る。この 3 バイトだけでは有効な UTF-8 にならないため、未出力分を `str` に変換すると再開位置を失う。

## 書き込みの進捗を確定する条件

[`std/io/write`](../../stdlib/std/io/write.nepl) の `write_once` は、ホストが成功を返し、かつ書き込み量が 1 以上、要求量以下の場合に限って、そのバイト数を返す。エラー時は出力欄の値を採用しない。成功時に 0 を返すホストに対しては、同じ範囲を要求し続けることを防ぐため、`WriteError::InvalidCount` を返す。

`write_count` は未出力分に対して `write_once` を繰り返す。出力が完了するまで、1 要素の iovec と書き込み量を格納する 12 バイトの領域を再利用する。失敗時は `WriteFailure` に、直前までに受理されたバイト数と失敗の原因を格納する。ホストがエラーを返した呼び出しで、通知せずに出力したバイトの有無は判定できない。

`drain` は `ByteBuilder` の所有権を受け取り、成功時は確保済みの領域を維持して長さを 0 にする。失敗時は [`remove_prefix`](../../stdlib/alloc/io/bytebuilder/prefix.nepl) が送信済みの範囲を除去する。移動元と移動先が重なる場合があるため、残りのバイトを `mem_move` で移動する。通常の成功時と、1 バイトも出力しなかった場合にはこの移動は発生しない。

## 受け渡す値による API の選択

| 呼び出し | 所有権と失敗時の挙動 |
| --- | --- |
| `write_all fd text` | 文字列のバイト列を出力する。エラーは原因を示す。 |
| `write_all fd bytes` | `ByteBuf` を消費し、成否にかかわらず領域を解放する。 |
| `write_all fd byte` | `i32` の下位 8 ビットを出力する。 |
| `write_prefix fd &builder n` | 借用したバッファの先頭 n バイトを出力する。長さと内容を保持する。 |
| `builder \|> drain fd` | 未出力分を保持する。エラーからバッファを回収して再試行できる。 |

`std/fs` はホストが通知した errno を保持し、`std/stdio` は失敗の原因を `StdErrorKind` に変換する。両者は [`platforms/stdio`](../../stdlib/platforms/stdio.nepl) を介して WASI Preview 1 または Linux x86-64 の入出力を利用する。入力では 0 バイトを EOF として扱い、要求量を超える値はバッファ長に加算する前に拒否する。

## Linux のファイル操作

[`open_flags`](../../stdlib/platforms/linux/open_flags.nepl) は WASI のアクセス権と open flags を別々に解釈する。例えば、ディレクトリの指定は `O_DIRECTORY`、作成と切り詰めの指定は `O_CREAT | O_TRUNC` に対応する。書き込み権限のない切り詰め要求は `openat` を呼ぶ前に拒否する。対応の根拠は [WASI Preview 1 の型定義](https://github.com/WebAssembly/WASI/blob/snapshot-01/phases/snapshot/witx/typenames.witx)、[Linux のフラグ定義](https://github.com/torvalds/linux/blob/master/include/uapi/asm-generic/fcntl.h)、[open(2)](https://man7.org/linux/man-pages/man2/open.2.html) にある。

Linux 版は記述子 3 をカレントディレクトリに対応させる。WASI のサンドボックスは提供しない。ファイル属性取得とディレクトリ列挙は未実装であり、`ENOSYS` を返す。

[WASI の試験](../../nodesrc/test_stream_writer_retry.cts) はホストの応答を指定し、各回の要求範囲、受理したバイト列、エラー番号を照合する。[Linux の試験](../../nodesrc/test_linux_io.cts) は一時ディレクトリでファイルを開き、Clang の `-O0` と `-O2` で入力ファイルの保護と明示的な切り詰めの両方を検査する。Windows では `NEPL_WSL_DISTRO` に x86-64 の Linux 環境を指定する。
