# コンストラクタの関数値

`@` で選択したコンストラクタには通常の関数と同じ型推論と単相化を適用する。
構造体の構築権限は参照を取得した位置で検査する。

## 同名の関数とバリアントを高階関数の引数型で区別する

neplg2:test
ret: 12
```neplg2
#entry main
#target core
#no_prelude

enum Parcel:
    Item %i32

fn Item %fn i32 i32 \x: 0

fn run %fn fn i32 Parcel fn i32 i32 \build\input:
    match build input:
        Parcel::Item value: value

fn main %fn void i32 \void:
    run @Item 12
```

## 短い名前と修飾名から同じバリアントを異なる型で具体化する

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude

enum Parcel<.T>:
    Item %.T
    Empty

fn main %fn void i32 \void:
    let build %fn i32 Parcel i32 @Item
    let flag %fn bool Parcel bool @Parcel::Item
    match flag true:
        Parcel::Item value:
            if value:
                then:
                    match build 7:
                        Parcel::Item number: number
                        Parcel::Empty: 0
                else: 1
        Parcel::Empty: 2
```

## 引数のないバリアントを関数名の別名から参照する

neplg2:test
ret: 8
```neplg2
#entry main
#target core
#no_prelude

enum Parcel:
    Item %i32
    Empty

fn empty Empty;

fn main %fn void i32 \void:
    let build %fn void Parcel @empty
    match build:
        Parcel::Item value: value
        Parcel::Empty: 8
```

## ジェネリック構造体の引数順を維持する

neplg2:test
ret: 9
```neplg2
#entry main
#target core
#no_prelude

struct Pair<.T>:
    left %.T
    right %i32

fn main %fn void i32 \void:
    let make %fn bool fn i32 Pair bool @Pair
    let pair make true 9
    pair.right
```

## ジェネリック関数の内部で型引数を引き継ぐ

neplg2:test
ret: 8
```neplg2
#entry main
#target core
#no_prelude

enum Parcel<.T>:
    Item %.T

fn wrap <.T> %fn .T Parcel .T \value:
    let build %fn .T Parcel .T @Parcel::Item
    build value

fn main %fn void i32 \void:
    match wrap 8:
        Parcel::Item number: number
```

## 生ポインタの構築権限を関数値にも適用する

neplg2:test[compile_fail]
diag_code: type.raw_pointer.constructor_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem/types" as *

fn main %fn void i32 \void:
    let make %fn i32 MemPtr u8 @MemPtr
    0
```

## 所有権トークンの構築権限を関数値にも適用する

neplg2:test[compile_fail]
diag_code: type.owner_token.constructor_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem/types" as *

fn main %fn void i32 \void:
    let make %fn i32 fn i32 RegionToken u8 @RegionToken
    0
```

## 同じコンストラクタを再利用する場合も具体型の構築権限を検査する

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.constructor_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem/types" as *

struct Holder<.T>:
    value %.T

fn main %fn void i32 \void:
    let plain %fn i32 Holder i32 @Holder
    let storage %fn RegionToken u8 Holder RegionToken u8 @Holder
    0
```

## 関数値を返す関数の単相化後にフィールドの所有権を検査する

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.constructor_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem/types" as *

struct Holder<.T>:
    value %.T

fn make <.T> %fn void fn .T Holder .T \void:
    @Holder

fn main %fn void i32 \void:
    let plain %fn i32 Holder i32 make<i32>
    let storage %fn RegionToken u8 Holder RegionToken u8 make<RegionToken u8>
    0
```

## 直接構築を含む関数の型引数を推論した場合にも構築権限を検査する

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.constructor_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem/types" as *

struct Holder<.T>:
    value %.T

fn make <.T> %fn .T Holder .T \value:
    Holder value

fn main %fn void i32 \void:
    let storage %fn RegionToken u8 Holder RegionToken u8 @make
    0
```

## ジェネリック関数から通常の値のコンストラクタを返す

neplg2:test
ret: 13
```neplg2
#entry main
#target core
#no_prelude

struct Holder<.T>:
    value %.T

fn make <.T> %fn void fn .T Holder .T \void:
    @Holder

fn main %fn void i32 \void:
    let build %fn i32 Holder i32 make<i32>
    let holder build 13
    holder.value
```
