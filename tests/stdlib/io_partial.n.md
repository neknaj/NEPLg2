# 部分転送と所有者の回収

## 標準入出力と擬似シリアルで同じ関数を使用する

利用者が用意した 6 バイトのうち、位置 1 から 4 の直前までを転送する。擬似シリアルは UTF-8 の文字を 1 バイトずつ処理する。標準入力の次の文字は後続の全量読み取りで取得する。

neplg2:test[stdio]
stdin: "雪Z"
stdout: "雪Z"
exit_code: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/io" as *
#import "std/io" as *
#import "std/streamio" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as text

struct SerialRx:
    marker %unit

struct SerialTx:
    marker %unit

impl Receive for SerialRx:
    fn read %impure fn &SerialRx impure fn &Transfer ByteBuilder TransferStep \_\window:
        let i progress window
        let n remaining window
        if:
            ne n sub 3 i
            then: TransferStep 0 TransferState::Failed TransferError::InvalidRange
            else:
                match store window 0 text::byte_at_or "雪" i -1:
                    Result::Ok _: TransferStep 1 TransferState::Open
                    Result::Err e: TransferStep 0 TransferState::Failed TransferError::Device e

impl Transmit for SerialTx:
    fn write %impure fn &SerialTx impure fn &Transfer ByteBuf TransferStep \_\window:
        let i progress window
        let n remaining window
        let valid match byte_at window 0:
            Option::None: false
            Option::Some b: and eq n sub 3 i eq b text::byte_at_or "雪" i -1
        if:
            valid
            then: TransferStep 1 TransferState::Open
            else: TransferStep 0 TransferState::Failed TransferError::InvalidRange

fn active <.B> %fn &Transfer .B bool \job:
    match state job:
        TransferState::Open: true
        _: false

fn complete <.B> %fn &Transfer .B bool \job:
    match state job:
        TransferState::Complete: and eq progress job 3 eq position job 4
        _: false

fn relay <.R: Receive, .W: Transmit> %impure fn &.R impure fn &.W i32 \input\output:
    let initial unwrap_ok byte_builder_with_capacity 6
    let destination unwrap_ok push initial "------"
    let mut incoming transfer destination 1 4
    while active &incoming:
        do: set incoming read input incoming
    let received complete &incoming
    let bytes unwrap_ok finish into_owner incoming
    let guards eq &bytes "-雪--"
    let mut outgoing transfer bytes 1 4
    while active &outgoing:
        do: set outgoing write output outgoing
    let sent complete &outgoing
    let source into_owner outgoing
    let unchanged eq &source "-雪--"
    free source
    if and and received guards and sent unchanged 0 1

fn main %impure fn void i32 \void:
    let rx SerialRx unit
    let tx SerialTx unit
    let input StdinStream unit
    let output StdoutStream unit
    let serial relay &rx &tx
    let stdio relay &input &output
    let tail %str unwrap_ok %Result str StdErrorKind read input
    let _ unwrap_ok write output tail
    add serial stdio
```

## 途中で停止しても確認済みのバイトを送信し直さない

先頭の 2 バイトを受理してからエラーを返す。停止中の再呼び出しは機器に到達しない。再試行時の先頭は 3 バイト目である。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/math" as *
#import "core/result" as *
#import "core/option" as *

struct Port:
    marker %unit

impl Transmit for Port:
    fn write %impure fn &Port impure fn &Transfer ByteBuf TransferStep \_\window:
        let n remaining window
        match byte_at window 0:
            Option::None: TransferStep 0 TransferState::Failed TransferError::InvalidRange
            Option::Some b:
                if:
                    and eq n 3 eq b 'A'
                    then: TransferStep 2 TransferState::Failed TransferError::Host 29
                    else:
                        if:
                            and eq n 1 eq b 'C'
                            then: TransferStep 1 TransferState::Open
                            else: TransferStep 0 TransferState::Failed TransferError::InvalidCount

fn main %impure fn void i32 \void:
    let port Port unit
    let data unwrap_ok from_str "#ABC!"
    let first write &port transfer data 1 4
    let stopped write &port first
    let failed match state &stopped:
        TransferState::Failed e:
            match e:
                TransferError::Host errno: and eq errno 29 eq progress &stopped 2
                _: false
        _: false
    let done write &port retry stopped
    let all match state &done:
        TransferState::Complete: and eq progress &done 3 eq position &done 4
        _: false
    let source into_owner done
    let intact eq &source "#ABC!"
    free source
    if and failed and all intact 42 0
```

## 受信待ち、メッセージ境界、入力終端は異なる

先頭の 1 バイトを受信して一時停止する。次の 1 バイトでメッセージが終了する。次のメッセージは新しい転送範囲で読み取る。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/str" as text
#import "core/math" as *
#import "core/result" as *

struct Port:
    marker %unit

impl Receive for Port:
    fn read %impure fn &Port impure fn &Transfer ByteBuilder TransferStep \_\window:
        let n remaining window
        if:
            eq n 1
            then: TransferStep 0 TransferState::End
            else:
                let first eq n 3
                let b text::byte_at_or "AB" progress window -1
                match store window 0 b:
                    Result::Err e: TransferStep 0 TransferState::Failed TransferError::Device e
                    Result::Ok _:
                        let status if first TransferState::Waiting TransferState::Boundary
                        TransferStep 1 status

fn main %impure fn void i32 \void:
    let port Port unit
    let data unwrap_ok byte_builder_with_capacity 3
    let waiting read &port transfer data 0 3
    let first match state &waiting:
        TransferState::Waiting: eq progress &waiting 1
        _: false
    let boundary read &port retry waiting
    let stopped read &port retry boundary
    let second match state &stopped:
        TransferState::Boundary: eq progress &stopped 2
        _: false
    let next read &port transfer into_owner stopped 2 3
    let ended match state &next:
        TransferState::End: eq progress &next 0
        _: false
    let result unwrap_ok finish into_owner next
    let intact eq &result "AB"
    free result
    if and and first second and ended intact 42 0
```

## 空範囲と不正な範囲は機器に渡さない

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/math" as *
#import "core/result" as *

struct Port:
    marker %unit

impl Receive for Port:
    fn read %impure fn &Port impure fn &Transfer ByteBuilder TransferStep \_\_:
        #intrinsic "unreachable"

impl Transmit for Port:
    fn write %impure fn &Port impure fn &Transfer ByteBuf TransferStep \_\_:
        #intrinsic "unreachable"

fn rejected <.B> %fn &Transfer .B bool \job:
    match state job:
        TransferState::Failed e:
            match e:
                TransferError::InvalidRange: eq progress job 0
                _: false
        _: false

fn main %impure fn void i32 \void:
    let port Port unit
    let data unwrap_ok byte_builder_with_capacity 3
    let gap read &port transfer data 1 2
    let a rejected &gap
    let beyond read &port transfer into_owner gap 0 4
    let b rejected &beyond
    let nothing read &port transfer into_owner beyond 0 0
    let c match state &nothing:
        TransferState::Complete: eq progress &nothing 0
        _: false
    free into_owner nothing
    let source unwrap_ok from_str "xy"
    let negative write &port transfer source -1 1
    let d rejected &negative
    let reversed write &port transfer into_owner negative 2 1
    let e rejected &reversed
    let large write &port transfer into_owner reversed 1 3
    let f rejected &large
    let back into_owner large
    let same eq &back "xy"
    free back
    if and and a and b c and and d e and f same 42 0
```

## 実際より長い転送報告と進捗 0 を拒否する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/math" as *
#import "core/result" as *

struct Port:
    marker %unit

impl Receive for Port:
    fn read %impure fn &Port impure fn &Transfer ByteBuilder TransferStep \_\_:
        TransferStep 3 TransferState::Open

impl Transmit for Port:
    fn write %impure fn &Port impure fn &Transfer ByteBuf TransferStep \_\_:
        TransferStep 0 TransferState::Open

fn main %impure fn void i32 \void:
    let port Port unit
    let data unwrap_ok byte_builder_with_capacity 2
    let invalid read &port transfer data 0 2
    let a match state &invalid:
        TransferState::Failed e:
            match e:
                TransferError::InvalidCount: eq progress &invalid 0
                _: false
        _: false
    let recovered into_owner invalid
    let unchanged eq len &recovered 0
    let source unwrap_ok finish unwrap_ok push recovered "AB"
    let stalled write &port transfer source 0 2
    let b match state &stalled:
        TransferState::Failed e:
            match e:
                TransferError::NoProgress: eq progress &stalled 0
                _: false
        _: false
    free into_owner stalled
    if and a and unchanged b 42 0
```

## 受信専用の機器への書き込みを型検査で拒否する

neplg2:test[compile_fail]
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *

struct Port:
    marker %unit

impl Receive for Port:
    fn read %impure fn &Port impure fn &Transfer ByteBuilder TransferStep \_\_:
        TransferStep 0 TransferState::End

fn main %impure fn void unit \void:
    let port Port unit
    let data unwrap_ok from_str "x"
    let result write &port transfer data 0 1
    free into_owner result
```

## 転送中のバッファを二重に回収できない

neplg2:test[compile_fail]
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io" as *
#import "core/result" as *

fn main %impure fn void unit \void:
    let data unwrap_ok from_str "x"
    let job transfer data 0 1
    free into_owner job
    free into_owner job
```
