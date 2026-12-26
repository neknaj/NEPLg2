# json_typed_values.n.md

## JSON の真偽値をコピーして読み出し、直列化する

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#import "alloc/encoding/json" as *
#import "core/option" as *
#import "core/math" as *
#import "core/str" as *
#import "core/test" as *

fn check_bool %fn JsonValue fn bool fn str unit \value\expected\text:
    let copy value
    match json_as_bool value:
        Option::Some b:
            assert eq b expected
        Option::None:
            assert false
    assert eq json_serialize copy text

fn main %fn void i32 \void:
    check_bool (JsonValue::Bool true) true "true"
    check_bool (JsonValue::Bool false) false "false"
    check_bool (json_bool true) true "true"
    check_bool (json_bool false) false "false"
    match json_as_bool (JsonValue::Number 1):
        Option::None:
            1
        Option::Some _:
            0
```

## 配列の隣り合う要素に真偽値と数値を格納する

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#import "alloc/collections/vec" as *
#import "alloc/encoding/json" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let values %Vec JsonValue:
        unwrap_ok new
        |> push (json_bool false) |> unwrap_ok
        |> push (json_number 12345) |> unwrap_ok
        |> push (json_bool true) |> unwrap_ok
    let a unwrap_or (get &values 0) JsonValue::Null
    let b unwrap_or (get &values 1) JsonValue::Null
    let c unwrap_or (get &values 2) JsonValue::Null
    free values
    assert eq (json_serialize a) "false"
    assert eq (json_serialize b) "12345"
    assert eq (json_serialize c) "true"
    1
```

## 真偽値に整数を格納できない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#import "alloc/encoding/json/types" as *

fn main %fn void i32 \void:
    let _ JsonValue::Bool 2
    0
```

## json_string_payload_is_typed_str

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *
#import "alloc/string" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    match json_as_string json_string "hello":
        Option::Some s:
            if eq s "hello" 1 0
        Option::None:
            0
```

## json_array_payload_is_typed_fragment

neplg2:test
ret: 2
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *
#import "core/option" as *
#import "core/result" as *
#import "alloc/string" as *

fn main %impure fn void i32 \void:
    let arr0 %JsonArray unwrap_ok json_array_new;
    let arr1 %JsonArray unwrap_ok json_array_push arr0 json_number 1;
    let arr2 %JsonArray unwrap_ok json_array_push arr1 json_bool true;
    match json_as_array json_array arr2:
        Option::Some xs:
            if eq json_serialize json_array xs "[1,true]" 2 0
        Option::None:
            0
```

## json_object_nested_serialize

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *
#import "alloc/string" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let arr0 %JsonArray unwrap_ok json_array_new;
    let arr1 %JsonArray unwrap_ok json_array_push arr0 json_number 1;
    let arr2 %JsonArray unwrap_ok json_array_push arr1 json_bool true;
    let obj0 %JsonObject unwrap_ok json_object_new;
    let obj1 %JsonObject unwrap_ok json_object_push obj0 "name" json_string "nepl";
    let obj2 %JsonObject unwrap_ok json_object_push obj1 "items" json_array arr2;
    let out %str json_serialize json_object obj2;
    if eq out "{\"name\":\"nepl\",\"items\":[1,true]}" 1 0
```

## json_serialize_escapes_string_body

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *
#import "alloc/string" as *

fn main %impure fn void i32 \void:
    let out %str json_serialize json_string "a\"b\\c\n";
    if eq out "\"a\\\"b\\\\c\\n\"" 1 0
```

## json_string_rejects_raw_handle_at_compile_time

neplg2:test[compile_fail]
diag_codes: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *

fn main %impure fn void i32 \void:
    let _v %JsonValue json_string 0;
    0
```

## json_object_rejects_raw_handle_at_compile_time

neplg2:test[compile_fail]
diag_codes: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *

fn main %impure fn void i32 \void:
    let _v %JsonValue json_object 0;
    0
```

## json_array_rejects_raw_handle_at_compile_time

neplg2:test[compile_fail]
diag_codes: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *

fn main %impure fn void i32 \void:
    let _v %JsonValue json_array 0;
    0
```
