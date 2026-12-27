# 再帰関数の引数が指す文字列の初期化範囲

借用した構造体に `Vec` と `str` を格納する。文字列の長さとデータ領域の読み取り条件は、同じ関数を再度検査しても維持される。再帰の終了後に UTF-8 のバイト数を返す。

## 直接再帰

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/str" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }

struct Table:
    values %Vec i32
    source %str

fn replay_len %fn &Table fn i32 i32 \table\depth:
    let source_ref %&str field::get_ref table "source"
    if:
        eq depth 0
        then: len *source_ref
        else: replay_len table sub depth 1

fn main %impure fn void i32 \void:
    let t Table %Vec i32 v::vec_empty "AあB"
    let n replay_len &t 4
    v::free t.values
    n
```

## 相互再帰

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/str" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }

struct Table:
    values %Vec i32
    source %str

fn replay_len %fn &Table fn i32 i32 \table\depth:
    let source_ref %&str field::get_ref table "source"
    if:
        eq depth 0
        then: len *source_ref
        else: forward table sub depth 1

fn forward %fn &Table fn i32 i32 \table\depth:
    replay_len table depth

fn main %impure fn void i32 \void:
    let t Table %Vec i32 v::vec_empty "AあB"
    let n replay_len &t 4
    v::free t.values
    n
```
