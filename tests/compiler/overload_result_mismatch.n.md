# 入れ子の呼び出しの型不一致

## 戻り値と引数の不一致

`choose` が返す `bool` と `str` は、`read` が要求する `i32` と `&i32` のどちらにも適合しない。内側の呼び出しに型注釈を付けても呼び出しは成立しない。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
diag_span: 9:10
```neplg2
#entry main
#target core
#no_prelude
fn choose %fn i32 str \x: "text"
fn choose %fn i32 bool \x: true
fn read %fn i32 i32 \x: x
fn read %fn &i32 i32 \x: *x
fn main %fn void i32 \void:
    read choose 17
```
