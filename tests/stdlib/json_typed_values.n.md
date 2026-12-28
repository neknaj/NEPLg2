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
    match %Option bool extract value:
        Option::Some b:
            assert eq b expected
        Option::None:
            assert false
    assert eq unwrap_ok serialize copy text

fn main %fn void i32 \void:
    check_bool JsonValue::Bool true true "true"
    check_bool JsonValue::Bool false false "false"
    check_bool json true true "true"
    check_bool json false false "false"
    match %Option bool extract JsonValue::Number 1:
        Option::None:
            1
        Option::Some _:
            0
```

## 引数の型と戻り型から各オーバーロードを選択する

`json` の引数が整数の 0、真偽値の `false`、文字列の `"0"` の場合、各値を異なる種類として保持する。指定した戻り型と値の種類が異なるときは `Option::None` を返す。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/encoding/json" as *
#import "core/option" as *
#import "core/result" as *
#import "core/math" as *
#import "core/str" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let number json 0
    let flag json false
    let text json "0"
    let result %Option i32 extract number
    assert eq unwrap_or result 1 0
    assert is_none %Option bool extract number
    assert is_none %Option i32 extract flag
    assert is_none %Option i32 extract text
    assert eq unwrap_or %Option str extract text "" "0"
    assert eq unwrap_ok serialize number "0"
    assert eq unwrap_ok serialize flag "false"
    assert eq unwrap_ok serialize text "\"0\""
    assert is_none %Option JsonArray extract json "[]"
    let value json_object_new |> unwrap_ok |> finish |> unwrap_ok |> json
    assert is_none %Option JsonArray extract value
    match %Option JsonObject extract value:
        Option::Some obj:
            assert eq serialize obj "{}"
        Option::None:
            assert false
    1
```

## 戻り型の指定がなく候補が複数あるときは取り出しを拒否する

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/encoding/json" as *

fn main %fn void i32 \void:
    let _ extract json true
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
        |> push json false |> unwrap_ok
        |> push json 12345 |> unwrap_ok
        |> push json true |> unwrap_ok
    let a unwrap_or get &values 0 JsonValue::Null
    let b unwrap_or get &values 1 JsonValue::Null
    let c unwrap_or get &values 2 JsonValue::Null
    free values
    assert eq unwrap_ok serialize a "false"
    assert eq unwrap_ok serialize b "12345"
    assert eq unwrap_ok serialize c "true"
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
    match %Option str extract json "hello":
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
        |> push json 1 |> unwrap_ok
        |> push json true |> unwrap_ok
        |> finish |> unwrap_ok
    match %Option JsonArray extract json arr:
        Option::Some xs:
            if eq serialize xs "[1,true]" 2 0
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
        |> push json 1 |> unwrap_ok
        |> push json true |> unwrap_ok
        |> finish |> unwrap_ok
    let out:
        json_object_new |> unwrap_ok
        |> push json_member "name" json "nepl" |> unwrap_ok
        |> push json_member "items" json arr |> unwrap_ok
        |> finish |> unwrap_ok
        |> json |> serialize |> unwrap_ok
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
    let out %str unwrap_ok serialize json "a\"b\\c\n";
    if eq out "\"a\\\"b\\\\c\\n\"" 1 0
```

## 文字列の値に整数を格納できない

neplg2:test[compile_fail]
diag_codes: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *

fn main %impure fn void i32 \void:
    let _ JsonValue::String 0
    0
```

## オブジェクトの値に整数を格納できない

neplg2:test[compile_fail]
diag_codes: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *

fn main %impure fn void i32 \void:
    let _ JsonValue::Object 0
    0
```

## 配列の値に整数を格納できない

neplg2:test[compile_fail]
diag_codes: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "alloc/encoding/json" as *

fn main %impure fn void i32 \void:
    let _ JsonValue::Array 0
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
        |> push json -2147483648 |> unwrap_ok
        |> push json 0 |> unwrap_ok
        |> push json 2147483647 |> unwrap_ok
        |> finish |> unwrap_ok
    let obj:
        json_object_new |> unwrap_ok
        |> push json_member "a" json arr |> unwrap_ok
        |> push json_member "b" json arr |> unwrap_ok
        |> finish |> unwrap_ok
    assert eq serialize arr "[null,-2147483648,0,2147483647]"
    assert eq serialize obj "{\"a\":[null,-2147483648,0,2147483647],\"b\":[null,-2147483648,0,2147483647]}"
    let empty_array json_array_new |> unwrap_ok |> finish |> unwrap_ok
    let empty_object json_object_new |> unwrap_ok |> finish |> unwrap_ok
    assert eq serialize empty_array "[]"
    assert eq serialize empty_object "{}"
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
diag_code: resource.owner.use_after_move
diag_span: 9:10
```neplg2
#entry main
#target core
#import "alloc/encoding/json" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let pending json_object_new |> unwrap_ok
    let next push pending json_member "k" json_null |> unwrap_ok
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
    let _ json pending
    0
```
