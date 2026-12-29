# functions.rs 由来の doctest

このファイルは Rust テスト `functions.rs` を .n.md 形式へ機械的に移植したものです。移植が難しい（複数ファイルや Rust 専用 API を使う）テストは `skip` として残しています。
## function_basic_def_and_call

neplg2:test
ret: 42
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn inc %fn i32 i32 \x:
    add x 1

fn main %fn void i32 \void:
    inc 41
```

## function_basic_def_and_call_let

関数を `let` で定義し、`fn` による定義と同じ引数と戻り値を確認する。

neplg2:test
ret: 42
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

let inc %fn i32 i32 \x:
    add x 1

let main %fn void i32 \void:
    inc 41
```

## function_basic_def_and_call_without_type_annotation

推論できるならば型注釈は不要

neplg2:test
ret: 42
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

let inc \x:
    add x 1

fn main %fn void i32 \void:
    inc 41
```

## function_nested

ネストされた関数定義が通常の回帰テストとして実行されることを確認します。

neplg2:test
ret: 20
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    fn double %fn i32 i32 \x:
        mul x 2

    double 10
```

## function_alias

neplg2:test
ret: 30
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn add_nums %fn i32 fn i32 i32 \a\b:
    add a b

fn plus add_nums;
fn plus @add_nums;

fn main %fn void i32 \void:
    plus 10 20
```

## function_first_class

neplg2:test
ret: 25
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn square %fn i32 i32 \x:
    mul x x

fn apply %fn i32 fn fn i32 i32 i32 \val\func:
    func val

fn main %fn void i32 \void:
    apply 5 square
    apply 5 @square
```

## function_alias_target_not_found

neplg2:test[compile_fail]
diag_code: resolve.alias.target_not_found
```neplg2

#entry main
#indent 4
#target core

fn plus missing;

fn main %fn void i32 \void:
    0
```

## function_return

neplg2:test
ret: 15
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn add_op %fn i32 fn i32 i32 \a\b:
    add a b

fn sub_op %fn i32 fn i32 i32 \a\b:
    sub a b

fn get_op %fn bool fn i32 fn i32 i32 \con:
    if:
        cond con
        then:
            add_op;
            @add_op
        else:
            sub_op
            @sub_op

fn main %fn void i32 \void:
    let f get_op true
    f 10 5
```

## function_literal

neplg2:test
ret: 11
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let f %fn i32 i32 \x:
        add x 1

    f 10
```

## function_literal_no_args

neplg2:test
ret: 123
```neplg2

#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    let f %fn void i32 \void:
        123

    f
```

## function_recursive_factorial

neplg2:test
ret: 120
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn fact %fn i32 i32 \n:
    if le n 1:
        1
    else:
        mul n fact sub n 1

fn main %fn void i32 \void:
    fact 5
```

## function_first_class_literal

neplg2:test
ret: 30
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn apply %fn i32 fn fn i32 i32 i32 \val\func:
    func val

fn main %fn void i32 \void:
    // 関数リテラルを直接引数として渡す
    apply 10 \x:
        mul x 3
```

## function_nested_capture_variable

neplg2:test
ret: 15
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let y %i32 10;

    // ネストされた関数が外側のスコープの変数 'y' をキャプチャする
    fn add_y %fn i32 i32 \x:
        add x y

    add_y 5
```

## function_nested_capture_variable_let

neplg2:test
ret: 15
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let y %i32 10;

    // ネストされた関数が外側のスコープの変数 'y' をキャプチャする
    let add_y \x:
        add x y

    add_y 5
```

## function_return_minimal_single_expr_branches

neplg2:test
ret: 15
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn add_op %fn i32 fn i32 i32 \a\b:
    add a b

fn sub_op %fn i32 fn i32 i32 \a\b:
    sub a b

fn get_op %fn bool fn i32 fn i32 i32 \con:
    if:
        cond con
        then @add_op
        else @sub_op

fn main %fn void i32 \void:
    let f get_op true
    f 10 5
```

## function_recursive_factorial_if_layout_minimal

neplg2:test
ret: 120
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn fact %fn i32 i32 \n:
    if:
        cond le n 1
        then 1
        else mul n fact sub n 1

fn main %fn void i32 \void:
    fact 5
```

## function_nested_capture_variable_minimal

neplg2:test
ret: 15
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let y 10;
    fn add_y \x:
        add x y
    add_y 5
```

## function_value_capture_not_supported_yet

neplg2:test[compile_fail]
diag_code: type.function_value.capturing_unsupported
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let y 10;
    fn add_y \x:
        add x y
    let f @add_y;
    f 5
```

## function_ref_requires_callable_reports_diag_code

neplg2:test[compile_fail]
diag_code: type.function_ref.requires_callable
```neplg2

#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    let x %i32 1;
    let f @x;
    0
```

## variable_type_args_not_allowed_reports_diag_code

neplg2:test[compile_fail]
diag_code: type.variable.type_args_not_allowed
```neplg2

#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    let x %i32 1;
    x<i32>
```

## function_value_capture_not_supported_without_at

neplg2:test[compile_fail]
diag_code: type.function_value.capturing_unsupported
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn apply %fn i32 fn fn i32 i32 i32 \val\func:
    func val

fn main %fn void i32 \void:
    let y 10;
    fn add_y \x:
        add x y
    apply 5 add_y
```

## function_purity_check_pure_calls_impure

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
diag_span: 14:5
```neplg2

#entry main
#indent 4
#target std
#import "std/stdio" as *

// 値を表示してから元の値を返す。
fn impure_print %impure fn i32 i32 \x:
    println x;
    x

// 戻り型が一致しても純粋関数からの呼び出しを拒否する。
fn pure_caller %fn i32 i32 \x:
    impure_print x

fn main %fn void i32 \void:
    pure_caller 1
```

## function_purity_check_impure_calls_pure

neplg2:test
ret: 50
```neplg2

#entry main
#indent 4
#target std
#import "std/stdio" as *
#import "core/math" as *

// 純粋関数
fn pure_mul %fn i32 fn i32 i32 \a\b:
    mul a b

// 非純粋関数から純粋関数を呼び出す (これはOK)
fn impure_caller %impure fn i32 i32 \x:
    let res %i32 pure_mul x 10;
    println res;
    res

fn main %impure fn void i32 \void:
    impure_caller 5
```

## function_complex_call_precedence

neplg2:test
ret: 70
```neplg2

#entry main
#indent 4
#target core
#import "core/math" as *

fn inc %fn i32 i32 \x:
    add x 1

fn main %fn void i32 \void:
    // sub 100 mul inc 5 add 2 3
    // sub 100 mul 6 5
    // sub 100 30
    // => 70
    sub 100 mul inc 5 add 2 3
```

## effect 違反と戻り型の不一致の併発

純粋関数が `bool` を返す非純粋関数を呼び、その結果を `i32` として返す。呼び出し位置と戻り値の位置でそれぞれの誤りを報告する。

neplg2:test[compile_fail]
diag_codes: effect.pure.calls_impure, type.return.mismatch
diag_spans: ["9:22", "10:5"]
```neplg2
#entry main
#target core
#no_prelude

fn flag %impure fn i32 bool \x:
    true

fn main %fn void i32 \void:
    let result %bool flag 1
    result
```
