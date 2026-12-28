# タスクの入力待機とタイマー通知

## 期限前の通知は本体を実行しない

[組み込み向けの利用例](../../examples/embedded/task_wait.nepl)では初回、入力の処理、期限到達の順に本体を実行する。期限前の通知では本体を呼ばず、入力の通知が重複しても 2 件の値を保持する。待機中に取り消した場合は、期限到達時にも本体を呼ばない。

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "../../examples/embedded/task_wait" as demo
#import "core/test" as *
#import "core/math/i32/compare" as *

fn main %fn void i32 \void:
    assert eq 2 demo::run true
    demo::run false
```

## 待機条件の登録直前と直後に通知を配送する

本体の実行中に通知が到着した場合は待機時に再確認する。待機後に到着した場合は通知側が再開を要求する。どちらの場合も次に一度だけ本体を実行できる。

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/state" as task
#import "core/task/notify" as notify
#import "core/task/executor" as executor
#import "core/math" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let initial task::spawn task::new 5
    let id task::token initial
    let active task::begin initial id
    let early notify::send notify::empty active id 1
    let during notify::resume active early 1
    assert eq active during
    let before notify::suspend during id early 1
    let waiting notify::suspend active id notify::empty 1
    assert task::waiting waiting
    let late notify::send notify::empty waiting id 1
    let after notify::resume waiting late 1
    assert task::ready before
    assert eq before after
    assert eq after notify::resume after late 1
    let resumed task::begin after id
    let consumed notify::clear late id notify::read late id
    let idle notify::suspend resumed id consumed 1
    assert task::waiting idle
    assert eq -1 executor::next executor::update 0 idle 5
    executor::next executor::update 0 before 5
```

## 通知の選択と次の待機条件への引き継ぎ

待機対象外の通知は記録だけを更新する。先に到着した別の種類の通知を消去せず、条件が変わると直ちに実行可能にする。

neplg2:test
ret: 8
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/state" as task
#import "core/task/notify" as notify
#import "core/math" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let initial task::spawn task::new 2
    let id task::token initial
    let active task::begin initial id
    let idle notify::suspend active id notify::empty 1
    let later notify::send notify::empty idle id 8
    assert eq idle notify::resume idle later 1
    let both notify::send later idle id 1
    assert eq 9 notify::read both id
    assert eq both notify::send both idle id 1
    let resumed notify::resume idle both 1
    let second task::begin resumed id
    let rest notify::clear both id 1
    assert task::ready notify::suspend second id rest 8
    assert task::waiting notify::suspend second id rest 1
    assert eq second notify::suspend second id rest 0
    assert eq rest notify::send rest second id 16
    assert eq rest notify::clear rest id -1
    notify::read rest id
```

## 取消後の通知を次の世代へ配送しない

実行中の取消を、待機への移行時に未処理の通知より優先する。再登録後に配送された旧世代の通知、消去、待機要求は現在の世代に作用しない。最後の枠の最大世代では通知記録の最上位ビットも使うため、4 種の通知の同時登録と一部の消去も確認する。

neplg2:test
ret: 4
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/state" as task
#import "core/task/notify" as notify
#import "core/math" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let first task::spawn task::new 7
    let old task::token first
    let active task::begin first old
    let inbox notify::send notify::empty active old 1
    let ended notify::suspend task::cancel active old old inbox 1
    assert task::cancelled ended
    let second task::spawn ended
    let id task::token second
    assert eq 0 notify::read inbox id
    let running task::begin second id
    assert eq running notify::suspend running old inbox 1
    let idle notify::suspend running id inbox 1
    assert task::waiting idle
    assert eq idle notify::resume idle inbox 1
    let current notify::send inbox idle id 4
    assert eq current notify::send current idle old 1
    assert eq current notify::clear current old 4
    assert eq 0 notify::read current old
    let maximum shr_u extend_s -1 extend_u 1
    let last task::spawn sub maximum extend_u 256
    let target task::token last
    let full notify::send notify::empty last target 15
    assert eq 15 notify::read full target
    assert eq 7 notify::read notify::clear full target 8 target
    notify::read current id
```

## 期限の変更と時計の周回

時刻を符号なしの 32 ビット値として扱う。期限を設定し直した場合は現在の登録を確認する。すでに期限を過ぎていた場合にも次の通知を待つ必要はない。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/timer" as timer
#import "core/math/bool" as *
#import "core/test" as *

fn main %fn void i32 \void:
    assert not timer::due timer::off 0
    assert not timer::due timer::off -1
    assert timer::due timer::at -1 -1
    assert timer::due timer::at -1 0
    let mut alarm timer::at 3
    assert not timer::due alarm -2
    set alarm timer::at 8
    assert not timer::due alarm 3
    assert timer::due alarm 8
    assert timer::due alarm 9
    assert not timer::due timer::at -2147483648 2147483647
    if timer::due timer::at 2147483647 -2147483648 1 0
```
