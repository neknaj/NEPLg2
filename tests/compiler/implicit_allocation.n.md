# コード生成時のメモリ確保

`__nepl_rt_alloc` はバイト数を受け取り、確保した領域の先頭アドレスを返す。確保に失敗した場合は 0 を返す。以下の例では関数をソースから直接呼び出さず、値の構築や参照の生成による暗黙の呼び出しを検査する。

## 集成型の確保を明示しなくても確保関数の呼び出し先を保持する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/field" as *

struct Cell:
    value %i32

fn block_address %fn i32 i32 \size:
    4096

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let c %Cell Cell 37
    get c "value"
```

## 確保関数が 0 を返した場合は構造体の書き込み前に停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/field" as *

struct Cell:
    value %i32

fn block_address %fn i32 i32 \size:
    0

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let c %Cell Cell 37
    get c "value"
```

## 確保範囲の終端がアドレス空間を超えると停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/field" as *

struct Cell:
    value %i32

fn block_address %fn i32 i32 \size:
    -1

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let c %Cell Cell 37
    get c "value"
```

## 同じ名前でも構造体を返す関数はアドレスを返す確保関数に該当しない

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/field" as *

struct Cell:
    value %i32

fn alloc %fn i32 Cell \x:
    Cell x

fn main %fn void i32 \void:
    let c %Cell alloc 37
    get c "value"
```

## 列挙型の生成にも確保失敗の検査を適用する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude

enum Maybe:
    Nothing
    Just %i32

fn block_address %fn i32 i32 \size:
    0

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let value %Maybe Maybe::Just 4
    1
```

## タプルの生成にも確保失敗の検査を適用する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/traits/copy/primitive" as *
#import "core/field" as *

fn block_address %fn i32 i32 \size:
    0

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let p Tuple:
        12
        34
    get p 1
```

## スカラー値の参照を生成する際にも確保失敗を検査する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/traits/copy/primitive" as *

fn block_address %fn i32 i32 \size:
    0

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let value %i32 23
    let p %&i32 &value
    *p
```

## 大きさが 0 の構造体には有効なアドレスを割り当てる

neplg2:test
ret: 9
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/compare" as *
#import "core/field" as *

struct Cell:
    value %unit

fn block_address %fn i32 i32 \size:
    if:
        eq size 0
        then 0
        else 64

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let c %Cell Cell unit
    get c "value";
    9
```

## 確保を伴わない式では確保関数を呼び出さない

neplg2:test
ret: 26
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn block_address %fn i32 i32 \size:
    #intrinsic "unreachable" <> ()

fn __nepl_rt_alloc %fn i32 i32 \size:
    block_address size

fn main %fn void i32 \void:
    let n %i32 26
    n
```

## 標準の確保関数を読み込まない Wasm でも初期の 1 ページを超えて確保できる

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/traits/copy/primitive" as *
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/field" as *

struct Cell:
    value %i32

fn main %fn void i32 \void:
    let mut i %i32 0
    while lt i 17000:
        do:
            let c %Cell Cell i
            set i add (get c "value") 1
    sub i 16999
```
