# パイプの左辺にある借用と参照解除

## 共有借用を第 1 引数に渡す

neplg2:test
ret: 3
```neplg2
#entry main
#indent 4
#target core

fn read %fn &i32 i32 \x:
    *x

fn main %fn void i32 \void:
    let x 3
    &x |> read
```

## 参照を解除した値を第 1 引数に渡す

neplg2:test
ret: 3
```neplg2
#entry main
#indent 4
#target core

fn pass %fn i32 i32 \x:
    x

fn main %fn void i32 \void:
    let x 3
    let r &x
    *r |> pass
```

## 型注釈はパイプ全体の結果に適用する

neplg2:test
ret: 3
```neplg2
#entry main
#indent 4
#target core

fn read %fn &i32 i32 \x:
    *x

fn main %fn void i32 \void:
    let x 3
    let y %i32 &x |> read
    y
```

## 代入の右辺で借用から読み取る

neplg2:test
ret: 3
```neplg2
#entry main
#indent 4
#target core

fn read %fn &i32 i32 \x:
    *x

fn pass %fn i32 i32 \x:
    x

fn main %fn void i32 \void:
    let x 3
    let mut y 0
    set y &x |> read |> pass
    y
```

## 左辺の借用を除去すれば成立する呼び出しを拒否する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target core

fn pass %fn i32 i32 \x:
    x

fn main %fn void i32 \void:
    let x 3
    &x |> pass
```

## 左辺の参照解除を除去すれば成立する呼び出しを拒否する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target core

fn read %fn &i32 i32 \x:
    *x

fn main %fn void i32 \void:
    let x 3
    let r &x
    *r |> read
```
