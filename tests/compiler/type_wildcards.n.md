# 型の `.` と変数名の `_`

## vec_items_follow_the_value

`filled` の第2引数が三つの要素型を決める。各関数の引数で推論結果を検査する。

neplg2:test
ret: 3
```neplg2
#entry main
#target std
#import "alloc/collections/vec" as *
#import "core/result" as *

fn int_len %fn &Vec i32 i32 \v: len v
fn float_len %fn &Vec f32 i32 \v: len v
fn text_len %fn &Vec str i32 \v: len v

fn main %impure fn void i32 \void:
    let xs %Vec . unwrap_ok filled 3 42
    let ys %Vec . unwrap_ok filled 2 3.5
    let zs %Vec . unwrap_ok filled 1 "hello"
    let n int_len &xs
    let _ float_len &ys
    let _ text_len &zs
    free xs
    free ys
    free zs
    n
```

## vec_new_requires_an_element_type

`new` は引数を取らない。`Vec` だけを指定しても、要素型とその型が満たすトレイトを決定できない。

neplg2:test[compile_fail]
diag_code: type.generic_call.unresolved_type_args
```neplg2
#entry main
#target std
#import "alloc/collections/vec" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let xs %Vec . unwrap_ok new
    free xs
    0
```

## type_label_is_shared_in_one_block

同じブロックで二度使った `.Item` は同じ型を指す。

neplg2:test[compile_fail]
diag_code: type.annotation.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let a %.Item 7
    let b %.Item true
    a
```

## anonymous_type_does_not_bind_a_variable

`_` は引数の位置を一つ占める。名前を持つ `_value` は参照できる。

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude

fn last %fn i32 fn bool fn i32 i32 \_\_\value: value

fn main %fn void i32 \void:
    let _ %. true
    let _ %. 4
    let _value 7
    last 3 false _value
```

## discard_evaluates_the_expression

`let _` の右辺は評価する。

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#no_prelude

fn fail %fn void i32 \void:
    #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    let _ fail
    0
```

## discard_cannot_be_read

`let _` は後で参照できる名前を導入しない。

neplg2:test[compile_fail]
diag_code: parser.identifier.reserved_keyword
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let _ 2
    _
```

## underscore_is_not_a_type

型の推論には `.` を使う。

neplg2:test[compile_fail]
diag_code: parser.identifier.reserved_keyword
```neplg2
#entry main
#target core
#no_prelude

struct Item<.T>:
    value %.T

fn main %fn void i32 \void:
    let x %Item _ Item 1
    0
```

## discard_runs_the_effect_once

`let _` で結果を使わない場合も、`observe` は一度だけ呼ばれる。

neplg2:test[normalize_newlines]
stdout: "once\n"
```neplg2
#entry main
#target std
#import "std/stdio" as *

fn observe %impure fn void i32 \void:
    println "once"
    7

fn main %impure fn void unit \void:
    let _ observe
    unit
```

## discard_moves_non_copy_value

`LocalToken` は `Copy` を実装していない。フィールドの `i32` は複製できるが、`let _ t` で `t` 全体を移動すると、2 回目の読み出しでエラーになる。

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core

struct LocalToken:
    raw %i32

fn main %fn void i32 \void:
    let t LocalToken 1
    let _ t
    let _ t
    0
```

## later_statement_cannot_specialize_a_function_value

neplg2:test[compile_fail]
diag_code: type.generic_call.unresolved_type_args
```neplg2
#entry main
#target core
#no_prelude

fn id <.T> %fn .T .T \x: x

fn main %fn void i32 \void:
    let f @id
    f 7
```
