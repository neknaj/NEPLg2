# 関数の定義と effect の対応

## 利用者の同名関数を直接呼び出しても関数値にしても結果が一致する

neplg2:test
ret: 15
```neplg2
#entry main
#indent 4
#target core

fn load_i32 %fn i32 i32 \n:
    n

fn fd_write %fn i32 i32 \n:
    n

fn main %fn void i32 \void:
    let f %fn i32 i32 @fd_write
    let g %fn i32 i32 @load_i32
    15 |> load_i32 |> fd_write |> f |> g
```

## 標準ライブラリの同名関数を別名で読み込んでも局所定義を選択する

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4
#import "core/mem/raw" as raw

fn store_i32 %fn i32 fn i32 unit \index\value:
    unit

fn main %impure fn void i32 \void:
    store_i32 0 1
    3
```

## メモリ操作を許可していない位置では直接呼び出しを拒否する

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target core
#import "core/mem/raw" as raw

fn main %impure fn void unit \void:
    raw::store_i32 0 1
```

## メモリ操作を関数値として引き渡す場合も取得位置を検査する

neplg2:test[compile_fail]
diag_code: resource.raw.memory_outside_boundary
```neplg2
#entry main
#indent 4
#target core
#import "core/mem/raw" as raw

fn main %impure fn void unit \void:
    let action %fn i32 fn i32 unit @raw::store_i32
    action 0 1
```

## 入出力を伴う外部関数の宣言に純粋な型を指定すると拒否する

neplg2:test[compile_fail]
diag_code: effect.extern.requires_impure
```neplg2
#entry main
#indent 4
#target core
#extern "env" "fd_write" fn send %fn i32 fn i32 fn i32 fn i32 i32

fn main %fn void i32 \void:
    let f %fn i32 fn i32 fn i32 fn i32 i32 @send
    f 1 0 0 0
```

## 乱数を取得する関数の effect は局所名によらず外部名から決まる

neplg2:test[compile_fail]
diag_code: effect.extern.requires_impure
```neplg2
#entry main
#indent 4
#target core
#extern "env" "random_get" fn sample %fn i32 fn i32 i32

fn main %fn void i32 \void:
    sample 0 0
```
