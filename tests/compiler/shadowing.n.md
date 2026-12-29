# シャドーイング（同名識別子）解決テスト

このファイルは、同名識別子が存在する場合の名前解決規則を確認します。
特に、`todo.md` にある「ローカル束縛を import/alias より優先する」要件に対応する最小ケースを先に固定します。

## local_value_over_imported_name

neplg2:test
ret: 8
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *
#import "alloc/string" as *

fn main %fn void i32 \void:
    let len %i32 7;
    add len 1
```

## nested_block_shadowing_keeps_outer_binding

neplg2:test
ret: 14
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let x %i32 10;
    let y %i32 block let x %i32 3; add x 1
    add x y
```

## local_function_over_imported_function

neplg2:test
ret: 7
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn add %fn i32 fn i32 i32 \a\b:
    sub a b

fn main %fn void i32 \void:
    add 10 3
```

## inner_function_over_outer_function

neplg2:test
ret: 14
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn f %fn i32 i32 \x:
    add x 1

fn main %fn void i32 \void:
    fn f %fn i32 i32 \x:
        mul x 2
    add f 3 f 4
```

## local_let_over_parameter_name

`add x 10` は仮引数の `x` を読む。次の `sub x 3` は初期化した局所変数を読む。

neplg2:test
ret: 12
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn calc %fn i32 i32 \x:
    let x %i32 add x 10;
    sub x 3

fn main %fn void i32 \void:
    calc 5
```

## branch_local_shadowing_does_not_leak

neplg2:test
ret: 11
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let x %i32 10;
    let y %i32 if:
        true
        then:
            let x %i32 1;
            x
        else:
            0
    add x y
```

## import_alias_name_shadowed_by_local_value

neplg2:test
ret: 8
```neplg2
#entry main
#indent 4
#target core
#import "core/result" as result
#import "core/math" as *

fn main %fn void i32 \void:
    let result %i32 3;
    add result 5
```

## value_name_and_callable_name_can_coexist

neplg2:test
ret: 10
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn plus %fn i32 fn i32 i32 \a\b:
    add a b

fn main %fn void i32 \void:
    let plus %i32 9;
    plus plus 1
```

## triple_nested_shadowing_prefers_nearest

neplg2:test
ret: 123
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let x %i32 1;
    let y %i32 block:
        let x 2;
        let z %i32 block:
            let x 3;
            x
        add mul x 10 z
    add mul x 100 y
```

## shadowing_inside_while_does_not_escape

neplg2:test
ret: 10
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let mut i %i32 0;
    let x %i32 10;
    while lt i 1:
        do:
            let x %i32 3;
            set i add i x;
    x
```

## shadowing_inside_match_arm

`Option::Some x` の `x` はその腕の中だけで有効であり、外側の `x` は `10` を保つ。

neplg2:test
ret: 11
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *
#import "core/option" as *

fn main %fn void i32 \void:
    let x %i32 10;
    let y %i32 match Option::Some 1:
        Option::Some x:
            add x 10
        Option::None:
            0
    add x sub y 10
```

## imported_function_name_shadowed_by_parameter

`add add 1` の先頭は二引数関数、続く `add` は仮引数の値を指す。

neplg2:test
ret: 8
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn plus_one_from %fn i32 i32 \add:
    add add 1

fn main %fn void i32 \void:
    plus_one_from 7
```

## hoist_nonmut_let_allows_forward_reference

`y` を計算する前に `x` を一度初期化する。

neplg2:test
ret: 9
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let y %i32 add x 4
    let x %i32 5
    y
```

## hoist_mut_let_disallows_forward_reference

可変の `x` は宣言前に参照できない。関数の末尾では宣言後の `x` を返す。

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
diag_span: 7:20
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let _ %i32 add x 4
    let mut x %i32 5
    x
```

## hoist_nested_fn_allows_forward_reference

neplg2:test
ret: 7
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    call_before 6
    fn call_before %fn i32 i32 \x:
        add x 1
```

## local_fn_shadowing_is_lexical

neplg2:test
ret: 31
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn f %fn i32 i32 \x:
    add x 1

fn g %fn i32 i32 \x:
    fn f %fn i32 i32 \y:
        mul y 10
    f x

fn main %fn void i32 \void:
    add g 3 f 0
```

## shadowing_builtin_like_name_len

neplg2:test
ret: 15
```neplg2
#entry main
#indent 4
#target core
#import "alloc/string" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let len %i32 5;
    let sum %i32 add len 10;
    sum
```

## let_noshadow_rejects_shadowing

neplg2:test[compile_fail]
diag_code: resolve.shadow.no_shadow_violation
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let noshadow x %i32 1;
    let x %i32 2;
    add x 1
```

## fn_same_signature_shadowing_warns_and_latest_wins

neplg2:test
ret: 2
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn f %fn i32 i32 \x:
    add x 1

fn f %fn i32 i32 \x:
    add x 2

fn main %fn void i32 \void:
    f 0
```

## fn_noshadow_same_signature_redefinition_is_error

neplg2:test[compile_fail]
diag_code: resolve.shadow.no_shadow_violation
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn noshadow f %fn i32 i32 \x:
    add x 1

fn f %fn i32 i32 \x:
    add x 2

fn main %fn void i32 \void:
    f 0
```

## fn_noshadow_allows_overload_with_different_signature

neplg2:test
ret: 3
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn noshadow f %fn i32 i32 \x:
    add x 1

fn f %fn f32 i32 \_x:
    100

fn main %fn void i32 \void:
    f 2
```

## std_test_noshadow_same_signature_redefinition_is_error

neplg2:test[compile_fail]
diag_code: resolve.shadow.no_shadow_violation
```neplg2
#entry main
#indent 4
#target std
#import "std/test" as *

fn assert_eq %fn i32 fn i32 TestAssertion \_a\_b:
    test_assertion_ok "override"

fn main %impure fn void unit \void:
    unit
```

## std_test_noshadow_allows_overload_with_different_signature

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"std_test_noshadow_allows_overload_with_different_signature\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"std overload remains available\" expected=\"0\" actual=\"0\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std
#import "std/test" as *

fn assert_eq %impure fn bool impure fn bool unit \_a\_b:
    unit

fn main %impure fn void i32 \void:
    let report:
        test_report_new "std_test_noshadow_allows_overload_with_different_signature"
        |> test_report_push assert_eq "std overload remains available" 0 0
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## std_stdio_noshadow_same_signature_redefinition_is_error

neplg2:test[compile_fail]
diag_code: resolve.shadow.no_shadow_violation
```neplg2
#entry main
#indent 4
#target std
#import "std/stdio" as *

fn print %impure fn str unit \_s:
    unit

fn main %impure fn void unit \void:
    unit
```

## std_stdio_noshadow_allows_overload_with_different_signature

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std
#import "std/stdio" as *

fn read_line %fn i32 str \_v:
    "ok"

fn main %fn void i32 \void:
    0
```

## let_mut_noshadow_is_invalid

neplg2:test[compile_fail]
diag_codes: parser.token.unexpected
```neplg2
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    let mut noshadow x %i32 1;
    x
```


## shadowing_import_alias_and_value_in_local_block

neplg2:test
ret: 6
```neplg2
#entry main
#indent 4
#target core
#import "core/result" as result
#import "core/math" as *

fn main %fn void i32 \void:
    let base %i32 1;
    let v %i32 block:
        let result %i32 5;
        result
    add base v
```

## hoist_initializes_the_owner_once

`first` と `second` が参照する `value` の初期化は、`first` の直前に一度だけ実行する。

neplg2:test[normalize_newlines]
stdout: "before\nvalue\nbetween\nafter\n"
```neplg2
#entry main
#target std
#import "std/stdio" as *

fn observe %impure fn void i32 \void:
    println "value"
    7

fn main %impure fn void unit \void:
    println "before"
    let first value
    println "between"
    let second value
    let value observe
    println "after"
    unit
```

## hoist_through_nested_function

`read` が外側の `x` を取り込むため、`read` の呼び出しより先に `x` を初期化する。

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let y read
    fn read %fn void i32 \void: x
    let x 5
    y
```

## hoist_rejects_a_cycle

`a` と `b` は互いの初期化を必要とする。

neplg2:test[compile_fail]
diag_code: resolve.initializer.cycle
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let a %i32 b
    let b %i32 a
    a
```

## hoist_cannot_advance_a_mutable_initializer

`a` は `later` を必要とする。この時点で `n` はまだ読めない。

neplg2:test[compile_fail]
diag_code: resolve.initializer.mutable_dependency
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let a %i32 later
    let mut n 5
    let later %i32 n
    a
```

## shadowing_same_block_keeps_old_value_in_the_initializer

新しい `x` は別の型を持てる。初期化式の `x` は一つ前の束縛を参照する。

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x true
    let x if x 7 0
    x
```

## hoist_cannot_copy_a_moved_value

前方参照が所有権を移した値を宣言後に再利用すると、二度目の参照を拒否する。

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
struct Item:
    value %i32

fn main %fn void i32 \void:
    let first later
    let later Item 5
    let _ later
    0
```

## 可変変数の宣言前の参照と戻り型の不一致

先頭の式では `x` が未定義である。末尾に置いた `let mut` の結果は `unit` であり、宣言した戻り型と異なる。

neplg2:test[compile_fail]
diag_codes: resolve.identifier.undefined, type.return.mismatch
diag_spans: ["7:9", "8:5"]
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    add x 4
    let mut x %i32 5
```

## 可変変数の宣言後の余分な値

`x` の宣言後は `add x 4` で二つの引数がそろう。同じ式の末尾に置いた値を拒否する。

neplg2:test[compile_fail]
diag_code: type.stack.extra_values
diag_span: 8:13
```neplg2
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let mut x %i32 5
    add x 4 7
```
