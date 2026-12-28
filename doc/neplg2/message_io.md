# HTTP 本文と WebSocket メッセージの入出力

[入出力の capability](io_capabilities.md) に従い、本文またはメッセージを操作する型を第 1 引数に指定する。`#target core` と `alloc` の組合せで動作する。接続の確立、通信路への転送、送達確認は通信層が担当する。

| 対象 | 操作 | 成功時の結果 |
|---|---|---|
| `HttpBodyWriter` | `write target "雪"`、`write target &data` | 追記後の所有者 |
| `HttpBodyWriter` | `finish target` | 確定した本文 `HttpBody` |
| `HttpBody` | `%Result ByteBuf StdErrorKind read source` | 本文の所有権を持つバイト列 |
| `HttpBody` | `%Result str StdErrorKind read source` | UTF-8 を検査して複製した文字列 |
| `WebSocketSender` | `write &tx "雪"`、`write &tx data` | 1 件のテキストまたはバイナリのメッセージ |
| `WebSocketReceiver` | `read source` | `Waiting`、`Message`、`Closed` のいずれか |

## HTTP の本文

[`alloc/io/http`](../../stdlib/alloc/io/http.nepl) は開始時にバイト数の条件を受け取る。`BodyLength::Exact n` は確定時にちょうど `n` バイト、`BodyLength::AtMost n` は最大 `n` バイトを許す。負数を拒否する。上限を超える追記は入力全体を拒否し、操作前の本文を返す。

HTTP 層は要求のメソッド、応答の状態、ヘッダー、転送形式から本文の範囲を決定する。[RFC 9110 第 6.1 節](https://www.rfc-editor.org/rfc/rfc9110.html#section-6.1) に従い、その範囲の受信完了を確認した時点で `finish` を呼ぶ。長さ 0 の追加では終了しない。例えば `HEAD` への応答では、[`Content-Length` の値](https://www.rfc-editor.org/rfc/rfc9110.html#section-8.6) を受信すべき本文長として適用しない。

`read` は [`alloc/io`](../../stdlib/alloc/io.nepl) の `ByteReader` と `TextReader` が提供する全量操作である。文字列の読み込みは UTF-8 検査の成否にかかわらず本文を消費する。内容が未確定のときはバイト列として読み、`from_utf8 &data 0 len &data` で検査すると元の内容も保持できる。

```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "alloc/io/http" as *
#import "core/result" as *
#import "core/str" as text

fn main %impure fn void i32 \void:
    let target unwrap_ok body BodyLength::Exact 3
    let written unwrap_ok write target "雪"
    let source unwrap_ok finish written
    let value unwrap_ok %Result str StdErrorKind read source
    text::len value
```

## WebSocket のメッセージ

[`alloc/io/websocket`](../../stdlib/alloc/io/websocket.nepl) は送信側と受信側を分ける。双方に 1 件あたりの上限をバイト数で与える。送信時には `str` を UTF-8 で複製し、`ByteBuf` は所有権を移す。`kind &message` でメッセージの種別を確認し、`into_owner message` でバイト列を取り出す。バイト列の長さが 0 でも 1 件の送信が必要である。バイト列の転送完了とメッセージの送信完了は個別に扱う。

受信時は `receiver limit` で 1 件分の領域を準備する。通信層がヘッダー、マスク、拡張、制御フレームを処理し、`accept source input &data start end` にデータの範囲を渡す。`start` を含み `end` を含まない。`WebSocketInput::Text`、`Binary`、`Continuation` の真偽値は最終断片を表す。`Closed` は空の範囲で通知する。

[断片の順序](https://www.rfc-editor.org/rfc/rfc6455.html#section-5.4) を検査し、[テキストの UTF-8](https://www.rfc-editor.org/rfc/rfc6455.html#section-5.6) は結合後に検査する。`read` が確定したメッセージを返すとその受信対象は消費される。次のメッセージには新しい受信対象を用いる。

| 受信状況 | `state &source` | `read source` |
|---|---|---|
| 受信前または分割中 | `Waiting` | `Waiting` が受信対象を保持する |
| 最終断片を受理 | `Boundary` | 検査後に `Message` を返す。空のテキストとバイナリにも種別がある |
| 接続終了 | `End` | `Closed` を返す |

分割中の接続終了は `accept` で `Incomplete` を返す。回収した受信対象は終端状態であり、以後の断片を拒否する。未読のメッセージに後続の入力を追加すると `Unread` を返す。先に確定済みの結果を読み、後続の入力を次の受信対象に渡す。

## 失敗と所有権

[`MessageFailure`](../../stdlib/alloc/io/message.nepl) は失敗原因と所有者を保持する。`error_kind &problem` で原因を調べ、`into_owner problem` で対象を取り出す。HTTP の追記と WebSocket の断片受理で使用した入力は借用しているため、利用者が引き続き所有する。バイナリの送信準備に失敗した場合は渡したバイト列を回収できる。上限は本文または結合後のデータの長さに対する条件である。バッファの予約容量、再配置、文字列の複製には追加領域が必要になる。

[実行検査](../../tests/stdlib/io_message.n.md) では本文の長さと空の追記、UTF-8 の分割、空メッセージ、順序違反、未読の保護、接続終了、失敗後の所有者の回収を扱う。送受信の権限の混同は型検査の負例で扱う。
