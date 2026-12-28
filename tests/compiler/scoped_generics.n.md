# 条件式と字下げしたブロックの局所関数

## generic_functions_in_sibling_clauses

各節に同名の局所関数を宣言し、型引数と戻り値を独立に決定する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    if:
        cond:
            fn id <.T> %fn .T .T \x: x
            id true
        then:
            fn id <.T> %fn .T .T \x: x
            id 42
        else:
            fn id <.T> %fn .T .T \x: x
            id 1
```

## outer_type_and_value_in_branch

局所関数が仮引数とその型パラメータを外側の関数から取り込む。

neplg2:test
ret: 12
```neplg2
#entry main
#target core
#no_prelude

fn outer <.T> %fn .T .T \x:
    if true:
        then:
            fn inner <.U> %fn .U .T \_: x
            inner true
        else: x

fn main %fn void i32 \void: outer 12
```

## generic_parameter_shadowed_in_branch

内側の型パラメータを同名の外側の型に固定する定義を拒否する。

neplg2:test[compile_fail]
diag_code: type.return.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn outer <.T> %fn .T .T \x:
    if true:
        then:
            fn inner <.T> %fn .T .T \_: x
            x
        else: x

fn main %fn void i32 \void: outer 7
```

## branch_capture_as_value

局所関数の値化に環境が必要な場合、その使用位置を指示する。

neplg2:test[compile_fail]
diag_code: type.function_value.capturing_unsupported
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let _ "位置"
    let x 7
    if true:
        then:
            fn read %fn i32 i32 \_: x
            let f @read
            f 0
        else: 0
```

## branch_transitive_call

後続の局所関数を経由して外側の変数を参照する。

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 37
    if true:
        then:
            fn forward <.U> %fn .U i32 \x: read x
            fn read <.T> %fn .T i32 \_: x
            forward 5
        else: 0
```

## branch_transitive_capture_as_value

別の局所関数を経由した取り込みも関数値の検査に反映する。

neplg2:test[compile_fail]
diag_code: type.function_value.capturing_unsupported
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 37
    if true:
        then: 0
        else:
            fn read %fn bool i32 \_: x
            fn forward %fn bool i32 \b: read b
            let f @forward
            f true
```

## block_local_generic

字下げしたブロック内部で、実引数の型注釈から型引数を決定し、外側の変数を参照する。

neplg2:test
ret: 41
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 41
    block:
        fn read <.T> %fn .T i32 \_: x
        read %bool true
```

## function_only_visible_in_its_branch

一方の節で宣言した関数は隣接する節から参照できない。

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    if true:
        then:
            fn hidden <.T> %fn .T .T \v: v
            hidden 1
        else: hidden 2
```

## declaration_error_has_its_own_location

局所関数の戻り値の型不一致は宣言の本体に対応する。

neplg2:test[compile_fail]
diag_code: type.return.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    if true:
        then:
            fn bad %fn void i32 \void: false
            7
        else: 1
```

## later_branch_selects_local_overload

後続の節の型から局所関数を選択する。再検査した式は一度だけ計上する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let answer if true:
        then:
            fn source %fn void i32 \void: 42
            fn source %fn void bool \void: false
            source
        else: 0
    answer
```

## enclosing_label_in_branch

局所関数の署名は外側で確定した型ラベルを参照する。

neplg2:test[compile_fail]
diag_code: type.return.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x %.K 5
    if false:
        then:
            fn read %fn void .K \void: true
            0
        else: x
```

## branch_local_overloads_capture_independently

選択しなかったオーバーロードの参照先は捕捉変数に含めない。

neplg2:test
ret: 8
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 21
    if true:
        then:
            fn choose %fn bool i32 \_: x
            fn choose %fn i32 i32 \v: v
            fn forward %fn i32 i32 \v: choose v
            let f @forward
            f 8
        else: 0
```

## generic_in_nested_else_if

入れ子の条件式でも、節の局所変数と関数の型引数を区別する。

neplg2:test
ret: 13
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    if false:
        then: 1
        else if true:
            then:
                let n 13
                fn read <.T> %fn .T i32 \_: n
                read false
            else: 2
```

## local_function_not_visible_after_block

ブロック終了時にその内部の局所関数を候補から除外する。

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    block:
        fn hidden <.T> %fn .T .T \v: v
        hidden 1
    hidden 2
```

## assigned_conditional_with_generic_branch

代入先の型を字下げした条件式に渡し、節内の局所関数を検査する。

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let mut slot 0
    set slot if true:
        then:
            fn id <.T> %fn .T .T \x: x
            id 23
        else: 3
    slot
```

## indented_conditional_in_argument

外側の関数の引数型を節内の局所関数の選択に用いる。

neplg2:test
ret: 19
```neplg2
#entry main
#target core
#no_prelude

fn keep %fn i32 i32 \x: x
fn main %fn void i32 \void:
    keep if true:
        then:
            fn read %fn void bool \void: false
            fn read %fn void i32 \void: 19
            read
        else: 0
```

## transitive_capture_inside_assignment

代入の右辺で値化した関数から、外側の変数を間接的に参照する場合を検出する。

neplg2:test[compile_fail]
diag_code: type.function_value.capturing_unsupported
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let x 11
    let mut slot 0
    set slot if true:
        then:
            fn read %fn i32 i32 \_: x
            fn pass %fn i32 i32 \v: read v
            let f @pass
            f 7
        else: 0
    slot
```

## block_argument_with_generic_local

関数の実引数となるブロックで、局所関数の型引数を推論する。

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#no_prelude

fn keep %fn i32 i32 \x: x
fn main %fn void i32 \void:
    keep block:
        fn id <.T> %fn .T .T \x: x
        id 17
```
