# 文字列の比較とメモリ FS の列挙順

## UTF-8 の辞書順を型引数と同名の比較関数で確認する

`str` の全順序は `Eq` のバイト単位の等値性と一致する。NUL、共通の接頭辞、先頭バイトが 128 以上の文字、UTF-16 の符号単位順とは前後が逆になる組を含める。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/traits/ord" as *
#import "core/traits/eq" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as { not }
#import "core/test" as { assert }
#import "alloc/fs/path" as path

fn ordered <.T: Ord> %fn .T fn .T bool \a\b:
    lt a b

fn before %fn str fn str unit \a\b:
    assert ordered a b
    assert path::less a b
    assert not path::less b a
    assert le a b
    assert gt b a
    assert ge b a
    assert not lt b a
    assert not ge a b
    assert not eq a b

fn main %fn void i32 \void:
    assert ordered 1 2
    assert lt -1 0
    assert not lt 2 1
    before "" "\x00"
    before "a" "a\x00"
    before "a\x00B" "a\x00C"
    before "Z" "a"
    before "\x7F" "é"
    before "é" "é"
    before "あ" "あい"
    before "あ" "い"
    before "Ａ" "🙂"
    assert eq "同" "同"
    assert le "同" "同"
    assert ge "同" "同"
    assert not ordered "同" "同"
    assert not gt "同" "同"
    0
```

## 直下のファイルとディレクトリを整列しても登録順を維持する

名前を逆順に登録する。正規化後のパスが同じファイルを上書きし、孫と兄弟ディレクトリの項目が列挙対象に含まれず、登録順と列挙順を独立に取得できることを確認する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "alloc/collections/vec/access/header" as header
#import "alloc/collections/vec/types" as { Vec }
#import "alloc/collections/vec/query/get" as items
#import "alloc/collections/vec/mutation/cleanup" as cleanup
#import "core/option" as opt
#import "core/result" as *
#import "core/math/i32/compare" as { eq }
#import "core/str" as text
#import "core/test" as { assert }

fn check %fn &Vec str fn i32 fn str unit \names\index\expected:
    assert text::eq opt::unwrap items::get names index expected

fn main %impure fn void i32 \void:
    let fs %MemoryFs:
        unwrap_ok new MemoryLimits 14 24 4
        |> create_dir "a" |> unwrap_ok
        |> write "a/🙂" "" |> unwrap_ok
        |> write "a/Ａ" "" |> unwrap_ok
        |> write "a/あい" "" |> unwrap_ok
        |> write "a/あ" "" |> unwrap_ok
        |> write "a/é" "" |> unwrap_ok
        |> write "a/z" "" |> unwrap_ok
        |> write "a/é" "" |> unwrap_ok
        |> create_dir "a/aa" |> unwrap_ok
        |> write "a/a" "" |> unwrap_ok
        |> write "a/A" "old" |> unwrap_ok
        |> write "a/aa/nested" "" |> unwrap_ok
        |> create_dir "ab" |> unwrap_ok
        |> write "ab/A" "" |> unwrap_ok
        |> write "a/./A" "new" |> unwrap_ok
    let names unwrap_ok read_dir &fs "a"
    assert eq header::len &names 10
    assert eq len &fs 14
    let first unwrap_ok entry_at &fs 1
    let last unwrap_ok entry_at &fs 10
    assert text::eq first.path "a/🙂"
    assert text::eq last.path "a/A"
    let nested unwrap_ok read_dir &fs "a/aa"
    assert eq header::len &nested 1
    check &nested 0 "nested"
    cleanup::free nested
    free fs
    check &names 0 "A"
    check &names 1 "a"
    check &names 2 "aa"
    check &names 3 "é"
    check &names 4 "z"
    check &names 5 "é"
    check &names 6 "あ"
    check &names 7 "あい"
    check &names 8 "Ａ"
    check &names 9 "🙂"
    cleanup::free names
    0
```

## 同じ文字列を含む配列を借用と所有の両方で整列する

`sort_heap` の引数型から借用版と所有版を選択する。同じ名前の重複と空文字を保持し、整列済みの配列に再度適用しても内容が一致する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/option" as opt
#import "core/result" as *
#import "core/math/i32/compare" as { eq }
#import "core/str" as text
#import "core/test" as { assert }

fn check %fn &Vec str unit \names:
    assert eq v::len names 5
    assert text::eq opt::unwrap v::get names 0 ""
    assert text::eq opt::unwrap v::get names 1 "\x00"
    assert text::eq opt::unwrap v::get names 2 "a"
    assert text::eq opt::unwrap v::get names 3 "あ"
    assert text::eq opt::unwrap v::get names 4 "あ"

fn main %impure fn void i32 \void:
    let names %Vec str:
        unwrap_ok v::new
        |> v::push "あ" |> unwrap_ok
        |> v::push "a" |> unwrap_ok
        |> v::push "\x00" |> unwrap_ok
        |> v::push "あ" |> unwrap_ok
        |> v::push "" |> unwrap_ok
    unwrap_ok v::sort_heap &names
    check &names
    let ordered unwrap_ok v::sort_heap names
    check &ordered
    v::free ordered
    0
```
