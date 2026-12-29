# GUI の共通入力処理

## 表示矩形と画像の座標変換

表示位置と表示矩形にはミリ画素、画像寸法には画素を用いる。負の座標、右端と下端、表示倍率の変更、寸法の上限を検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/gui/geometry" as *
#import "core/option" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let image gui_size_new 4 2
    let original gui_rect_new 0 0 4000 2000
    let last unwrap gui_point_to_image gui_point_new 3999 1999 original image
    assert_eq 3 x &last
    assert_eq 1 y &last
    assert is_none gui_point_to_image gui_point_new -1 0 original image
    assert is_none gui_point_to_image gui_point_new 0 -1 original image
    assert is_none gui_point_to_image gui_point_new 4000 0 original image
    assert is_none gui_point_to_image gui_point_new 0 2000 original image
    let enlarged gui_rect_new 1200 300 6000 3000
    let first unwrap gui_point_to_image gui_point_new 1200 300 enlarged image
    assert_eq 0 x &first
    assert_eq 0 y &first
    let before unwrap gui_point_to_image gui_point_new 2699 1799 enlarged image
    assert_eq 0 x &before
    assert_eq 0 y &before
    let next unwrap gui_point_to_image gui_point_new 2700 1800 enlarged image
    assert_eq 1 x &next
    assert_eq 1 y &next
    assert is_none gui_point_to_image gui_point_new 1199 300 enlarged image
    assert is_none gui_point_to_image gui_point_new 1200 299 enlarged image
    assert is_none gui_point_to_image gui_point_new 7200 300 enlarged image
    assert is_none gui_point_to_image gui_point_new 1200 3300 enlarged image
    let origin gui_point_new 0 0
    assert is_none gui_point_to_image origin gui_rect_new 0 0 0 2000 image
    assert is_none gui_point_to_image origin gui_rect_new 0 0 2000 -1 image
    assert is_none gui_point_to_image origin original gui_size_new -1 2
    assert is_none gui_point_to_image origin original gui_size_new 2 0
    let large gui_rect_new 1 1 2147483647 2147483647
    let limit gui_point_new 2147483647 2147483647
    let wide unwrap gui_point_to_image limit large gui_size_new 2147483647 2147483647
    assert_eq 2147483646 x &wide
    assert_eq 2147483646 y &wide
    let shifted gui_rect_new -2147483648 -2147483648 2147483647 2147483647
    assert is_none gui_point_to_image limit shifted image
    let negative unwrap gui_point_to_image gui_point_new -2 -2 shifted image
    assert_eq 3 x &negative
    assert_eq 1 y &negative
    0
```

## 主ボタンの押下と解放、複数のポインター、割り込み

同じ操作を持つ別のボタンと、再描画で操作が変わったボタンを区別する。別の指の移動、解放、取消とタイマーは最初の押下を保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/gui" as *
#import "core/option" as *
#import "core/test" as *

fn touch %fn PointerEventKind fn i32 fn PointerButton GuiEvent \kind\id\button:
    gui_event_pointer pointer_event_new kind id gui_point_new 3 2 button

fn no_action %fn PointerStep PointerCapture \step:
    assert is_none pointer_action &step
    pointer_capture &step

fn main %fn void i32 \void:
    let first some pointer_target widget_id_new 4 action_id_new 7
    let second some pointer_target widget_id_new 5 action_id_new 7
    let replaced some pointer_target widget_id_new 4 action_id_new 8
    let down touch PointerEventKind::Down 1 PointerButton::Primary
    let up touch PointerEventKind::Up 1 PointerButton::Primary
    let idle PointerCapture::Idle
    let pressed no_action pointer_step idle down first
    let other no_action pointer_step pressed touch PointerEventKind::Down 2 PointerButton::Primary second
    let moved no_action pointer_step other touch PointerEventKind::Move 2 PointerButton::Primary none
    let released no_action pointer_step moved touch PointerEventKind::Up 2 PointerButton::Primary first
    let retained no_action pointer_step released touch PointerEventKind::Cancel 2 PointerButton::None none
    let tick no_action pointer_step retained gui_event_timer timer_event_new 2 17 none
    let resize no_action pointer_step tick gui_event_window window_event_new WindowEventKind::Resized gui_size_new 80 40 none
    let activated pointer_step resize up first
    let action unwrap pointer_action &activated
    assert_eq 7 action_id_raw &action
    let _ no_action pointer_step pointer_capture &activated up first
    let _ no_action pointer_step idle up first
    let outside no_action pointer_step idle down none
    let _ no_action pointer_step outside up first
    let missed no_action pointer_step pressed up none
    let _ no_action pointer_step missed up first
    let _ no_action pointer_step pressed up second
    let _ no_action pointer_step pressed up replaced
    let secondary no_action pointer_step idle touch PointerEventKind::Down 1 PointerButton::Secondary first
    let _ no_action pointer_step secondary up first
    let _ no_action pointer_step pressed touch PointerEventKind::Up 1 PointerButton::Middle first
    let cancelled no_action pointer_step pressed touch PointerEventKind::Cancel 1 PointerButton::None first
    let _ no_action pointer_step cancelled up first
    let blurred no_action pointer_step pressed gui_event_window window_event_new WindowEventKind::Unfocused gui_size_new 80 40 none
    let _ no_action pointer_step blurred up first
    let closed no_action pointer_step pressed gui_event_window window_event_new WindowEventKind::CloseRequested gui_size_new 80 40 none
    let _ no_action pointer_step closed up first
    let suspended no_action pointer_step pressed gui_event_lifecycle LifecycleEvent::Suspended none
    let _ no_action pointer_step suspended up first
    let stopped no_action pointer_step pressed gui_event_lifecycle LifecycleEvent::Stopped none
    let _ no_action pointer_step stopped up first
    0
```

## ポインターとキーボードが同じウィジェットの操作を選ぶ

拡大前に押下し、拡大後に同じ対象で解放する。別の対象、空白、無効になったボタンでの解放を区別する。キーボードで同じ対象に移動し、確定操作が同一の値を返すことを検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/gui" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/gui/app" as *
#import "alloc/gui/layout" as *
#import "alloc/gui/tree" as *
#import "alloc/gui/widget" as *
#import "alloc/gui/routing" as *
#import "std/gui/keymap" as *

fn input %fn PointerEventKind fn GuiPoint GuiEvent \kind\point:
    gui_event_pointer pointer_event_new kind 1 point PointerButton::Primary

fn key %fn KeyboardEventKind fn i32 fn i32 Option FocusRouteCommand \kind\code\modifiers:
    let map focus_key_map_default
    keyboard_event_to_focus_route_command &map keyboard_event_from_key_code kind code modifiers

fn moved_to %fn FocusRouteResult Option WidgetId \result:
    match result:
        FocusRouteResult::MoveFocus id: some id
        _: none

fn activated %fn FocusRouteResult Option ActionId \result:
    match result:
        FocusRouteResult::Emit event:
            match event:
                GuiEvent::Action action: some action
                _: none
        _: none

fn main %fn void i32 \void:
    let root_id widget_id_new 1
    let left_id widget_id_new 2
    let right_id widget_id_new 3
    let hint layout_hint_fixed 10 10
    let root widget_label root_id "root" layout_hint_fixed 40 10
    let left_config button_config left_id "A" action_id_new 7
    let right_config button_config right_id "B" action_id_new 8
    let left widget_button left_config hint
    let right widget_button right_config hint
    let disabled widget_descriptor left_id button left_config hint true true "A"
    let base view_tree_single root
    let one unwrap_ok view_tree_add_child base left
    let tree unwrap_ok view_tree_add_child one right
    let inactive unwrap_ok view_tree_add_child base disabled
    let root_layout layout_tree_single layout_node root_id gui_rect_new 0 0 40 10
    let first unwrap_ok layout_tree_add_child root_layout layout_node left_id gui_rect_new 0 0 10 10
    let layout unwrap_ok layout_tree_add_child first layout_node right_id gui_rect_new 10 0 10 10
    let image gui_size_new 40 10
    let down_point unwrap gui_point_to_image gui_point_new 2000 1000 gui_rect_new 0 0 40000 10000 image
    let up_point unwrap gui_point_to_image gui_point_new 8000 2000 gui_rect_new 0 0 80000 20000 image
    let down input PointerEventKind::Down down_point
    let up input PointerEventKind::Up up_point
    let other input PointerEventKind::Up gui_point_new 12 1
    let outside input PointerEventKind::Down gui_point_new 28 1
    let start route_pointer_event &tree &layout PointerCapture::Idle down
    assert is_none pointer_action &start
    let capture pointer_capture &start
    let end_same route_pointer_event &tree &layout capture up
    let action unwrap pointer_action &end_same
    assert_eq 7 action_id_raw &action
    let end_other route_pointer_event &tree &layout capture other
    assert is_none pointer_action &end_other
    let end_disabled route_pointer_event &inactive &layout capture up
    assert is_none pointer_action &end_disabled
    let blank route_pointer_event &tree &layout PointerCapture::Idle outside
    let over route_pointer_event &tree &layout pointer_capture &blank other
    assert is_none pointer_action &over
    let tab unwrap key KeyboardEventKind::KeyDown 9 0
    let shift_tab unwrap key KeyboardEventKind::KeyDown 9 1
    let enter unwrap key KeyboardEventKind::KeyDown 13 0
    let space unwrap key KeyboardEventKind::KeyDown 32 0
    let a moved_to route_focus_command &tree none tab
    let b moved_to route_focus_command &tree a tab
    let again moved_to route_focus_command &tree b shift_tab
    let a_action unwrap activated route_focus_command &tree again enter
    let b_action unwrap activated route_focus_command &tree b space
    assert_eq action_id_raw &action action_id_raw &a_action
    assert_eq 8 action_id_raw &b_action
    assert is_none key KeyboardEventKind::KeyUp 13 0
    assert is_none key KeyboardEventKind::KeyUp 32 0
    0
```

## 前面の子を選択し、解放後にアリーナを回収する

重なった位置で後から配置した子を優先する。親だけに含まれる位置まで移動して解放した場合は操作を取り消す。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/gui" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/gui/app" as *
#import "alloc/gui/layout" as *
#import "alloc/gui/tree" as *
#import "alloc/gui/widget" as *
#import "alloc/gui/routing" as *

fn input %fn PointerEventKind fn i32 GuiEvent \kind\x:
    gui_event_pointer pointer_event_new kind 1 gui_point_new x 2 PointerButton::Primary

fn main %impure fn void i32 \void:
    let root_id widget_id_new 1
    let child_id widget_id_new 2
    let root_config button_config root_id "Parent" action_id_new 7
    let child_config button_config child_id "Child" action_id_new 8
    let root widget_button root_config layout_hint_fixed 20 5
    let child widget_button child_config layout_hint_fixed 10 5
    let base unwrap_ok view_tree_arena_single root
    let view unwrap_ok view_tree_arena_add_child base 0 child
    let initial unwrap_ok layout_tree_arena_single layout_node root_id gui_rect_new 0 0 20 5
    let layout unwrap_ok layout_tree_arena_add_child initial 0 layout_node child_id gui_rect_new 10 0 10 5
    let down route_pointer_event &view &layout PointerCapture::Idle input PointerEventKind::Down 10
    let capture pointer_capture &down
    let child_up route_pointer_event &view &layout capture input PointerEventKind::Up 19
    let parent_up route_pointer_event &view &layout capture input PointerEventKind::Up 9
    let outside route_pointer_event &view &layout capture input PointerEventKind::Up 20
    view_tree_arena_free view
    layout_tree_arena_free layout
    let action unwrap pointer_action &child_up
    assert_eq 8 action_id_raw &action
    assert is_none pointer_action &parent_up
    assert is_none pointer_action &outside
    0
```
