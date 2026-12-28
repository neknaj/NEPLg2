# 高階関数と関数値の適用

関数宣言では、仮引数の個数が引数型と戻り値型の境界を決める。
`%fn i32 fn i32 i32` に `\x:` が続く関数は一つの引数を受け取り、関数を返す。
同じ型表記に `\x\y:` が続く関数は二つの引数を受け取り、整数を返す。
仮引数自体の型に含まれる `fn` は、外側の関数の仮引数に数えない。

## 引数の先頭に関数を置く

neplg2:test
ret: 11
```neplg2
#entry main
#target core
#no_prelude

fn id %fn i32 i32 \x: x
fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x

fn main %fn void i32 \void:
    apply @id 11
```

## 最後の引数に関数を置く

neplg2:test
ret: 13
```neplg2
#entry main
#target core
#no_prelude

fn id %fn i32 i32 \x: x
fn apply %fn i32 fn fn i32 i32 i32 \x\f: f x

fn main %fn void i32 \void:
    13 |> apply @id
```

## 関数型の仮引数を明示的に返す

neplg2:test
ret: 17
```neplg2
#entry main
#target core
#no_prelude

fn id %fn i32 i32 \x: x
fn relay %fn fn i32 i32 fn i32 i32 \f: @f

fn main %fn void i32 \void:
    let next relay @id
    next 17
```

## 関数型の仮引数を名前で返す

neplg2:test
ret: 19
```neplg2
#entry main
#target core
#no_prelude

fn id %fn i32 i32 \x: x
fn relay %fn fn i32 i32 fn i32 i32 \f: f

fn main %fn void i32 \void:
    let next relay @id
    next 19
```

## 注釈のある変数に関数型の結果を束縛する

neplg2:test
ret: 23
```neplg2
#entry main
#target core
#no_prelude

fn id %fn i32 i32 \x: x
fn relay %fn fn i32 i32 fn i32 i32 \f: f

fn main %fn void i32 \void:
    let next %fn i32 i32 relay @id
    next 23
```

## 関数を返す呼び出しをパイプの左辺に置く

neplg2:test
ret: 29
```neplg2
#entry main
#target core
#no_prelude

fn id %fn i32 i32 \x: x
fn pick %fn void fn i32 i32 \void: @id
fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x

fn main %fn void i32 \void:
    pick |> apply 29
```

## 関数を返す有引数の呼び出しを変数に束縛する

neplg2:test
ret: 31
```neplg2
#entry main
#target core
#no_prelude

fn id %fn i32 i32 \x: x
fn pick %fn i32 fn i32 i32 \_: @id

fn main %fn void i32 \void:
    let next pick 7
    next 31
```

## 外部の変数を参照しない局所関数を返す

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#no_prelude

fn make %fn i32 fn i32 i32 \x:
    fn get %fn i32 i32 \y: y
    @get

fn main %fn void i32 \void:
    let next make 2
    next 37
```

## 異なる引数型と結果型を持つ二つの関数を合成する

neplg2:test
ret: 41
```neplg2
#entry main
#target core
#no_prelude

fn choose %fn bool i32 \_: 41
fn pred %fn i32 bool \_: true
fn compose <.A,.B,.C> %fn fn .B .C fn fn .A .B fn .A .C \f\g\x: f g x

fn main %fn void i32 \void:
    compose @choose @pred 17
```

## オーバーロードから引数型と結果型が一致する関数を選ぶ

neplg2:test
ret: 43
```neplg2
#entry main
#target core
#no_prelude

fn id %fn bool bool \x: x
fn id %fn i32 i32 \x: x
fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x

fn main %fn void i32 \void:
    apply @id 43
```

## 引数の型より仮引数が多い宣言を拒否する

neplg2:test[compile_fail]
diag_code: type.argument.arity_mismatch
```neplg2
#entry main
#target core
#no_prelude

fn relay %fn i32 i32 \x\y: x

fn main %fn void i32 \void:
    0
```

## 外側の引数を参照する局所関数の返却を拒否する

neplg2:test[compile_fail]
diag_code: type.function_value.capturing_unsupported
```neplg2
#entry main
#target core
#no_prelude

fn make %fn i32 fn i32 i32 \x:
    fn get %fn i32 i32 \y: x
    @get

fn main %fn void i32 \void:
    let next make 7
    next 11
```

## 明示的な関数参照の後に続く余分な値を診断する

neplg2:test[compile_fail]
diag_code: type.stack.extra_values
```neplg2
#entry main
#target core
#no_prelude

fn id %fn i32 i32 \x: x

fn main %fn void i32 \void:
    let f @id 5
    0
```

## 関数を返す位置で引数型の不一致を検出する

neplg2:test[compile_fail]
diag_code: type.return.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn id %fn bool bool \x: x
fn pick %fn void fn i32 i32 \void: @id

fn main %fn void i32 \void:
    0
```

## pure 関数の位置で impure 関数を拒否する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude

fn ident %impure fn i32 i32 \x: x
fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x

fn main %fn void i32 \void:
    apply @ident 2
```

## 引数を必要とする関数名を変数に束縛する

neplg2:test
ret: 47
```neplg2
#entry main
#target core
#no_prelude

fn id %fn i32 i32 \x: x

fn main %fn void i32 \void:
    let f id
    f 47
```

## 引数なしの関数を期待型に従って値として返す

neplg2:test
ret: 53
```neplg2
#entry main
#target core
#no_prelude

fn value %fn void i32 \void: 53
fn get %fn void fn void i32 \void: value

fn main %fn void i32 \void:
    let f get
    f
```
