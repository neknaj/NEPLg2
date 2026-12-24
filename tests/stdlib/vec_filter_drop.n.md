# Vec の選別と要素の破棄

## vec_filter_drops_only_rejected_items_before_free

各要素の `drop` が値を出力する。選別時に 1 と 3 を破棄し、区切り記号の後で出力側の 2 を破棄する。

neplg2:test
stdout: "13|2"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/vec" as *
#import "core/field" as field
#import "core/math" as *
#import "core/result" as *
#import "core/traits/drop" as *
#import "std/stdio" as *

struct DropPayload:
    value %i32

impl Drop for DropPayload:
    fn drop %impure fn &DropPayload unit \item:
        print_i32 *field::get_ref item "value"

fn is_even_payload %fn &DropPayload bool \item:
    eq rem_s *field::get_ref item "value" 2 0

fn recover_filter %impure fn Vec DropPayload impure fn StdErrorKind i32 \returned\_error:
    free returned
    1

fn main %impure fn void i32 \void:
    let input %Vec DropPayload:
        unwrap_ok new
        |> push (DropPayload 1) |> uwok
        |> push (DropPayload 2) |> uwok
        |> push (DropPayload 3) |> uwok
    match input |> filter @is_even_payload:
        Result::Ok out:
            let correct %bool eq len &out 1
            print "|"
            free out
            if correct 0 1
        Result::Err e:
            e |> vec_transform_error_with @recover_filter
```

## vec_filter_handles_empty_and_extreme_predicates

容量だけを確保した空の入力、全要素を破棄する入力、全要素を残す入力を順に検査する。最後の入力では `free` まで両方の要素が生存する。

neplg2:test
stdout: "|4||56"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/vec" as *
#import "core/field" as field
#import "core/math" as *
#import "core/result" as *
#import "core/traits/drop" as *
#import "std/stdio" as *

struct Item:
    value %i32

impl Drop for Item:
    fn drop %impure fn &Item unit \item:
        print_i32 *field::get_ref item "value"

fn reject %fn &Item bool \_:
    false

fn keep %fn &Item bool \_:
    true

fn main %impure fn void i32 \void:
    let empty %Vec Item unwrap_ok with_capacity 3
    let none %Vec Item empty |> filter @keep |> uwok
    let n0 %i32 len &none
    free none
    print "|"
    let lost %Vec Item:
        unwrap_ok new
        |> push (Item 4) |> uwok
        |> filter @reject |> uwok
    let n1 %i32 len &lost
    print "|"
    free lost
    let retained %Vec Item:
        unwrap_ok new
        |> push (Item 5) |> uwok
        |> push (Item 6) |> uwok
        |> filter @keep |> uwok
    let n2 %i32 len &retained
    print "|"
    free retained
    if and eq add n0 n1 0 eq n2 2 0 1
```
