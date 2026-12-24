# 入れ子の関数の型パラメータ、値の取り込み、関数値

## outer_type_and_value

neplg2:test
ret: 12
```neplg2
#entry main
#target core
#no_prelude

fn outer <.T> %fn .T .T \x:
    fn inner <.U> %fn .U .T \_: x
    inner true

fn main %fn void i32 \void:
    if outer true outer 12 0
```

## shadowed_generic_parameter

neplg2:test[compile_fail]
diag_code: type.return.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn outer <.T> %fn .T .T \x:
    fn inner <.T> %fn .T .T \_: x
    x

fn main %fn void i32 \void:
    outer 7
```

## a_label_before_the_function

neplg2:test[compile_fail]
diag_code: type.return.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let a %.K 5
    fn read %fn void .K \void: true
    a
```

## a_label_before_the_function_body

neplg2:test[compile_fail]
diag_code: type.annotation.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let a %.K 5
    fn read %fn void bool \void:
        let b %.K true
        b
    a
```

## lexical_capture_through_a_sibling

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 37
    fn call <.U> %fn .U i32 \x: read x
    fn read <.T> %fn .T i32 \_: x
    call 5
```

## lexical_capture_through_a_nested_block

neplg2:test
ret: 41
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 41
    fn read <.T> %fn .T i32 \_: x
    block:
        let x 5
        read true
```

## overloads_capture_independently

neplg2:test
ret: 8
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 21
    fn choose %fn bool i32 \_: x
    fn choose %fn i32 i32 \v: v
    fn no_capture %fn i32 i32 \v: choose v
    let f @no_capture
    f 8
```

## transitive_capture_as_value

neplg2:test[compile_fail]
diag_code: type.function_value.capturing_unsupported
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 21
    fn read %fn bool i32 \_: x
    fn forward %fn bool i32 \b: read b
    let f @forward
    f true
```

## function_values_have_independent_type_arguments

neplg2:test
ret: 12
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    fn id <.T> %fn .T .T \x: x
    let a %fn bool bool @id
    let b %fn i32 i32 @id
    if a true b 12 0
```

## generic_value_needs_type_arguments

neplg2:test[compile_fail]
diag_code: type.generic_call.unresolved_type_args
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    fn id <.T> %fn .T .T \x: x
    let f @id
    0
```

## function_annotation_checks_parameter_types

neplg2:test[compile_fail]
diag_code: type.annotation.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn identity %fn i32 i32 \x: x

fn main %fn void i32 \void:
    let f %fn bool i32 @identity
    0
```

## indirect_call_checks_parameter_types

neplg2:test[compile_fail]
diag_code: type.argument.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn identity %fn i32 i32 \x: x

fn main %fn void i32 \void:
    let f @identity
    f true
```

## trait_bounds_on_function_values

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#target core
#no_prelude

trait Show:
    fn show %fn Self i32 \x: x
impl Show for i32:
    fn show %fn i32 i32 \x: x

fn main %fn void i32 \void:
    fn display <.T: Show> %fn .T i32 \x: Show::show x
    let f %fn bool i32 @display
    f true
```

## recursive_capture

neplg2:test
ret: 31
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 31
    fn first <.A> %fn .A i32 \a: second a true
    fn second <.B> %fn .B fn bool i32 \b\stop: if stop x first b
    first 7
```
