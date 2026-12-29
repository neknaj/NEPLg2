# ブロック崩しの状態遷移と衝突

ゲーム本体のモデルに移動と時間経過を与え、パドルの移動限界、反射、落球、残機、得点、全消去を検査する。ウィンドウや書体は使用しない。

neplg2:test
ret: 0
```neplg2
#entry verify
#target std
#indent 4
#no_prelude
#import "core/test" as *
#import "../../examples/gui_breakout" as *
#import "core/math" as *
#import "core/traits/copy" as *
#import "core/gui/collision" as *

fn launch %fn Motion fn i32 fn i32 BreakoutModel \ball\mask\lives:
    breakout_tick BreakoutModel BreakoutPhase::Playing 320 ball mask lives 0

fn ready %fn BreakoutModel bool \model:
    match model.phase:
        BreakoutPhase::Ready: true
        _: false

fn verify %fn void i32 \void:
    let initial breakout_init
    let left breakout_place initial -10
    let right breakout_place initial 650
    assert eq left.paddle 54
    assert eq right.paddle 586
    assert eq left.ball.px 54.0
    let playing breakout_toggle initial
    let frozen breakout_tick breakout_toggle playing 1
    assert eq frozen.paddle 320
    assert eq frozen.ball.py playing.ball.py
    let resumed breakout_tick breakout_toggle frozen -1
    assert eq resumed.paddle 312
    assert lt resumed.ball.py frozen.ball.py
    let lost launch Motion 30.0 403.0 0.0 5.0 initial.bricks 3
    assert ready lost
    assert eq lost.lives 2
    let last launch Motion 30.0 403.0 0.0 5.0 initial.bricks 1
    match last.phase:
        BreakoutPhase::GameOver: unit
        _: test_fail "残機なしでゲームが継続した"
    let retry breakout_toggle last
    assert eq retry.lives 3
    let toward_left launch Motion 286.0 357.0 0.0 6.0 initial.bricks 3
    let toward_right launch Motion 354.0 357.0 0.0 6.0 initial.bricks 3
    assert lt toward_left.ball.vx 0.0
    assert gt toward_right.ball.vx 0.0
    assert lt toward_right.ball.vy 0.0
    let under launch Motion 320.0 385.0 0.0 -5.0 initial.bricks 3
    assert eq under.ball.py 380.0
    let miss launch Motion 411.0 357.0 0.0 6.0 initial.bricks 3
    assert eq miss.ball.py 363.0
    let wall launch Motion 8.0 8.0 -5.0 -5.0 initial.bricks 3
    assert eq wall.ball.px 9.0
    assert eq wall.ball.py 9.0
    assert eq breakout_score &wall 0
    let hit launch Motion 40.0 128.0 0.0 -72.0 initial.bricks 3
    assert not breakout_visible &hit 20
    assert eq breakout_score &hit 10
    assert eq hit.ball.py 184.0
    let gap launch Motion 72.0 128.0 0.0 -12.0 initial.bricks 3
    assert eq breakout_score &gap 20
    let final launch Motion 40.0 28.0 0.0 5.0 1 3
    match final.phase:
        BreakoutPhase::Cleared: unit
        _: test_fail "全消去後もゲームが継続した"
    assert eq breakout_score &final 300
    0
```
