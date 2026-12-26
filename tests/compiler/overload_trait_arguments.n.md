# オーバーロードの trait 制約と型引数

同じ引数型と戻り値型を持つ定義を trait 制約で選択する。宣言順によって結果が変化しないことを検査する。

## 型引数から関数値を選択する

neplg2:test
ret: 31
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x
fn read <.T: Number> %fn .T i32 \x: Number::value x
fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    let f @read<i32>
    f 31
```

## 入れ子の呼び出しを明示的な型引数で確定する

neplg2:test
ret: 31
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Number> %fn .T i32 \x: Number::value x
fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x
fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    keep read<i32> 31
```

## パイプの先頭と引数から型を推論する

neplg2:test
ret: 17
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x
fn read <.T: Number> %fn .T i32 \x: Number::value x
fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    true |> read |> keep
```

## 関数値をパイプで受け渡す

neplg2:test
ret: 35
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Number> %fn .T i32 \x: Number::value x
fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x
fn apply %fn fn i32 i32 fn i32 i32 \f\n: f n
fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    @read<i32> |> apply 35
```

## 制約で区別できない関数値に定義を割り当てない

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Switch> %fn .T i32 \x: Switch::value x
fn read <.T: Number> %fn .T i32 \x: Number::value x
impl Switch for i32:
    fn value %fn i32 i32 \_: 29
fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    let f @read<i32>
    0
```

## 制約を満たす関数が複数ある場合に呼び出しを拒否する

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Number> %fn .T i32 \x: Number::value x
fn read <.T: Switch> %fn .T i32 \x: Switch::value x
impl Switch for i32:
    fn value %fn i32 i32 \_: 29
fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    read<i32> 54
```

## 関数値の型引数がどちらの制約も満たさない

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x
fn read <.T: Number> %fn .T i32 \x: Number::value x
fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    let f @read<str>
    0
```

## 通常の呼び出しの型引数がどちらの制約も満たさない

neplg2:test[compile_fail]
diag_code: type.trait_bound.unsatisfied
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Number> %fn .T i32 \x: Number::value x
fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x
fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    read<str> "test"
```

## 選択した関数の effect が呼び出し元と一致しない

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Number> %fn .T i32 \x: Number::value x
fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x
fn keep %fn i32 i32 \x: x

fn main %fn void i32 \void:
    read<bool> true
```

## 既知の関数値の型引数が多すぎる場合を識別する

neplg2:test[compile_fail]
diag_code: type.overload.type_args_mismatch
```neplg2
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x
fn read <.T: Number> %fn .T i32 \x: Number::value x
fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    let f @read<i32, bool>
    0
```

## 外側の制約に適合する借用引数の関数を選ぶ

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#no_prelude
#import "core/traits/copy" as *

struct Item:
    rank %i32

struct Bucket<.T>:
    item %.T

fn select <.T: Copy> %fn &Bucket .T fn fn .T bool i32 \_\_: 1
fn select <.T> %fn &Bucket .T fn fn &.T bool i32 \_\_: 2

fn valid %fn Item bool \_: false
fn valid %fn &Item bool \_: true

fn main %fn void i32 \void:
    let bucket %Bucket Item Bucket (Item 0)
    select &bucket @valid
```

## 宣言順を逆にしてパイプで引き渡す

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#no_prelude
#import "core/traits/copy" as *

struct Item:
    rank %i32

struct Bucket<.T>:
    item %.T

fn select <.T> %fn &Bucket .T fn fn &.T bool i32 \_\_: 2
fn select <.T: Copy> %fn &Bucket .T fn fn .T bool i32 \_\_: 1

fn valid %fn Item bool \_: false
fn valid %fn &Item bool \_: true

fn main %fn void i32 \void:
    let bucket %Bucket Item Bucket (Item 0)
    &bucket |> select<Item> @valid
```

## 引数が Copy を満たして両方の候補に一致する場合は曖昧さを報告する

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "core/traits/copy" as *

struct Bucket<.T>:
    item %.T

fn select <.T> %fn &Bucket .T fn fn &.T bool i32 \_\_: 2
fn select <.T: Copy> %fn &Bucket .T fn fn .T bool i32 \_\_: 1

fn valid %fn i32 bool \_: false
fn valid %fn &i32 bool \_: true

fn main %fn void i32 \void:
    let bucket %Bucket i32 Bucket 0
    select<i32> &bucket @valid
```
