# フィールドの格納幅とタプルの添字

## Wasm の最初のページの最終バイトに u8 を格納する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/field" as *
#import "core/cast" as *

struct Cell:
    value %u8

fn block_address %fn i32 i32 \size:
    65535

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let n %u8 cast 37
    let c %Cell Cell n
    let x %u8 get c "value"
    cast x
```

## 最終バイトのフィールドに符号なしの値を書き込む

neplg2:test
ret: 246
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/field" as *
#import "core/cast" as *

struct Cell:
    value %u8

fn block_address %fn i32 i32 \size:
    65535

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let n %u8 cast 37
    let mut c %Cell Cell n
    let y %u8 cast 246
    put c "value" y
    let x %u8 get c "value"
    cast x
```

## 構造体の先頭の u8 を更新しても次の u8 は変化しない

neplg2:test
ret: 9
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *
#import "core/cast" as *
#import "core/math/i32/compare" as *

struct Pair:
    a %u8
    b %u8

fn main %fn void i32 \void:
    let x %u8 cast 3
    let y %u8 cast 9
    let mut pair %Pair Pair x y
    let z %u8 cast 1
    put pair "a" z
    let r %u8 get pair "b"
    let n %i32 cast r
    if eq n 9 9 0
```

## タプルの先頭の u8 を更新し、次の u8 を実行時の添字で読む

neplg2:test
ret: 9
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *
#import "core/cast" as *
#import "core/math/i32/compare" as *

struct Pair:
    a %u8
    b %u8

fn main %fn void i32 \void:
    let x %u8 cast 3
    let y %u8 cast 9
    let mut pair Tuple:
        x
        y
    let z %u8 cast 1
    put pair 0 z
    let i 1
    let r %u8 get pair i
    let n %i32 cast r
    if eq n 9 9 0
```

## 列挙型の u8 をゼロ拡張して取り出す

neplg2:test
ret: 221
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *
#import "core/cast" as *
#import "core/math/i32/compare" as *

enum Data:
    Byte %u8
    Empty

fn main %fn void i32 \void:
    let x %u8 cast 221
    let data Data::Byte x
    match data:
        Data::Byte n:
            cast n
        Data::Empty:
            0
```

## 番号で指定した要素の更新と読み出し

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        5
    put pair 1 37
    get pair 1
```

## 文字列で指定した要素の更新と借用

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        5
    put pair "1" 37
    let r get_ref &pair "1"
    *r
```

## 文字列の番号を整数の番号と同じ位置に解決する

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        5
    get pair "1"
```

## 同じ型の要素を実行時の添字で指定する

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        5
    let idx 1
    get pair idx
```

## 負の添字は実行時に停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        5
    let idx -1
    get pair idx
```

## 上限を超えた添字は実行時に停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        5
    let idx 4
    get pair idx
```

## 上限を超えたリテラルは型検査で拒否する

neplg2:test[compile_fail]
diag_code: type.field.invalid_access
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        5
    get pair 4
```

## 文字列の変数を添字に使用できない

neplg2:test[compile_fail]
diag_code: type.field.invalid_access
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        5
    let idx "1"
    get pair idx
```

## 真偽値を添字に使用できない

neplg2:test[compile_fail]
diag_code: type.field.invalid_access
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        5
    let idx true
    get pair idx
```

## 異なる型の要素を実行時の添字で選択できない

neplg2:test[compile_fail]
diag_code: type.field.invalid_access
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

fn main %fn void i32 \void:
    let mut pair Tuple:
        3
        true
    let idx 1
    get pair idx
```
