# 1 件のメッセージを保持する通信路

## 未着、満杯と再送

線型値の `Ticket` を送る。満杯で戻ったメッセージを、先着した値を取り出した後に再送する。
通信路とメッセージのどちらにも複製を要求しない。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *
#import "core/option" as *
#import "core/test" as *

linear enum Ticket:
    Open %i32

fn redeem %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open n: n

fn accepted %fn Write Channel Ticket Ticket Channel Ticket \result:
    match result:
        Write::Accepted next: next
        Write::Full rejected: test_fail "満杯"
        Write::Closed rejected: test_fail "終了済み"

fn received %fn Read Channel Ticket Ticket Transfer Channel Ticket Ticket \result:
    match result:
        Read::Ready item: item
        Read::Empty next: test_fail "未着"
        Read::Closed next: test_fail "終端"

fn main %fn void i32 \void:
    let initial %Channel Ticket new
    let empty match read initial:
        Read::Empty next: next
        Read::Ready item: test_fail "初期値がある"
        Read::Closed next: test_fail "開始時に終了している"
    let full accepted write empty Ticket::Open 17
    let retry match write full Ticket::Open 42:
        Write::Full rejected: rejected
        Write::Accepted next: test_fail "先着した値を上書きした"
        Write::Closed rejected: test_fail "満杯と終端を混同した"
    let first received read retry.channel
    assert_eq 17 redeem first.message
    let sent accepted write first.channel retry.message
    let second received read sent
    match finish second.channel:
        Option::None: redeem second.message
        Option::Some extra: test_fail "受信済みの値が残った"
```

## 未読の値を保持した終了と再度の終了

終了後は未読の値が残っていても書き込みを拒否する。最後の値を取り出すと、以後の読み出しは毎回終端を返す。

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *
#import "core/option" as *
#import "core/test" as *

fn terminal %fn Channel i32 Channel i32 \input:
    match read input:
        Read::Closed next: next
        Read::Empty next: test_fail "通信路が再開した"
        Read::Ready item: test_fail "同じ値が二度届いた"

fn refused %fn Channel i32 fn i32 Channel i32 \input\value:
    match write input value:
        Write::Closed rejected:
            assert_eq value rejected.message
            rejected.channel
        Write::Accepted next: test_fail "終了後の書き込みを受理した"
        Write::Full rejected: test_fail "終了後に再送を要求した"

fn main %fn void i32 \void:
    let initial %Channel i32 new
    let full match write initial 17:
        Write::Accepted next: next
        Write::Full rejected: test_fail "初期状態で満杯"
        Write::Closed rejected: test_fail "初期状態で終了"
    let pending refused close close full 23
    match read pending:
        Read::Ready item:
            let ended terminal item.channel
            let final terminal refused close ended 31
            assert is_none finish final
            item.message
        Read::Empty next: test_fail "終了時に値を失った"
        Read::Closed next: test_fail "未読の値を飛ばした"
```

## 空のまま終了した通信路

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *
#import "core/option" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let initial %Channel i32 new
    match read close close initial:
        Read::Closed next: if is_none finish next 1 0
        Read::Empty next: test_fail "未着"
        Read::Ready item: test_fail "値が増えた"
```

## 通信路の利用終了時に残った値の回収

受け付け中でも終了後でも、`finish` は未読の値を元の型で返す。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *
#import "core/option" as *
#import "core/test" as *

linear enum Ticket:
    Open %i32

fn queued %fn i32 Channel Ticket \n:
    let initial %Channel Ticket new
    match write initial Ticket::Open n:
        Write::Accepted next: next
        Write::Full rejected: test_fail "満杯"
        Write::Closed rejected: test_fail "終了済み"

fn recover %fn Channel Ticket i32 \input:
    match finish input:
        Option::None: test_fail "未読の値を失った"
        Option::Some message:
            match message:
                Ticket::Open n: n

fn main %fn void i32 \void:
    assert_eq 17 recover queued 17
    recover close queued 42
```

## タスクへの通知とメッセージの受け渡し

受信側の待機後に送信する。送信を受理した場合にだけ入力通知を発行し、待機条件を満たしたタスクを再開する。
通知記録と通信路の `read` は先頭の引数の型で区別する。

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/state" as task
#import "core/task/notify" as *
#import "core/task/executor" as executor
#import "core/task/channel" as *
#import "core/option" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let state task::spawn task::new 5
    let id task::token state
    let paused suspend task::begin state id id empty 1
    assert task::waiting paused
    let initial %Channel i32 new
    match write initial 23:
        Write::Accepted next:
            let inbox send empty paused id 1
            let active resume paused inbox 1
            assert_eq 1 read inbox id
            assert_eq 5 executor::next executor::update 0 active -1
            match read next:
                Read::Ready item:
                    assert is_none finish item.channel
                    item.message
                Read::Empty remaining: test_fail "通知後に未着"
                Read::Closed remaining: test_fail "通知後に終端"
        Write::Full rejected: test_fail "満杯"
        Write::Closed rejected: test_fail "終了済み"
```

## 書き込みに渡した通信路の再使用

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *
#import "core/option" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let initial %Channel i32 new
    match write initial 17:
        Write::Accepted next:
            let _ finish next
            unwrap_or finish initial 0
        Write::Full rejected: test_fail "満杯"
        Write::Closed rejected: test_fail "終了済み"
```

## 送信した線型値の再使用

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *
#import "core/option" as *
#import "core/test" as *

linear enum Ticket:
    Open %i32

fn redeem %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open n: n

fn main %fn void i32 \void:
    let initial %Channel Ticket new
    let message Ticket::Open 17
    match write initial message:
        Write::Accepted next:
            let _ redeem unwrap finish next
            redeem message
        Write::Full rejected: test_fail "満杯"
        Write::Closed rejected: test_fail "終了済み"
```

## 空の通信路の放置

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *

fn main %fn void i32 \void:
    let initial %Channel i32 new
    0
```

## 送信結果に含まれる所有者の放置

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *

fn main %fn void i32 \void:
    let initial %Channel i32 new
    let _ write initial 17
    0
```

## 受信した値だけを取り出した後の通信路の放置

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let initial %Channel i32 new
    let full match write initial 17:
        Write::Accepted next: next
        Write::Full rejected: test_fail "満杯"
        Write::Closed rejected: test_fail "終了済み"
    match read full:
        Read::Ready item: item.message
        Read::Empty next: test_fail "未着"
        Read::Closed next: test_fail "終端"
```

## 利用終了時に返された線型値の放置

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/channel" as *
#import "core/option" as *
#import "core/test" as *

linear enum Ticket:
    Open %i32

fn main %fn void i32 \void:
    let initial %Channel Ticket new
    match write initial Ticket::Open 17:
        Write::Accepted next:
            let _ finish close next
            0
        Write::Full rejected: test_fail "満杯"
        Write::Closed rejected: test_fail "終了済み"
```
