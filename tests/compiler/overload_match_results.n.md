# match の分岐で戻り値の型からオーバーロードを選択する

## match_preserves_the_result_type_across_a_trap

`true` の分岐は値を返さない。`false` の分岐は `choose` の結果型から `i32` を返す `pick` を選択する。

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#no_prelude

fn pick %fn i32 bool \_: true
fn pick %fn i32 i32 \x: x
fn choose %fn bool i32 \arg:
    match arg:
        true:
            #intrinsic "unreachable" <> ()
        false:
            pick 17
fn main %fn void i32 \void:
    choose false
```

## match_result_in_an_argument

`keep` の引数型は、列挙型に対する各分岐の末尾とパイプの結果に適用する。

neplg2:test
ret: 31
```neplg2
#entry main
#target core
#no_prelude

enum Slot:
    Number %i32
    Empty

fn pick %fn i32 i32 \x: x
fn pick %fn i32 bool \_: false
fn keep %fn i32 i32 \n: n
fn main %fn void i32 \void:
    keep match Slot::Number 31:
        Slot::Number n:
            n |> pick
        _:
            pick 0
```

## non_returning_first_arm_cannot_hide_a_later_type_mismatch

先頭の分岐が終了しても、値を返す残りの分岐の型は一致する必要がある。

neplg2:test[compile_fail]
diag_code: type.match.arms_mismatch
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    let value match 1:
        0:
            #intrinsic "unreachable" <> ()
        1:
            37
        _:
            true
    17
```
