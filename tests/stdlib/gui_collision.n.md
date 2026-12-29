# 円と長方形の連続衝突判定

辺と角への接触時刻と法線を検査する。円の移動量が矩形の幅より大きい場合、角の手前で止まる場合、接線方向に移動する場合を区別する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/test" as *
#import "core/math" as *
#import "core/option" as *
#import "core/gui/geometry" as *
#import "core/gui/collision" as *

fn close_to %fn f32 fn f32 bool \actual\expected:
    lt abs sub actual expected 0.0001

fn hits %fn Motion fn f32 fn GuiRect fn Contact bool \m\r\box\expected:
    match sweep m r box:
        Option::None: false
        Option::Some actual:
            let time close_to actual.time expected.time
            let nx close_to actual.nx expected.nx
            let ny close_to actual.ny expected.ny
            and time and nx ny

fn main %fn void i32 \void:
    let box gui_rect_new 10 10 20 20
    assert hits Motion 0.0 14.0 80.0 0.0 2.0 box Contact 0.1 -1.0 0.0
    assert hits Motion 15.0 36.0 0.0 -8.0 2.0 box Contact 0.5 0.0 1.0
    assert hits Motion 0.0 0.0 14.0 12.0 5.0 box Contact 0.5 -0.6 -0.8
    assert is_none sweep Motion 0.0 0.0 5.0 5.0 5.0 box
    assert is_none sweep Motion 0.0 5.0 20.0 0.0 5.0 box
    assert is_none sweep Motion 5.0 15.0 -8.0 0.0 5.0 box
    assert is_none sweep Motion 5.0 15.0 0.0 0.0 5.0 box
    assert is_none sweep Motion 0.0 14.0 80.0 0.0 0.0 box
    let changed reflect Motion 2.0 5.0 3.0 4.0 Contact 0.5 -3.0 -4.0
    assert close_to changed.vx -3.0
    assert close_to changed.vy -4.0
    0
```
