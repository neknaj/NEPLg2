# 構造体のフィールドと具体型の配置

`.` 記法と `field::get` では、型引数を具体化した後の配置を使う。先行するフィールドのサイズが変化しても、指定したフィールドを読み出す。

## 入れ子のフィールドを具体型に応じた位置から読む

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math/i32" as *

struct Wide:
    first %i32
    second %i32

struct Frame<.T>:
    data %.T
    count %i32

struct Wrapper<.T>:
    frame %Frame .T

fn count <.T> %fn Wrapper .T i32 \wrapper:
    wrapper.frame.count

fn main %fn void i32 \void:
    let wide Wrapper (Frame (Wide 7 13) 21)
    let small Wrapper (Frame 19 21)
    add (count wide) (field::get small.frame "count")
```

## Result の後ろにある Vec を先に解放する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *

struct Pair<.T, .E>:
    first %Result .T .E
    second %Vec i32

fn take_first <.T, .E> %impure fn Pair .T .E Result .T .E \pair:
    v::free pair.second
    pair.first

fn main %impure fn void i32 \void:
    let a %Vec i32 unwrap_ok v::new
    let b %Vec i32 unwrap_ok v::new
    let pair %Pair Vec i32 Vec i32 Pair (Result::Ok a) b
    match take_first pair:
        Result::Ok x:
            v::free x
            42
        Result::Err y:
            v::free y
            0
```

## 具体型で定義した構造体の末尾から Result を移動する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *

struct Pair:
    first %Vec i32
    second %Result Vec i32 Vec i32

fn main %impure fn void i32 \void:
    let a %Vec i32 unwrap_ok v::new
    let b %Vec i32 unwrap_ok v::new
    let pair Pair a (Result::Err b)
    let result pair.second
    v::free pair.first
    match result:
        Result::Ok x:
            v::free x
            0
        Result::Err y:
            v::free y
            42
```

## 未定義のフィールドに対してフィールドの診断を返す

neplg2:test[compile_fail]
diag_code: type.field.invalid_access
```neplg2
#entry main
#target core
#no_prelude

struct Frame<.T>:
    data %.T

fn main %fn void i32 \void:
    let frame Frame 42
    frame.count
```

## 列挙型を経由して領域の所有権を表すトークンを取り出せない

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.field_access_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *

struct Holder:
    data %Result RegionToken i32 i32

fn expose %fn Holder Result RegionToken i32 i32 \holder:
    holder.data

fn main %fn void i32 \void:
    0
```

## 領域の所有権を表すトークンを含む列挙型の格納を拒否する

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.constructor_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *

struct Holder:
    data %Result RegionToken i32 i32

fn pack %fn Result RegionToken i32 i32 Holder \data:
    Holder data

fn main %fn void i32 \void:
    0
```
