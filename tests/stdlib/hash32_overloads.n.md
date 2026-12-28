# コレクション用の 32 ビットハッシュ

## 固定長のキーと文字列

`Hash`、`HashKey`、`DefaultHash32` の 3 経路で既存の値と照合する。比較結果の一致と、キーごとの同値性も確認する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/cast" as *
#import "core/math/i32" as *
#import "core/test" as *
#import "core/traits/copy" as *
#import "core/traits/copy/primitive" as *
#import "core/traits/hash_key" as *
#import "core/traits/hash" as *
#import "core/hash/hash32" as primitive

fn verify <.T: Hash&HashKey&Copy> %fn .T fn i32 unit \item\expected:
    assert HashKey::eq item item
    assert eq expected hash32 item
    assert eq expected HashKey::hash32 item
    assert eq expected hash_with DefaultHash32 item

fn main %fn void i32 \void:
    verify true 920564995
    verify false -1832243442
    verify -2147483648 -1122851478
    verify 2147483647 1449607079
    verify %u8 cast 42 -438702384
    verify %i64 cast 42 -438702384
    verify %i64 cast -1 -1832243442
    verify "" -1421968373
    verify "AあB" -1785862355
    verify "🙂" 1074728266
    assert eq primitive::hash32 "日本語" -362467182
    0
```

## バイト区間の更新

文字の途中で区間を分割しても同じ結果を返す。負の位置、空の区間、範囲外の末尾を確認する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/test" as *
#import "core/math/i32" as *
#import "core/hash/fnv1a32" as *

fn main %fn void i32 \void:
    let initial finalize new
    let piece new |> update "AあB" 0 2 |> update "AあB" 2 5
    assert eq finalize piece -814277568
    let all_bytes new |> update "AあB" 0 2147483647 |> finalize
    assert eq all_bytes -814277568
    let before new |> update "AあB" -1 3 |> finalize
    assert eq before initial
    let short new |> update "AあB" 2 2 |> finalize
    assert eq short initial
    let past new |> update "AあB" 5 6 |> finalize
    assert eq past initial
    let split new |> update 65 |> update 0 |> update 66 |> finalize
    assert eq split -1809983086
    0
```

## 独自のキーと複数の trait

`Hash` と `HashKey` は別々の契約を持つ。両方の実装がある型では、指定した trait の値を使う。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
#import "core/test" as *
#import "core/traits/hash_key" as *
#import "core/traits/hash" as *

struct Key:
    index %i32

impl Hash for Key:
    fn hash32 %fn Key i32 \key:
        add key.index 1

impl HashKey for Key:
    fn eq %fn Key fn Key bool \a\b:
        eq a.index b.index

    fn hash32 %fn Key i32 \key:
        key.index

fn main %fn void i32 \void:
    assert eq 42 hash32 Key 41
    assert eq 41 HashKey::hash32 Key 41
    assert eq 41 hash_with DefaultHash32 Key 41
    assert HashKey::eq Key 1 Key 1
    0
```

## 具体型と総称型のオーバーロード

整数のハッシュ関数を直接 import し、同時に独自の型に対応する総称関数も利用する。関数値では、引数の型から対応する定義を選択する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#import "core/math/i32" as *
#import "core/test" as *
#import "core/hash/hash32" as *
#import "core/traits/hash" as *

struct Record:
    number %i32

impl Hash for Record:
    fn hash32 %fn Record i32 \record:
        record.number

fn main %fn void i32 \void:
    let integer %fn i32 i32 @hash32
    let record %fn Record i32 @hash32
    assert eq integer 42 -438702384
    assert eq record Record 42 42
    assert eq hash32 42 -438702384
    assert eq hash32 Record 42 42
    0
```
