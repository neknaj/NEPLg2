# 期待型による空の配列の生成

## 期待型と非総称候補の優先順位

`Vec .T` と `ByteBuf` の両方を読み込む。期待型のある式ではその型を使う。期待型を指定しない式では、型引数を必要としない `ByteBuf` の定義を優先する。

neplg2:test
case: empty_vector_and_bytes
ret: 37
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "alloc/io/bytebuf" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn release_bytes %impure fn ByteBuf unit \bytes:
    assert_eq 0 len &bytes
    free bytes

fn main %impure fn void i32 \void:
    let initial %Vec i32 empty
    let bytes %ByteBuf empty
    let inferred empty
    assert_eq 0 len &initial
    assert_eq 0 cap &initial
    release_bytes bytes
    release_bytes inferred
    let data initial |> push 37 |> unwrap_ok
    assert gt cap &data 0
    let value unwrap get &data 0
    free data
    value
```

## 入れ子の戻り値と引数の期待型

`Result` と `Option` の内側にある配列の要素型を関数の戻り値から決める。隣接する二つの `empty` は、それぞれの引数に要求される型から選択する。

neplg2:test
case: empty_nested_result_and_arguments
ret: 7
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "alloc/collections/vec" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn fresh <.T> %fn void Result Option Vec .T StdErrorKind \void:
    Result::Ok some empty

fn consume %impure fn Vec str impure fn ByteBuf i32 \items\bytes:
    assert_eq 0 cap &items
    assert_eq 0 len &bytes
    free items
    free bytes
    7

fn main %impure fn void i32 \void:
    let ints %Vec i32 unwrap unwrap_ok fresh
    assert_eq 0 cap &ints
    free ints
    let inferred empty
    let bytes %ByteBuf inferred
    free bytes
    consume empty empty
```

## 期待型による具体型の選択

neplg2:test
case: empty_concrete_results
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "alloc/io/bytebuf" as *
#import "core/task/notify" as { empty }
#import "core/math" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let notice %i64 empty
    let data %Vec i32 empty
    let bytes %ByteBuf empty
    assert_eq extend_u 0 notice
    assert_eq 0 cap &data
    assert_eq 0 len &bytes
    free data
    free bytes
    1
```

## 複数の具体型による曖昧性

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/task/notify" as { empty }

fn main %fn void i32 \void:
    let value empty
    0
```

## インポート順を反転した場合の曖昧性

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/notify" as { empty }
#import "alloc/io/bytebuf" as *

fn main %fn void i32 \void:
    let value empty
    0
```
