# 関数値の受け渡しと候補の選択

`@` は関数の自動適用を抑止する。名前付き関数、局所変数、フィールドを区別し、引数、戻り値、effect を同じ式の中で照合する。

## 関数を局所変数から構造体へ渡す

neplg2:test
ret: 6
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    f %fn .T .U
    input %.T

fn build <.T,.U> %fn fn .T .U fn .T Pending .T .U \callback\x:
    Pending @callback x

fn double %fn i32 i32 \x:
    mul 2 x

fn run <.T,.U> %fn Pending .T .U .U \pending:
    let f field::get pending "f"
    f field::get pending "input"

fn main %fn void i32 \void:
    let f @double
    run build @f 3
```

## 局所変数の関数値を別の変数に束縛する

neplg2:test
ret: 6
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    f %fn .T .U
    input %.T

fn build <.T,.U> %fn fn .T .U fn .T Pending .T .U \callback\x:
    Pending @callback x

fn double %fn i32 i32 \x:
    mul 2 x

fn run <.T,.U> %fn Pending .T .U .U \pending:
    let f field::get pending "f"
    f field::get pending "input"

fn main %fn void i32 \void:
    let f @double
    let g @f
    run build @g 3
```

## フィールドに格納した関数値を渡す

neplg2:test
ret: 6
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    f %fn .T .U
    input %.T

fn build <.T,.U> %fn fn .T .U fn .T Pending .T .U \callback\x:
    Pending @callback x

fn double %fn i32 i32 \x:
    mul 2 x

fn run <.T,.U> %fn Pending .T .U .U \pending:
    let f field::get pending "f"
    f field::get pending "input"

fn main %fn void i32 \void:
    let p build @double 3
    run build @p.f 3
```

## 引数のない関数を変数から渡す

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4
fn three %fn void i32 \void: 3
fn consume %fn fn void i32 i32 \f:
    f
fn main %fn void i32 \void:
    let f @three
    consume @f
```

## 引数が関数型を要求する位置では自動適用を抑止する

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4
fn three %fn void i32 \void: 3
fn consume %fn fn void i32 i32 \f:
    f
fn main %fn void i32 \void:
    let f @three
    consume f
```

## 関数自身と適用結果の型を区別する

neplg2:test
ret: 9
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: x
fn id %fn bool bool \x: x
fn consume %fn fn i32 i32 i32 \f: f 9

fn select %fn bool (fn i32 i32) \_: @id
fn main %fn void i32 \void:
    consume select true
```

## 後続の引数で総称関数のコールバックを選ぶ

neplg2:test
ret: 8
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: x
fn id %fn bool bool \x: x
fn consume %fn fn i32 i32 i32 \f: f 9
fn relay <.T> %fn fn .T .T fn .T .T \f\x: f x
fn main %fn void i32 \void:
    relay @id 8
```

## パイプの右辺から関数値の型を決める

neplg2:test
ret: 9
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: x
fn id %fn bool bool \x: x
fn consume %fn fn i32 i32 i32 \f: f 9

fn main %fn void i32 \void:
    @id |> consume
```

## 同じ入出力型の候補から純粋な関数を選ぶ

neplg2:test
ret: 9
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: x
fn id %impure fn i32 i32 \x: 0
fn consume %fn fn i32 i32 i32 \f: f 9

fn main %fn void i32 \void:
    consume @id
```

## 同じ入出力型の候補から非純粋な関数を選ぶ

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: x
fn id %impure fn i32 i32 \_: 5
fn consume %impure fn impure fn i32 i32 i32 \f: f 9

fn main %impure fn void i32 \void:
    consume @id
```

## 関数型の一部を指定して候補を選ぶ

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: x
fn id %fn bool bool \x: x
fn consume %fn fn i32 i32 i32 \f: f 9

fn main %fn void i32 \void:
    let f %fn i32 . @id
    f 3
```

## 仮引数の型が固定された定義を優先する

neplg2:test
ret: 6
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: 6
fn id <.T> %fn .T .T \x: x
fn consume %fn fn i32 i32 i32 \f: f 9

fn main %fn void i32 \void:
    consume @id
```

## 変数に保持しても非純粋な関数を純粋な引数には渡せない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    f %fn .T .U
    input %.T

fn build <.T,.U> %fn fn .T .U fn .T Pending .T .U \callback\x:
    Pending callback x

fn double %impure fn i32 i32 \x:
    mul 2 x

fn run <.T,.U> %fn Pending .T .U .U \pending:
    let f field::get pending "f"
    f field::get pending "input"

fn main %impure fn void i32 \void:
    let f @double
    run build @f 3
```

## 整数に付けた @ の位置を報告する

neplg2:test[compile_fail]
diag_code: type.function_ref.requires_callable
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    f %fn .T .U
    input %.T

fn build <.T,.U> %fn fn .T .U fn .T Pending .T .U \callback\x:
    Pending callback x

fn double %fn i32 i32 \x:
    mul 2 x

fn run <.T,.U> %fn Pending .T .U .U \pending:
    let f field::get pending "f"
    f field::get pending "input"

fn main %fn void i32 \void:
    let f 1
    run build @f 3
```

## 整数のフィールドも関数値として参照できない

neplg2:test[compile_fail]
diag_code: type.function_ref.requires_callable
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    f %fn .T .U
    input %.T

fn build <.T,.U> %fn fn .T .U fn .T Pending .T .U \callback\x:
    Pending @callback x

fn double %fn i32 i32 \x:
    mul 2 x

fn run <.T,.U> %fn Pending .T .U .U \pending:
    let f field::get pending "f"
    f field::get pending "input"

fn main %fn void i32 \void:
    let p build @double 3
    @p.input
```

## 後続の文から関数値の型を推測しない

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: x
fn id %fn bool bool \x: x
fn consume %fn fn i32 i32 i32 \f: f 9

fn main %fn void i32 \void:
    let f @id
    f 7
```

## 引数の型を制約する情報がない場合は曖昧さを報告する

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: x
fn id %fn bool bool \x: x
fn consume <.T> %fn fn .T .T i32 \f: 99

fn main %fn void i32 \void:
    consume @id
```

## 要求した関数型と一致する候補がない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn id %fn i32 i32 \x: x
fn id %fn bool bool \x: x
fn consume %fn fn str i32 i32 \f: f "abc"

fn main %fn void i32 \void:
    consume @id
```

## 一つの特殊化を直接呼び出しと関数値で共有する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/math/i32/arith" as *

fn key <.T> %fn .T .T \item: item

fn main %fn void i32 \void:
    let call %fn i32 i32 @key
    add (call 20) (key 22)
```

## 総称関数の本体から異なる型の関数値を取得する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/math/i32/arith" as *

fn key <.T> %fn .T .T \item: item
fn via <.T> %fn .T .T \item:
    let apply %fn .T .T @key
    apply item

fn main %fn void i32 \void:
    if via true (add (key 22) (via 20)) 0
```
