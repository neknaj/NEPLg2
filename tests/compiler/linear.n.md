# 線型値の引き渡しと未処理経路の検査

## パイプで所有権を渡す

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let t Ticket::Open 17
    t |> finish
```

## 型引数を介して所有権を返す

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn pass <.T> %fn .T .T \x:
    x

fn main %fn void i32 \void:
    let t Ticket::Open 17
    finish pass t
```

## 未処理の局所変数が残る

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let t Ticket::Open 17
    0
```

## let の `_` が線型値を破棄する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let _ Ticket::Open 17
    0
```

## 呼び出しの戻り値を破棄する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn make %fn void Ticket \void:
    Ticket::Open 17

fn main %fn void i32 \void:
    make;
    0
```

## 束縛せずに構築した値を破棄する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    Ticket::Open 17;
    0
```

## 処理済みの値を再使用する

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let t Ticket::Open 17
    finish t;
    finish t
```

## 値で受け取った引数を処理せずに戻る

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn lose %fn Ticket i32 \x:
    0

fn main %fn void i32 \void:
    let t Ticket::Open 17
    lose t
```

## 未使用の関数でも引数の消費を検査する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn unused %fn Ticket i32 \x:
    0

fn main %fn void i32 \void:
    0
```

## 未使用の関数でも生成した値の消費を検査する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn unused %fn void i32 \void:
    let t Ticket::Open 17
    0

fn main %fn void i32 \void:
    0
```

## 無名引数にも消費の義務がある

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn lose %fn Ticket i32 \_:
    0

fn main %fn void i32 \void:
    lose Ticket::Open 17
```

## 同名の変数を束縛しても元の値は残る

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let t Ticket::Open 17
    let t Ticket::Open 19
    finish t
```

## 型引数が線型型に確定した関数内で値を破棄する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn discard <.T> %fn .T i32 \x:
    0

fn main %fn void i32 \void:
    let t Ticket::Open 17
    discard t
```

## 関数引数を通じて線型値を処理する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn apply %fn Ticket fn (fn Ticket i32) i32 \x\f:
    f x

fn main %fn void i32 \void:
    let x Ticket::Open 17
    let f @finish
    apply x f
```

## 借用した後に値を処理する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn check %fn &Ticket i32 \v:
    match v:
        Ticket::Open _:
            0

fn main %fn void i32 \void:
    let t Ticket::Open 17
    check &t;
    finish t
```

## 借用による検査の後に所有値が残る

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let t Ticket::Open 17
    match &t:
        Ticket::Open _:
            1
```

## 参照フィールドは所有権を移さない

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Borrowed:
    child %&Ticket

fn main %fn void i32 \void:
    let t Ticket::Open 17
    let b Borrowed &t
    finish t
```

## どちらの分岐でも値を処理する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn keep %fn void bool \void:
    true

fn main %fn void i32 \void:
    let t Ticket::Open 17
    if keep finish t finish t
```

## 片方の分岐だけで値を処理する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn keep %fn void bool \void:
    true

fn main %fn void i32 \void:
    let t Ticket::Open 17
    if keep finish t 0
```

## 異常終了する経路は正常復帰しない

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let t Ticket::Open 17
    if:
        true
        then finish t
        else:
            #intrinsic "unreachable" <> ()
```

## 反復ごとに元の値を消費して次の値を代入する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let mut t Ticket::Open 17
    let mut run true
    while run:
        do:
            set t Ticket::Open finish t
            set run false
    finish t
```

## ループ内の局所変数を処理し忘れる

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let mut run true
    while run:
        do:
            let t Ticket::Open 17
            set run false
    0
```

## ループ内で未処理の値を上書きする

neplg2:test[compile_fail]
diag_code: resource.move.linear_overwrite
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let mut x Ticket::Open 17
    let mut active true
    while active:
        do:
            let y Ticket::Open 2
            set x y
            set active false
    finish x
```

## 未処理の値を上書きする

neplg2:test[compile_fail]
diag_code: resource.move.linear_overwrite
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let mut t Ticket::Open 4
    set t Ticket::Open 17
    finish t
```

## 代入先の値を右辺で処理する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let mut t Ticket::Open 17
    set t Ticket::Open finish t
    finish t
```

## 二つのフィールドを順に取り出す

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *
#import "core/math" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Pair:
    first %Ticket
    second %Ticket

fn main %fn void i32 \void:
    let p Pair Ticket::Open 8 Ticket::Open 9
    let a finish get p "first"
    let b finish get p "second"
    add a b
```

## 構造体の片方のフィールドが残る

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Pair:
    first %Ticket
    second %Ticket

fn main %fn void i32 \void:
    let p Pair Ticket::Open 8 Ticket::Open 9
    finish get p "first"
```

## 同じフィールドを二度取り出す

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Pair:
    first %Ticket
    second %Ticket

fn main %fn void i32 \void:
    let x Ticket::Open 1
    let y Ticket::Open 17
    let p Pair x y
    finish get p "first";
    finish get p "first";
    finish get p "second"
```

## 一時的な構造体に未処理のフィールドが残る

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Pair:
    first %Ticket
    second %Ticket

fn main %fn void i32 \void:
    finish get Pair Ticket::Open 1 Ticket::Open 2 "first"
```

## 所有するフィールドを上書きする

neplg2:test[compile_fail]
diag_code: resource.move.linear_overwrite
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Pair:
    first %Ticket
    second %Ticket

fn main %fn void i32 \void:
    let mut p Pair Ticket::Open 1 Ticket::Open 17
    put &mut p "first" Ticket::Open 2
    finish get p "first";
    finish get p "second"
```

## 移動後のフィールドを再初期化する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Pair:
    first %Ticket
    second %Ticket

fn main %fn void i32 \void:
    let mut p Pair Ticket::Open 2 Ticket::Open 17
    let a finish get p "first"
    put &mut p "first" Ticket::Open a
    finish get p "first";
    finish get p "second"
```

## タプルに未処理の値が残る

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let p Tuple:
        Ticket::Open 17
        3
    0
```

## タプルから線型値を取り出す

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/field" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let p Tuple:
        Ticket::Open 17
        3
    finish get p 0
```

## 線型型の状態をワイルドカードで破棄する

neplg2:test[compile_fail]
diag_code: resource.move.linear_pattern
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let t Ticket::Open 17
    match t:
        _:
            1
```

## ペイロードのない状態を明示して消費する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

linear enum Permit:
    Granted

fn main %fn void i32 \void:
    let permit Permit::Granted
    match permit:
        Permit::Granted:
            17
```

## 型引数を持つ公開線型型を分解する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

pub linear enum Packet<.T>:
    Sent %.T

fn main %fn void i32 \void:
    let packet %Packet i32 Packet::Sent 17
    match packet:
        Packet::Sent x:
            x
```

## 型引数が i32 でも線型性を保持する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

pub linear enum TicketBox<.T>:
    Full %.T

fn main %fn void i32 \void:
    let x %TicketBox i32 TicketBox::Full 17
    0
```

## Err に戻された線型値を `_` で破棄する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4
#import "core/result" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let r %Result i32 Ticket Result::Err Ticket::Open 17
    match r:
        Result::Ok x:
            x
        Result::Err _:
            0
```

## Err に戻された線型値を処理する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/result" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn make %fn i32 Result i32 Ticket \x:
    Result::Err Ticket::Open x

fn main %fn void i32 \void:
    let result make 17
    match result:
        Result::Ok ok:
            ok
        Result::Err t:
            finish t
```

## 線型値を返し得る Result を破棄する

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4
#import "core/result" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn make %fn i32 Result i32 Ticket \x:
    Result::Err Ticket::Open x

fn main %fn void i32 \void:
    make 17;
    0
```

## 線型ペイロードを束縛せずに破棄する

neplg2:test[compile_fail]
diag_code: resource.move.linear_pattern
```neplg2
#entry main
#target core
#indent 4
#import "core/result" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let r %Result Ticket i32 Result::Ok Ticket::Open 17
    match r:
        Result::Ok:
            0
        Result::Err x:
            x
```

## ワイルドカードが線型ペイロードを含む場合を拒否する

neplg2:test[compile_fail]
diag_code: resource.move.linear_pattern
```neplg2
#entry main
#target core
#indent 4
#import "core/result" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let r %Result Ticket i32 Result::Ok Ticket::Open 17
    match r:
        Result::Err e:
            1
        _:
            0
```

## 処理済みの分岐以外がすべて通常の値ならワイルドカードを許す

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/result" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let r %Result Ticket i32 Result::Ok Ticket::Open 17
    match r:
        Result::Ok t:
            finish t
        _:
            0
```

## 総称関数を通じて Result の所有権を渡す

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/result" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn pass <.T> %fn .T .T \x:
    x

fn main %fn void i32 \void:
    let x %Result Ticket i32 Result::Ok Ticket::Open 17
    x |> pass |> unwrap_ok |> finish
```

## unwrap_ok の Err 側は正常復帰しない

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/result" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let r %Result i32 Ticket Result::Ok 17
    unwrap_ok r
```

## Option 内の Result を処理する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/result" as *
#import "core/option" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let x Ticket::Open 17
    let r %Option Result Ticket i32 Option::Some Result::Ok x
    match r:
        Option::Some inner:
            match inner:
                Result::Ok y:
                    finish y
                Result::Err _:
                    1
        Option::None:
            0
```

## 型引数を介して所有する Option が残る

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4
#import "core/option" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Wrapper<.T>:
    field %Option .T

fn main %fn void i32 \void:
    let p %Wrapper Ticket Wrapper Option::Some Ticket::Open 17
    0
```

## 型引数を介して所有する Option を処理する

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/option" as *
#import "core/field" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Wrapper<.T>:
    field %Option .T

fn main %fn void i32 \void:
    let p %Wrapper Ticket Wrapper Option::Some Ticket::Open 17
    match get p "field":
        Option::Some t:
            finish t
        Option::None:
            0
```

## 同じ総称型を二重に適用しても義務が残る

neplg2:test[compile_fail]
diag_code: resource.move.linear_unconsumed
```neplg2
#entry main
#target core
#indent 4

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

struct Wrapper<.T>:
    field %.T

fn main %fn void i32 \void:
    let u %Wrapper Wrapper Ticket Wrapper Wrapper Ticket::Open 17
    0
```

## 線型値に Copy を実装する

neplg2:test[compile_fail]
diag_code: type.linear.impl_conflict
```neplg2
#entry main
#target core
#indent 4
#import "core/traits/copy" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

impl Copy for Ticket:
    fn copy_mark %fn Ticket Ticket \t:
        t

fn main %fn void i32 \void:
    0
```

## 線型値に Clone を実装する

neplg2:test[compile_fail]
diag_code: type.linear.impl_conflict
```neplg2
#entry main
#target core
#indent 4
#import "core/traits/copy" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

impl Clone for Ticket:
    fn clone %fn &Ticket Ticket \t:
        Ticket::Open 1

fn main %fn void i32 \void:
    0
```

## 線型値に暗黙の Drop を実装する

neplg2:test[compile_fail]
diag_code: type.linear.impl_conflict
```neplg2
#entry main
#target core
#indent 4
#import "core/traits/drop" as *

linear enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

impl Drop for Ticket:
    fn drop %impure fn &Ticket unit \t:
        unit

fn main %fn void i32 \void:
    0
```

## 通常の列挙型の破棄と識別子 linear を許す

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#indent 4
#import "core/traits/copy" as *

enum Ticket:
    Open %i32

fn finish %fn Ticket i32 \ticket:
    match ticket:
        Ticket::Open id:
            id

fn main %fn void i32 \void:
    let linear 17
    let _ Ticket::Open linear
    linear
```
