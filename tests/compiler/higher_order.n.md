# 高階関数の実行結果

関数を値として返す場合、別の関数に渡す場合、集約型に保持する場合の結果を照合する。
関数型の引数と結果、effect を使用位置まで保持する。各例は Rust 版とセルフホスト版の照合に用いる。

## 条件で選んだ関数を返し、同じ呼び出し位置で使い分ける

二つの分岐は同じ型の異なる関数を返す。引数が同じでも結果は異なる。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/math/i32" as *

fn next %fn i32 i32 \x: add x 1
fn previous %fn i32 i32 \x: sub x 1
fn choose %fn bool (fn i32 i32) \forward:
    if forward @next @previous
fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x
fn main %fn void i32 \void:
    let a choose true
    let b choose false
    add (apply a 21) (apply b 21)
```

## 宣言順と無関係に総称関数へ渡す定義を選ぶ

`compose` は関数の入力型、中間結果の型、出力型を別々の型変数で表す。
パイプで渡す先頭の関数と、後続の引数の型を併せて選択する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/math/i32" as *

fn step %fn bool bool \x: x
fn step %fn i32 i32 \x: add x 1
fn twice %fn i32 i32 \x: mul x 2
fn compose <.A,.B,.C> %fn fn .B .C fn fn .A .B fn .A .C \f\g\x: f g x
fn main %fn void i32 \void:
    @twice |> compose @step 20
```

## 構造体から取り出した関数と環境を対応付ける

一つの関数を別々の引数と組み合わせる。環境を明示的なフィールドに格納する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/math/i32" as *

struct Pending:
    f %fn i32 fn i32 i32
    base %i32
fn combine %fn i32 fn i32 i32 \a\b: sub a b
fn run %fn Pending fn i32 i32 \value\x:
    let f value.f
    f value.base x
fn main %fn void i32 \void:
    let a Pending @combine 30
    let b Pending @combine 20
    add (run a 5) (run b 3)
```

## 5 引数の関数をコールバックとして呼ぶ

呼び出し規約の引数レジスタ数を超える場合にも、最後の引数と最初の引数を区別する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/math/i32" as *

fn ends %fn i32 fn i32 fn i32 fn i32 fn i32 i32 \a\_\_\_\e:
    sub e a
fn invoke %fn fn i32 fn i32 fn i32 fn i32 fn i32 i32 i32 \f:
    f 8 3 2 1 50
fn main %fn void i32 \void: invoke @ends
```

## 純粋な呼び出し側から非純粋なコールバックを実行すると診断する

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target core
#no_prelude

fn work %impure fn i32 i32 \value: value
fn apply %fn impure fn i32 i32 i32 \callback: callback 42
fn main %fn void i32 \void: apply @work
```
