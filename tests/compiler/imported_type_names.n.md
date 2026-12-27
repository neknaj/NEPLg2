# import した型の参照

モジュールの別名を付けた型名は、公開元の宣言と同じ型を指す。
型注釈、コンストラクタ、パターンを同じ宣言に対して照合する。

## 修飾した列挙型を引数で受け取る

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as opt

fn read %fn opt::Option i32 i32 \value:
    match value:
        opt::Option::Some x: x
        opt::Option::None: 0

fn main %fn void i32 \void:
    read opt::some 7
```

## 型とコンストラクタの両方にモジュールの別名を指定する

neplg2:test
ret: 11
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as opt

fn main %fn void i32 \void:
    let build %fn i32 opt::Option i32 @opt::Option::Some
    match build 11:
        opt::Option::Some x: x
        opt::Option::None: 0
```

## 選択 import した型の別名に元の型引数の個数を適用する

neplg2:test
ret: 13
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as { Result as Outcome }

fn main %fn void i32 \void:
    let result %Outcome i32 str Outcome::Ok 13
    match result:
        Outcome::Ok x: x
        Outcome::Err _: 0
```

## 修飾した構造体のフィールドを参照する

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "neplg2/core/infra/span" as position

fn start %fn position::SelfhostSourceSpan i32 \value:
    value.start

fn main %fn void i32 \void:
    start position::source_span_new_unchecked 0 3 8
```

## 無関係なモジュールの公開型を別の名前空間から参照できない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as opt
#import "core/result" as result

fn inspect %fn result::Option i32 i32 \_: 0

fn main %fn void i32 \void: 0
```

## 同じ別名に異なる型を割り当てた場合は曖昧性を診断する

neplg2:test[compile_fail]
diag_code: resolve.import.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as { Option as Choice }
#import "core/result" as { Result as Choice }

fn inspect %fn Choice i32 str i32 \_: 0

fn main %fn void i32 \void: 0
```

## 修飾したパターンから照合対象の型を推論する

二つの `make` は引数が同じで戻り型が異なる。
`opt::Option::Some` が指す列挙型により、`Option i32` を返す定義を選択する。

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as opt

fn make %fn i32 opt::Option i32 \n: opt::some n
fn make %fn i32 i32 \n: 0

fn main %fn void i32 \void:
    match make 17:
        opt::Option::Some x: x
        opt::Option::None: 0
```

## 同名のバリアントを持つ別の列挙型を診断する

neplg2:test[compile_fail]
diag_code: type.match.variant_unknown
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as opt

enum Other:
    Some %i32

fn main %fn void i32 \void:
    match opt::some 5:
        Other::Some x: x
        opt::Option::None: 0
```

## パターンに指定したモジュールの別名を検査する

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as opt

fn main %fn void i32 \void:
    match opt::some 7:
        unknown::Option::Some x: x
        opt::Option::None: 0
```

## モジュール別名と型の選択 import を併用する

`opt::some` のように関数を修飾して使い、型名は `Option` と短く記述できる。
選択 import の対象外の関数には引き続きモジュールの別名を付ける。

neplg2:test
ret: 19
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as opt
#import "core/option" as { Option }

fn main %fn void i32 \void:
    let value %Option i32 opt::some 19
    match value:
        Option::Some n: n
        Option::None: 0
```

## import で指定していない型名を非修飾で参照した場合に診断する

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as opt

fn read %fn Option i32 i32 \item: opt::unwrap item
fn main %fn void i32 \void: read opt::some 3
```

## モジュールの別名だけで import した型名はパターンでも修飾する

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target core
#no_prelude
#import "core/option" as opt

fn main %fn void i32 \void:
    match opt::some 3:
        Option::Some n: n
        opt::Option::None: 0
```
