# 整数を格納する列挙型の返却

## option_selects_a_scalar

二つの引数から一方を選ぶ場合も、整数値に対する解放義務は生じない。

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#import "core/option" as *
#import "core/math" as *

fn choose %fn i32 fn i32 Option i32 \a\b:
    if gt a b some a some b

fn main %fn void i32 \void:
    match choose 0 1:
        Option::Some index:
            add index 1
        Option::None:
            0
```

## recursive_result_option

再帰呼び出しが `Result` と `Option` を介して整数を返す。

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#import "core/option" as *
#import "core/result" as *
#import "core/math" as *

fn find %fn i32 fn Option i32 Result Option i32 i32 \idx\found:
    if:
        ge idx 3
        then:
            Result::Ok found
        else:
            if:
                eq idx 1
                then:
                    match found:
                        Option::Some existing:
                            Result::Ok some existing
                        Option::None:
                            find add idx 1 some idx
                else:
                    find add idx 1 found

fn main %fn void i32 \void:
    match find 0 none:
        Result::Ok pipe_index:
            match pipe_index:
                Option::Some index:
                    add index 1
                Option::None:
                    0
        Result::Err e:
            e
```

## copy_field_in_enum_payload

`Copy` 構造体に格納した文字位置を列挙型に包む。先に同じ値を格納した後も、元の位置と返却した位置を使用できる。

neplg2:test
ret: 5
```neplg2
#target core
#entry main
#indent 4
#import "core/math" as *

struct Range:
    start %i32
    end %i32

impl Clone for Range:
    fn clone %fn &Range Range \value: *value

impl Copy for Range:
    fn copy_mark %fn Range Range \value: value

enum Error:
    Invalid %Range

fn scan %fn i32 Error \index:
    let pos Range index (add index 1)
    let _ Error::Invalid pos
    Error::Invalid pos

fn check %fn Range i32 \input:
    let index add input.start 1
    match scan index:
        Error::Invalid found:
            add index found.end

fn main %fn void i32 \void:
    check Range 1 4
```

## 数値のエラーと条件付きの返却

値の検査には二つのエラー候補と検査中に生成した診断を使う。
呼び出し元から渡した整数も、選ばれなかった詳細情報のフィールドも新たな領域を確保しない。
領域の検査が必要なプログラムでの判定を確認する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/math/i32" as *

enum Failure:
    A %i32
    B %i32
    C %i32
    D %i32
    E %i32
    Unused %Info

struct Info:
    a %i32
    b %i32

struct PlaceId:
    index %i32

#import "core/traits/copy" as *
impl Clone for PlaceId:
    fn clone %fn &PlaceId PlaceId \self:
        *self
impl Copy for PlaceId:
    fn copy_mark %fn PlaceId PlaceId \self:
        self
fn has %fn PlaceId Result bool Failure \id:
    let idx %i32 id.index
    if eq idx 0 Result::Err Failure::A idx if eq idx 1 Result::Err Failure::B idx Result::Ok eq idx 2

fn validate_place %fn i32 fn Failure fn Failure Result unit Failure \idx\missing\wrong_graph:
    if:
        eq idx 3
        Result::Err wrong_graph
        match has PlaceId idx:
            Result::Ok present: if present Result::Ok unit Result::Err missing
            Result::Err e: Result::Err e

fn check_both %fn i32 Result unit Failure \n:
    match validate_place n Failure::C n Failure::D n:
        Result::Err e: Result::Err e
        Result::Ok _valid:
            validate_place n Failure::C n Failure::E n

#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
fn main %impure fn void i32 \void:
    let xs %Vec i32 unwrap_ok v::new
    let i v::len &xs
    v::free xs
    match check_both i:
        Result::Err _e: 1
        Result::Ok _value: 0
```

## エラー候補を経由した添字の返却

同じ序数を含む二つのエラー候補を作り、選択したエラーを再帰呼び出しで返す。エラーの生成と伝搬で整数を領域の所有者として扱うと、最後の `match` に解放漏れが誤報される。

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/math/i32" as *

enum Failure:
    Unexpected %i32
    Missing %i32
    WrongGraph %i32
    Invalid %i32

fn validate_place %fn i32 fn Failure fn Failure Result unit Failure \idx\missing\wrong_graph:
    if:
        eq idx 3
        Result::Err wrong_graph
        if eq idx 2 Result::Ok unit Result::Err missing

fn record %fn i32 fn i32 Result unit Failure \index\ordinal:
    if:
        eq index 100
        Result::Err Failure::Invalid ordinal
        match validate_place index Failure::Missing ordinal Failure::WrongGraph ordinal:
            Result::Err e: Result::Err e
            Result::Ok _valid: Result::Ok unit

fn assign_payload %fn i32 fn i32 fn i32 fn i32 Result unit Failure \i\n\j\m:
    if:
        eq i n
        if eq j m Result::Ok unit Result::Err Failure::Unexpected j
        if:
            eq i 2
            match record i j:
                Result::Err e: Result::Err e
                Result::Ok _valid: assign_payload add i 1 n add j 1 m
            Result::Err Failure::Unexpected i

fn main %fn void i32 \void:
    match assign_payload 2 4 1 2:
        Result::Err e:
            match e:
                Failure::Unexpected index: index
                _: 1
        Result::Ok _value: 0
```
