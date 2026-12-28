# HTTP 本文と WebSocket メッセージ

## 本文の長さをバイト単位で検査し、不足分だけ追記する

HTTP と WebSocket の両方を読み込む。入力の実体、出力値の型、式全体の期待型から呼び出し先を選択する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "alloc/io/http" as *
#import "alloc/io/websocket" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let first unwrap_ok body BodyLength::Exact 5
    let prefix unwrap_ok write first "A雪"
    let short unwrap_err finish prefix
    match error_kind &short:
        MessageError::Incomplete: unit
        _: test_fail "incomplete body"
    let partial into_owner short
    assert_eq 4 progress &partial
    let excess unwrap_err write partial "BC"
    match error_kind &excess:
        MessageError::LimitExceeded: unit
        _: test_fail "excess body"
    let kept into_owner excess
    assert_eq 4 progress &kept
    let tail unwrap_ok from_str "B"
    let full unwrap_ok write kept &tail
    assert eq &tail "B"
    free tail
    let input unwrap_ok finish full
    let value %Result str StdErrorKind input |> read
    assert_eq "A雪B" unwrap_ok value
    let blank unwrap_ok body BodyLength::Exact 0
    let empty_body unwrap_ok finish unwrap_ok write blank ""
    let data unwrap_ok %Result ByteBuf StdErrorKind read empty_body
    assert_eq 0 len &data
    free data
    0
```

## 長さが未確定の本文を明示的に終了する

空の追記後も本文は継続する。UTF-8 として無効なバイトを、バイナリの読み込みでは保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "alloc/io/http" as *
#import "core/result" as *
#import "core/test" as *

fn build %fn &ByteBuf HttpBody \source:
    let start unwrap_ok body BodyLength::AtMost 9
    let unchanged unwrap_ok write start ""
    let full unwrap_ok write unchanged source
    unwrap_ok finish full

fn main %impure fn void i32 \void:
    let invalid unwrap_err body BodyLength::AtMost -1
    match invalid:
        MessageError::InvalidLimit: unit
        _: test_fail "negative limit"
    let payload unwrap_ok finish unwrap_ok push byte_builder_empty 255
    let binary unwrap_ok %Result ByteBuf StdErrorKind read build &payload
    assert eq &binary &payload
    free binary
    let reason unwrap_err %Result str StdErrorKind read build &payload
    match reason:
        StdErrorKind::InvalidUtf8: unit
        _: test_fail "invalid text"
    free payload
    0
```

## UTF-8 の文字の途中で分割しても 1 件だけ受け取る

最終断片まで読み取りは待機する。読み出し前に後続のメッセージが到着した場合は、受理済みのメッセージを保護する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "alloc/io/http" as *
#import "alloc/io/websocket" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let tx WebSocketSender 3
    let sent unwrap_ok write &tx "雪"
    match kind &sent:
        MessageKind::Text: unit
        _: test_fail "outgoing text"
    let data into_owner sent
    let first unwrap_ok accept unwrap_ok receiver 3 WebSocketInput::Text false &data 0 1
    match state &first:
        TransferState::Waiting: unit
        _: test_fail "waiting"
    let pending match unwrap_ok read first:
        WebSocketEvent::Waiting rx: rx
        _: test_fail "expected a receiver waiting for continuation"
    assert_eq 1 progress &pending
    let middle unwrap_ok accept pending WebSocketInput::Continuation false &data 1 1
    let ready unwrap_ok accept middle WebSocketInput::Continuation true &data 1 3
    match state &ready:
        TransferState::Boundary: unit
        _: test_fail "boundary"
    let unread unwrap_err accept ready WebSocketInput::Binary true &data 0 0
    match error_kind &unread:
        MessageError::Unread: unit
        _: test_fail "unread message"
    let received match unwrap_ok read into_owner unread:
        WebSocketEvent::Message message: message
        _: test_fail "expected a complete message"
    match kind &received:
        MessageKind::Text: unit
        _: test_fail "incoming text"
    let result into_owner received
    assert eq &result &data
    free result
    free data
    0
```

## 空のテキスト、空のバイナリ、接続の終了を区別する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "alloc/io/websocket" as *
#import "core/result" as *
#import "core/test" as *

fn receive_empty %fn WebSocketInput fn &ByteBuf MessageKind \input\data:
    let rx unwrap_ok receiver 0
    let accepted unwrap_ok accept rx input data 0 0
    match unwrap_ok read accepted:
        WebSocketEvent::Message message:
            let tag kind &message
            let payload into_owner message
            assert_eq 0 len &payload
            free payload
            tag
        _: test_fail "expected an empty message"

fn main %impure fn void i32 \void:
    let tx WebSocketSender 0
    let text unwrap_ok write &tx ""
    let binary unwrap_ok write &tx empty
    match kind &text:
        MessageKind::Text: unit
        _: test_fail "empty text"
    match kind &binary:
        MessageKind::Binary: unit
        _: test_fail "empty binary"
    let a into_owner text
    let b into_owner binary
    match receive_empty WebSocketInput::Text true &a:
        MessageKind::Text: unit
        _: test_fail "received text"
    match receive_empty WebSocketInput::Binary true &b:
        MessageKind::Binary: unit
        _: test_fail "received binary"
    let closed unwrap_ok accept unwrap_ok receiver 0 WebSocketInput::Closed &a 0 0
    match state &closed:
        TransferState::End: unit
        _: test_fail "stream end"
    match unwrap_ok read closed:
        WebSocketEvent::Closed: unit
        WebSocketEvent::Waiting pending:
            free pending
            test_fail "closed"
        WebSocketEvent::Message unexpected:
            free unexpected
            test_fail "closed"
    free a
    free b
    0
```

## 断片の順序違反、上限超過、不完全な受信、無効な UTF-8 を区別する

送信側と受信側の失敗から所有者を回収する。バイナリとして受理できる 255 をテキストとしては拒否する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "alloc/io/websocket" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let tx WebSocketSender 0
    let payload unwrap_ok finish unwrap_ok push byte_builder_empty 255
    let denied unwrap_err write &tx payload
    match error_kind &denied:
        MessageError::LimitExceeded: unit
        _: test_fail "send limit"
    let data into_owner denied
    assert_eq 255 byte_at_or &data 0 -1
    let rx unwrap_ok receiver 1
    let order unwrap_err accept rx WebSocketInput::Continuation true &data 0 1
    match error_kind &order:
        MessageError::InvalidSequence: unit
        _: test_fail "initial continuation"
    let partial unwrap_ok accept into_owner order WebSocketInput::Text false &data 0 1
    let second unwrap_err accept partial WebSocketInput::Binary true &data 0 0
    match error_kind &second:
        MessageError::InvalidSequence: unit
        _: test_fail "interleaved messages"
    let exceeded unwrap_err accept into_owner second WebSocketInput::Continuation true &data 0 1
    match error_kind &exceeded:
        MessageError::LimitExceeded: unit
        _: test_fail "receive limit"
    let interrupted unwrap_err accept into_owner exceeded WebSocketInput::Closed &data 0 0
    match error_kind &interrupted:
        MessageError::Incomplete: unit
        _: test_fail "incomplete message"
    let saved into_owner interrupted
    assert_eq 1 progress &saved
    match state &saved:
        TransferState::End: unit
        _: test_fail "closed after interruption"
    let late unwrap_err accept saved WebSocketInput::Continuation true &data 0 0
    match error_kind &late:
        MessageError::InvalidSequence: unit
        _: test_fail "late fragment"
    free into_owner late
    let text unwrap_ok accept unwrap_ok receiver 1 WebSocketInput::Text true &data 0 1
    let invalid unwrap_err read text
    match error_kind &invalid:
        MessageError::InvalidUtf8: unit
        _: test_fail "invalid text"
    free into_owner invalid
    let binary unwrap_ok accept unwrap_ok receiver 1 WebSocketInput::Binary true &data 0 1
    match unwrap_ok read binary:
        WebSocketEvent::Message message:
            match kind &message:
                MessageKind::Binary: unit
                _: test_fail "binary"
            let bytes into_owner message
            assert eq &bytes &data
            free bytes
        WebSocketEvent::Waiting pending:
            free pending
            test_fail "binary message"
        WebSocketEvent::Closed: test_fail "binary message"
    free data
    0
```

## 確定した本文への追記を拒否する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/http" as *
#import "core/result" as *

fn main %fn void unit \void:
    let input unwrap_ok finish unwrap_ok body BodyLength::AtMost 7
    let _ write input "again"
    unit
```

## WebSocket の受信側には送信の権限がない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/websocket" as *
#import "core/result" as *

fn main %fn void unit \void:
    let rx unwrap_ok receiver 3
    let _ write &rx "abc"
    free rx
```
