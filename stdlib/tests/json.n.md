# stdlib/json.n.md

## json_main

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok,ok]
    ##: [0] ok
    ##: [1] ok
    ##: [2] ok
    ##: [3] ok
    ##: [4] ok
    ##: [5] ok
    ##: [6] ok
    ##: [7] ok
    ##: [8] ok
    ##: [9] ok
    ##: [10] ok
    ##: [11] ok
    ##: [12] ok
```neplg2

#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *
#import "core/option" as *
#import "core/result" as *
#import "alloc/string" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new;

    let empty json_null
    set checks checks_push checks check json_is_null empty
    set checks checks_push checks check is_none %Option bool extract empty
    set checks checks_push checks check is_none %Option i32 extract empty

    let truth json true
    match %Option bool extract truth:
        Option::Some v:
            set checks checks_push checks check v
        Option::None:
            set checks checks_push checks Result::Err "expected true"

    match %Option bool extract json false:
        Option::Some v:
            set checks checks_push checks check_ne true v
        Option::None:
            set checks checks_push checks Result::Err "expected false"
    set checks checks_push checks check is_none %Option i32 extract truth

    let number json 123
    match %Option i32 extract number:
        Option::Some v:
            set checks checks_push checks check_eq 123 v
        Option::None:
            set checks checks_push checks Result::Err "expected the number 123"
    set checks checks_push checks check is_none %Option bool extract number

    let text json "hello"
    match %Option str extract text:
        Option::Some s:
            set checks checks_push checks check_eq "hello" s
        Option::None:
            set checks checks_push checks Result::Err "expected the string hello"
    set checks checks_push checks check is_none %Option i32 extract text

    let items json_array_new |> unwrap_ok |> finish |> unwrap_ok |> json
    set checks checks_push checks check_ne true json_is_null items
    set checks checks_push checks check is_none %Option str extract items

    let record json_object_new |> unwrap_ok |> finish |> unwrap_ok |> json
    set checks checks_push checks check is_none %Option str extract record

    let shown checks_print_report checks
    checks_exit_code shown
```
