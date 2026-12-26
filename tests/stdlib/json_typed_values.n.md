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
#import "core/result" as *
#import "core/str" as *
#import "core/test" as *

fn check_bool %fn JsonValue fn bool fn str unit \value\expected\text:
    let copy value
    match json_as_bool value:
        Option::Some b:
            assert eq b expected
        Option::None:
            assert false
    assert eq (unwrap_ok serialize copy) text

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
    assert eq (unwrap_ok serialize a) "false"
    assert eq (unwrap_ok serialize b) "12345"
    assert eq (unwrap_ok serialize c) "true"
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
    let arr:
        json_array_new |> unwrap_ok
        |> push (json_number 1) |> unwrap_ok
        |> push (json_bool true) |> unwrap_ok
        |> finish |> unwrap_ok
    match json_as_array json_array arr:
        Option::Some xs:
            if eq (serialize xs) "[1,true]" 2 0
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
    let arr:
        json_array_new |> unwrap_ok
        |> push (json_number 1) |> unwrap_ok
        |> push (json_bool true) |> unwrap_ok
        |> finish |> unwrap_ok
    let out:
        json_object_new |> unwrap_ok
        |> push (json_member "name" (json_string "nepl")) |> unwrap_ok
        |> push (json_member "items" (json_array arr)) |> unwrap_ok
        |> finish |> unwrap_ok
        |> json_object |> serialize |> unwrap_ok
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
#import "core/result" as *

fn main %impure fn void i32 \void:
    let out %str unwrap_ok serialize json_string "a\"b\\c\n";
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

## 確定した配列を複数の項目が共有し、空の値も正しく出力する

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#import "alloc/encoding/json" as *
#import "core/result" as *
#import "core/str" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let arr:
        json_array_new |> unwrap_ok
        |> push json_null |> unwrap_ok
        |> push (json_number -2147483648) |> unwrap_ok
        |> push (json_number 0) |> unwrap_ok
        |> push (json_number 2147483647) |> unwrap_ok
        |> finish |> unwrap_ok
    let obj:
        json_object_new |> unwrap_ok
        |> push (json_member "a" (json_array arr)) |> unwrap_ok
        |> push (json_member "b" (json_array arr)) |> unwrap_ok
        |> finish |> unwrap_ok
    assert eq (serialize arr) "[null,-2147483648,0,2147483647]"
    assert eq (serialize obj) "{\"a\":[null,-2147483648,0,2147483647],\"b\":[null,-2147483648,0,2147483647]}"
    let empty_array json_array_new |> unwrap_ok |> finish |> unwrap_ok
    let empty_object json_object_new |> unwrap_ok |> finish |> unwrap_ok
    assert eq (serialize empty_array) "[]"
    assert eq (serialize empty_object) "{}"
    1
```

## 配列のビルダーを確定せずに放置すると解放漏れになる

neplg2:test[compile_fail]
diag_code: resource.owner.leak
```neplg2
#entry main
#target core
#import "alloc/encoding/json" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let pending json_array_new |> unwrap_ok
    0
```

## オブジェクトの追加で移動したビルダーは再利用できない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#import "alloc/encoding/json" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let pending json_object_new |> unwrap_ok
    let next push pending (json_member "k" json_null) |> unwrap_ok
    free pending
    free next
    0
```

## 確定前のビルダーを配列の値として使うことはできない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#import "alloc/encoding/json" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let pending json_array_new |> unwrap_ok
    let _ json_array pending
    0
```
