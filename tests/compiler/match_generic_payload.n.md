# ジェネリックな列挙型のペイロード

`Cursor` は 2 個の `i32` を保持する。`Step::Yield` には `Cursor` と `i32` を格納するため、ペイロードの大きさは 12 バイトである。先頭 8 バイトだけをコピーすると末尾の整数を失う。

## 所有する値の末尾のフィールドを読む

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Cursor:
    first %i32
    second %i32

struct Pair<.S,.T>:
    state %.S
    item %.T

enum Step<.S,.T>:
    End %.S
    Yield %Pair .S .T

fn advance %fn Cursor Step Cursor i32 \c:
    Step::Yield Pair c 3

fn main %fn void i32 \void:
    let c Cursor 1 2
    match advance c:
        Step::End _:
            -1
        Step::Yield pair:
            field::get pair "item"
```

## 型引数を含む関数で構築した値を別の関数で分解する

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Cursor<.V>:
    first %.V
    second %i32

struct Pair<.S,.T>:
    state %.S
    item %.T

enum Step<.S,.T>:
    End %.S
    Yield %Pair .S .T

fn advance <.V> %fn Cursor .V Step Cursor .V i32 \c:
    Step::Yield Pair c 3

fn inspect <.V> %fn Step Cursor .V i32 i32 \step:
    match step:
        Step::End _:
            -1
        Step::Yield pair:
            field::get pair "item"

fn main %fn void i32 \void:
    inspect advance Cursor 1 2
```

## 同じ値を共有借用から読む

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Cursor:
    first %i32
    second %i32

struct Pair<.S,.T>:
    state %.S
    item %.T

enum Step<.S,.T>:
    End %.S
    Yield %Pair .S .T

fn advance %fn Cursor Step Cursor i32 \c:
    Step::Yield Pair c 3

fn main %fn void i32 \void:
    let c Cursor 1 2
    let step advance c
    match &step:
        Step::End _:
            -1
        Step::Yield pair:
            *field::get_ref pair "item"
```

## フィールドの順序を逆にして先頭の整数を読む

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as field

struct Cursor<.V>:
    first %.V
    second %i32

struct Pair<.S,.T>:
    item %.T
    state %.S

enum Step<.S,.T>:
    End %.S
    Yield %Pair .S .T

fn advance <.V> %fn Cursor .V Step Cursor .V i32 \c:
    Step::Yield Pair 3 c

fn main %fn void i32 \void:
    let c Cursor 1 2
    match advance c:
        Step::End _:
            -1
        Step::Yield pair:
            field::get pair "item"
```
