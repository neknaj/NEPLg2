# 型検査で選択した関数とバックエンドの呼び出し規約

## i32 と i64 のシフト幅を同じ式の中で区別する

`1 << 33` は `i32` では 2、`i64` では 8589934592 となる。`i64` の値を右に 33 ビット移動すると 1 に戻る。

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math/i32" as *
#import "core/math/i64" as *
fn main %fn void i32 \void:
    let one %i64 cast 1
    let high %i64 one |> shl cast 33
    let low %i32 1 |> shl 33
    let restored %i64 high |> shr_u cast 33
    if eq high cast low 1 if eq restored one low 3
```

## 平方根と大小比較で f32 と f64 を併用する

両方の型で `sqrt` を呼び、`f32` の `min` と `f64` の `max` に結果を渡す。

neplg2:test
ret: 11
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math/f32" as *
#import "core/math/f64" as *
fn main %fn void i32 \void:
    let a %f32 sqrt 25.0
    let b %f64 cast 36 |> sqrt
    let c %f32 min a 7.0
    let d %f64 max b cast 1
    if eq c 5.0 if eq d cast 6 11 2 1
```

## 倍精度の切り下げと偶数丸めを区別する

`floor` と同名の外部関数を定義すると、LLVM が生成した libm の呼び出しが自分自身に戻る。`3.5` を切り下げた結果は 3、最近接偶数に丸めた結果は 4 になる。

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math/f64" as *
fn main %fn void i32 \void:
    let seven %f64 cast 7
    let two %f64 cast 2
    let x %f64 seven |> div two
    let a %f64 x |> floor
    let b %f64 x |> nearest
    let c %f64 cast 5 |> div two |> nearest
    if eq a cast 3 if eq b cast 4 if eq c two 7 3 2 1
```

## 単精度で中間値の丸めとゼロの符号を保存する

`min` と `max` が選んだゼロの符号を `copysign` で調べる。

neplg2:test
ret: 9
```neplg2
#entry main
#target core
#no_prelude
#import "core/math/f32" as *
#import "core/traits/copy" as *
fn main %fn void i32 \void:
    let a %f32 2.5 |> nearest
    let b %f32 3.5 |> nearest
    let z %f32 div 0.0 -1.0
    let c %f32 min 0.0 z
    let d %f32 max z 0.0
    if eq a 2.0 if eq b 4.0 if eq copysign 1.0 c -1.0 if eq copysign 1.0 d 1.0 9 4 3 2 1
```

## 構造体のアドレスから右フィールドを読む

`observe_pair` は共有参照を受け取り、先頭から 4 バイト先の `right` を読み出す。

neplg2:test
ret: 2
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field

struct Pair:
    left %i32
    right %i32

fn observe_pair %fn &Pair i32 \p:
    let right %&i32 field::get_ref p "right"
    *right

fn main %fn void i32 \void:
    let p %Pair Pair 1 2
    observe_pair &p
```
