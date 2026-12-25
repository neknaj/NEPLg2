# 整数演算の境界値

各例を Wasm と LLVM で実行する。`require` は個々の計算結果が期待値と一致しない場合に停止する。`should_panic` の例では、演算自体がトラップを生じる。

## i32 の加減算と乗算は下位 32 ビットを返す

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    require eq add 2147483647 1 -2147483648
    require eq sub -2147483648 1 2147483647
    require eq mul 536870911 4 2147483644
    require eq mul 536870912 4 -2147483648
    require eq mul 1073741824 4 0
    require eq mul 1073741825 4 4
    1
```

## i32 のシフト幅には下位 5 ビットを用いる

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/bitwise/shift" as *
#import "core/math/i32/compare" as *

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    require eq shl 1 32 1
    require eq shl 1 33 2
    require eq shl 1 -1 -2147483648
    require eq shr_s -8 34 -2
    require eq shr_s -8 -1 -1
    require eq shr_u -1 32 -1
    require eq shr_u -1 -1 1
    require eq rotl 1 33 2
    require eq rotr 1 -1 2
    1
```

## i64 のシフト幅には下位 6 ビットを用いる

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i64/bitwise/shift" as *
#import "core/math/convert/width" as *
#import "core/math/i64/compare" as *

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    require eq shl (extend_s_i32_to_i64 1) (extend_s_i32_to_i64 64) extend_s_i32_to_i64 1
    require eq shl (extend_s_i32_to_i64 1) (extend_s_i32_to_i64 65) extend_s_i32_to_i64 2
    require eq shr_s (extend_s_i32_to_i64 -8) (extend_s_i32_to_i64 66) extend_s_i32_to_i64 -2
    require eq shr_u (extend_s_i32_to_i64 -1) (extend_s_i32_to_i64 -1) extend_s_i32_to_i64 1
    require eq rotl (extend_s_i32_to_i64 1) (extend_s_i32_to_i64 65) extend_s_i32_to_i64 2
    1
```

## i32 の最小値を −1 で割った余りは 0 になる

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/arith" as *

fn main %fn void i32 \void:
    rem_s -2147483648 -1
```

## i32 の商を 0 方向に丸め、剰余の符号を被除数に合わせる

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    require eq div_s -7 3 -2
    require eq div_s 7 -3 -2
    require eq rem_s -7 3 -1
    require eq rem_s 7 -3 1
    require eq div_s -2147483648 1 -2147483648
    require eq rem_s -2147483648 -3 -2
    require eq div_u -1 2 2147483647
    require eq rem_u -1 2 1
    1
```

## i64 の最小値を −1 で割った余りは 0 になる

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    let min shl (extend_s_i32_to_i64 1) (extend_s_i32_to_i64 63)
    wrap_i64_to_i32 rem_s min extend_s_i32_to_i64 -1
```

## i64 の商と剰余を符号の有無に従って求める

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i64/arith" as *
#import "core/math/convert/width" as *
#import "core/math/i64/compare" as *

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    require eq div_s (extend_s_i32_to_i64 -7) (extend_s_i32_to_i64 3) extend_s_i32_to_i64 -2
    require eq rem_s (extend_s_i32_to_i64 -7) (extend_s_i32_to_i64 3) extend_s_i32_to_i64 -1
    require eq div_u (extend_s_i32_to_i64 -1) (extend_s_i32_to_i64 -1) extend_s_i32_to_i64 1
    require eq rem_u (extend_s_i32_to_i64 -1) (extend_s_i32_to_i64 2) extend_s_i32_to_i64 1
    1
```

## i32 の符号付き除算で商が表現範囲を超える

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/arith" as *

fn main %fn void i32 \void:
    div_s -2147483648 -1
```

## i64 の符号付き除算で商が表現範囲を超える

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    let min shl (extend_s_i32_to_i64 1) (extend_s_i32_to_i64 63)
    wrap_i64_to_i32 div_s min extend_s_i32_to_i64 -1
```

## i32 の div_s は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/arith" as *

fn main %fn void i32 \void:
    div_s 7 0
```

## i32 の div_u は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/arith" as *

fn main %fn void i32 \void:
    div_u 7 0
```

## i32 の rem_s は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/arith" as *

fn main %fn void i32 \void:
    rem_s 7 0
```

## i32 の rem_u は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32/arith" as *

fn main %fn void i32 \void:
    rem_u 7 0
```

## i64 の div_s は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i64/arith" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    wrap_i64_to_i32 div_s (extend_s_i32_to_i64 7) (extend_s_i32_to_i64 0)
```

## i64 の div_u は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i64/arith" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    wrap_i64_to_i32 div_u (extend_s_i32_to_i64 7) (extend_s_i32_to_i64 0)
```

## i64 の rem_s は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i64/arith" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    wrap_i64_to_i32 rem_s (extend_s_i32_to_i64 7) (extend_s_i32_to_i64 0)
```

## i64 の rem_u は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i64/arith" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    wrap_i64_to_i32 rem_u (extend_s_i32_to_i64 7) (extend_s_i32_to_i64 0)
```

## u8 の div_u は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/u8/arith" as *
#import "core/cast" as *

fn main %fn void i32 \void:
    let a %u8 cast 7
    let b %u8 cast 0
    let r %u8 div_u a b
    cast r
```

## u8 の rem_u は除数が 0 のときに停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/u8/arith" as *
#import "core/cast" as *

fn main %fn void i32 \void:
    let a %u8 cast 7
    let b %u8 cast 0
    let r %u8 rem_u a b
    cast r
```
