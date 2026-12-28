# 協調実行するタスクの状態遷移

## 仮想時計による待機、再開、完了

時計は現在時刻と期限を整数で受け取る。期限の通知には、待機を開始した時点の通知先を使う。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/state" as task
#import "core/task/executor" as executor
#import "core/test" as *
#import "core/math" as *

fn tick %fn i32 fn i32 fn i64 fn i64 i64 \now\deadline\state\id:
    if ge now deadline task::wake state id state

fn main %fn void i32 \void:
    let initial task::spawn task::new 7
    let id task::token initial
    assert eq 7 task::destination id
    let first task::begin initial id
    let paused task::pending first id
    let before tick 41 42 paused id
    assert task::waiting before
    assert eq -1 executor::next executor::update 0 before -1
    let due tick 42 42 before id
    assert task::ready due
    assert eq 7 executor::next executor::update 0 due 7
    let resumed task::begin due id
    assert task::running resumed
    let final task::complete resumed id
    assert task::completed final
    assert eq final tick 43 42 final id
    assert eq extend_u 0 task::token final
    let second task::spawn final
    let other task::token second
    let later task::pending task::begin second other other
    assert ne id other
    assert eq later tick 44 42 later id
    assert task::ready tick 44 42 later other
    42
```

## 実行中の再通知と取消の順序

本体の実行中に届いた複数の通知は次回の実行を一度だけ予約する。完了時には再通知を破棄し、取消要求がある場合には本体の返却結果にかかわらず取消を確定する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/state" as task
#import "core/test" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let initial task::spawn task::new 5
    let id task::token initial
    let first task::begin initial id
    let notified task::wake first id
    assert task::running notified
    assert not task::ready notified
    assert eq notified task::wake notified id
    assert task::completed task::complete notified id
    let queued task::pending notified id
    assert task::ready queued
    assert eq queued task::wake queued id
    let second task::begin queued id
    assert task::waiting task::pending second id
    let stopping task::cancel notified id
    assert task::running stopping
    assert not task::can_spawn stopping
    assert eq stopping task::spawn stopping
    assert eq stopping task::wake stopping id
    assert eq stopping task::cancel stopping id
    assert task::cancelled task::complete stopping id
    assert task::cancelled task::pending stopping id
    1
```

## 取消後の再登録と古い通知先

異なる枠の同じ世代と、同じ枠の異なる世代を区別する。取消後に届いた旧タスクの完了や取消も現タスクの状態を変更できない。

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/state" as task
#import "core/test" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let initial task::spawn task::new 0
    let old task::token initial
    let other task::token task::spawn task::new 1
    assert eq initial task::begin initial other
    assert task::cancelled task::cancel initial old
    let paused task::pending task::begin initial old old
    assert eq paused task::wake paused other
    let retired task::cancel paused old
    assert task::cancelled retired
    assert eq retired task::wake retired old
    assert task::can_spawn retired
    let reused task::spawn retired
    let id task::token reused
    assert ne old id
    assert eq reused task::begin reused old
    let current task::begin reused id
    assert eq current task::cancel current old
    assert eq current task::complete current old
    assert eq current task::pending current old
    let blocked task::pending current id
    assert eq blocked task::wake blocked old
    assert eq blocked task::wake blocked extend_u 0
    assert task::ready task::wake blocked id
    2
```

## 循環選択と実行可能集合の更新

実行のたびに自分へ再通知するタスクを含める。連続した枠と離れた枠を検査し、最上位ビットを使用した場合にも先頭へ戻ることを確認する。

neplg2:test
ret: 96
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/state" as task
#import "core/task/executor" as executor
#import "core/test" as *
#import "core/math" as *

fn requeue %fn i64 i64 \state:
    let id task::token state
    let active task::begin state id
    task::pending task::wake active id id

fn main %fn void i32 \void:
    let a task::spawn task::new 0
    let b task::spawn task::new 12
    let c task::spawn task::new 31
    let ab executor::update executor::update 0 a b
    let mask executor::update ab c
    assert eq 0 executor::next mask -1
    assert eq 12 executor::next executor::update mask requeue a 0
    assert eq 31 executor::next mask 12
    assert eq 0 executor::next mask 31
    let id task::token b
    let active task::begin b id
    let pair executor::update mask active
    assert eq 31 executor::next pair 0
    assert eq pair executor::update pair task::complete active id
    assert eq ab executor::update mask task::cancel c task::token c
    let mut previous -1
    let mut count 0
    while lt count 96:
        do:
            let selected executor::next -1 previous
            assert eq selected and count 31
            set previous selected
            set count add count 1
    count
```

## 枠番号と世代番号の上限

最後の世代を検査するため、全 63 ビットが 1 の取消済み状態から世代だけを一つ戻す。最大世代の終了後に再登録を拒否し、初期の通知先との衝突を防ぐ。

neplg2:test
ret: 32
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/state" as task
#import "core/task/executor" as executor
#import "core/test" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let invalid task::new task::capacity
    assert not task::can_spawn invalid
    assert not task::can_spawn task::new -1
    assert eq -1 task::slot invalid
    assert eq -1 task::destination extend_u 0
    assert eq -1 task::destination extend_s -1
    assert eq 13 executor::update 13 invalid
    assert eq -1 executor::next 1 -2
    assert eq -1 executor::next 1 32
    let last shr_u extend_s -1 extend_u 1
    let prior sub last extend_u 256
    assert task::can_spawn prior
    let active task::spawn prior
    let id task::token active
    assert eq 31 task::destination id
    let cancelled task::cancel active id
    assert eq last cancelled
    assert not task::can_spawn cancelled
    assert eq cancelled task::spawn cancelled
    assert eq cancelled task::wake cancelled id
    task::capacity
```
