# 表示領域の座標変換

設計寸法と実寸を各軸で 1 から 16 まで変化させ、拡大・縮小後の境界と入力位置の対応を検査する。

## 矩形の隣接と全画素の逆変換

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude

#import "core/gui" as *
#import "core/gui/viewport" as *
#import "core/math" as *
#import "core/option" as *
#import "core/test" as *

//: 設計上の各単位区画を順に配置し、その区画に含まれる全画素を逆変換する。
fn check %fn i32 fn i32 unit \source\target:
    let view viewport gui_size_new source source gui_size_new target target
    let mut edge %i32 0
    let mut index %i32 0
    while lt index source:
        do:
            let point place &view gui_point_new index index
            let rect place &view gui_rect_new index index 1 1
            assert_eq edge x &point
            assert_eq edge y &point
            assert_eq edge x &rect
            assert_eq edge y &rect
            assert_eq width &rect height &rect
            let limit gui_rect_right &rect
            assert ge limit edge
            while lt edge limit:
                do:
                    match unproject &view gui_point_new edge edge:
                        Option::Some pixel:
                            assert_eq index x &pixel
                            assert_eq index y &pixel
                        Option::None: test_fail "領域内の画素"
                    set edge add edge 1
            set index add index 1
    assert_eq target edge
    assert is_none unproject &view gui_point_new -1 0
    assert is_none unproject &view gui_point_new 0 -1
    assert is_none unproject &view gui_point_new target 0
    assert is_none unproject &view gui_point_new 0 target

fn main %fn void i32 \void:
    let mut source %i32 1
    while le source 16:
        do:
            let mut target %i32 1
            while le target 16:
                do:
                    check source target
                    set target add target 1
            set source add source 1
    0
```

## 座標の丸めと整数の境界値

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude

#import "core/gui" as *
#import "core/gui/viewport" as *
#import "core/math" as *
#import "core/option" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let view viewport gui_size_new 2 3 gui_size_new 3 6
    let copied %Viewport view
    let midpoint place &copied gui_point_new 1 1
    assert_eq 2 x &midpoint
    assert_eq 2 y &midpoint
    let outside place &view gui_point_new -1 -3
    assert_eq -1 x &outside
    assert_eq -6 y &outside
    assert_eq 15 font_size &view 10
    let narrow viewport gui_size_new 4 8 gui_size_new 4 2
    assert_eq 1 font_size &narrow 1
    assert_eq 3 font_size &narrow 10
    let empty viewport gui_size_new 0 10 gui_size_new 8 8
    let flat place &empty gui_rect_new 1 0 10 10
    assert_eq 0 width &flat
    assert_eq 8 height &flat
    assert is_none unproject &empty gui_point_new 0 0
    let hidden viewport gui_size_new 10 10 gui_size_new 8 0
    assert is_none unproject &hidden gui_point_new 0 0
    assert_eq 1 font_size &hidden 16
    let maximum %i32 2147483647
    let large viewport gui_size_new maximum maximum gui_size_new maximum maximum
    let wide place &large gui_rect_new 2147483646 -2147483648 maximum maximum
    assert_eq 2147483646 x &wide
    assert_eq -2147483648 y &wide
    assert_eq 1 width &wide
    assert_eq maximum height &wide
    let corner unwrap unproject &large gui_point_new 2147483646 2147483646
    assert_eq 2147483646 x &corner
    assert_eq 2147483646 y &corner
    let expanded viewport gui_size_new 1 1 gui_size_new maximum maximum
    let far place &expanded gui_point_new maximum -2147483648
    assert_eq maximum x &far
    assert_eq -2147483648 y &far
    assert_eq maximum font_size &expanded maximum
    0
```

## 寸法変更と閉鎖要求

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude

#import "core/gui" as *
#import "core/gui/viewport" as *
#import "core/math" as *
#import "core/option" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let initial gui_size_new 32 20
    let next gui_size_new 13 75
    let changed gui_event_window window_event_new WindowEventKind::Resized next
    let size unwrap resize initial changed
    assert_eq 13 width &size
    assert_eq 75 height &size
    let minimized gui_event_window window_event_new WindowEventKind::Resized gui_size_new 0 0
    let previous unwrap resize size minimized
    assert_eq 13 width &previous
    assert_eq 75 height &previous
    let focus gui_event_window window_event_new WindowEventKind::Focused initial
    let kept unwrap resize size focus
    assert_eq 13 width &kept
    assert_eq 75 height &kept
    let close gui_event_window window_event_new WindowEventKind::CloseRequested initial
    assert is_none resize size close
    assert is_none resize size gui_event_lifecycle LifecycleEvent::Stopped
    assert is_some resize size gui_event_lifecycle LifecycleEvent::Suspended
    0
```
