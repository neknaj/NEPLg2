# 浮動小数点数の戻り型と型注釈

戻り型が `f64` の関数で `f32` の値を返した場合、戻り値の位置に型の不一致を報告する。

## 戻り型の不一致

neplg2:test[compile_fail]
diag_code: type.return.mismatch
diag_span: 5:10
```neplg2
#entry main
#indent 4

fn main %fn void f64 \void:
    %f32 1.25
```

## 局所変数の型注釈と初期値の不一致

`f64` の変数に `f32` の初期値を指定した場合、変数の初期化時に型の不一致を報告する。

neplg2:test[compile_fail]
diag_code: type.annotation.mismatch
diag_span: 6:15
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void f64 \void:
    let value %f64 %f32 1.25
    value
```
