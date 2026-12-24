# 浮動小数点数から整数への変換

`reinterpret` に渡す値は IEEE 754 のビット列である。`pack` は 32 ビットずつ指定した上位と下位のビットを連結する。入力を正確に再現するため、各 32 ビットの値を `i32` として表記する。

通常変換では下限と、上限を初めて超える値の直前を検査する。飽和変換では同じ境界の外側、NaN、正負の無限大を検査する。符号なし整数の結果も同じ幅の符号付き整数とビット列で比較する。

## f32 から 32 ビット整数への通常変換と飽和変換

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/i32/compare" as *

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    require eq (trunc_s_f32_to_i32 reinterpret_i32_to_f32 -0x31000000) -2147483648
    require eq (trunc_s_f32_to_i32 reinterpret_i32_to_f32 0x4effffff) 2147483520
    require eq (trunc_u_f32_to_i32 reinterpret_i32_to_f32 -0x40c00000) 0
    require eq (trunc_u_f32_to_i32 reinterpret_i32_to_f32 0x4f7fffff) -256
    require eq (trunc_sat_s_f32_to_i32 reinterpret_i32_to_f32 0x7fc00000) 0
    require eq (trunc_sat_u_f32_to_i32 reinterpret_i32_to_f32 0x7fc00000) 0
    require eq (trunc_sat_s_f32_to_i32 reinterpret_i32_to_f32 -0x00800000) -2147483648
    require eq (trunc_sat_s_f32_to_i32 reinterpret_i32_to_f32 0x7f800000) 2147483647
    require eq (trunc_sat_s_f32_to_i32 reinterpret_i32_to_f32 0x4f000000) 2147483647
    require eq (trunc_sat_s_f32_to_i32 reinterpret_i32_to_f32 -0x30ffffff) -2147483648
    require eq (trunc_sat_u_f32_to_i32 reinterpret_i32_to_f32 -0x40800000) 0
    require eq (trunc_sat_u_f32_to_i32 reinterpret_i32_to_f32 0x4f800000) -1
    require eq (trunc_sat_u_f32_to_i32 reinterpret_i32_to_f32 0x7f800000) -1
    require eq (trunc_sat_u_f32_to_i32 reinterpret_i32_to_f32 -0x00800000) 0
    1
```

## f64 から 32 ビット整数への通常変換と飽和変換

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *
#import "core/math/i32/compare" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    require eq (trunc_s_f64_to_i32 reinterpret_i64_to_f64 pack -0x3e200000 0) -2147483648
    require eq (trunc_s_f64_to_i32 reinterpret_i64_to_f64 pack -0x3e200000 0x00180000) -2147483648
    require eq (trunc_s_f64_to_i32 reinterpret_i64_to_f64 pack 0x41dfffff -1) 2147483647
    require eq (trunc_u_f64_to_i32 reinterpret_i64_to_f64 pack -0x40180000 0) 0
    require eq (trunc_u_f64_to_i32 reinterpret_i64_to_f64 pack 0x41efffff -1) -1
    require eq (trunc_sat_s_f64_to_i32 reinterpret_i64_to_f64 pack 0x7ff80000 0) 0
    require eq (trunc_sat_u_f64_to_i32 reinterpret_i64_to_f64 pack 0x7ff80000 0) 0
    require eq (trunc_sat_s_f64_to_i32 reinterpret_i64_to_f64 pack -0x00100000 0) -2147483648
    require eq (trunc_sat_s_f64_to_i32 reinterpret_i64_to_f64 pack 0x7ff00000 0) 2147483647
    require eq (trunc_sat_s_f64_to_i32 reinterpret_i64_to_f64 pack 0x41e00000 0) 2147483647
    require eq (trunc_sat_s_f64_to_i32 reinterpret_i64_to_f64 pack -0x3e200000 0x00200000) -2147483648
    require eq (trunc_sat_u_f64_to_i32 reinterpret_i64_to_f64 pack -0x40100000 0) 0
    require eq (trunc_sat_u_f64_to_i32 reinterpret_i64_to_f64 pack 0x41f00000 0) -1
    require eq (trunc_sat_u_f64_to_i32 reinterpret_i64_to_f64 pack 0x7ff00000 0) -1
    require eq (trunc_sat_u_f64_to_i32 reinterpret_i64_to_f64 pack -0x00100000 0) 0
    1
```

## f32 から 64 ビット整数への通常変換と飽和変換

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *
#import "core/math/i64/compare" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    require eq (trunc_s_f32_to_i64 reinterpret_i32_to_f32 -0x21000000) pack -0x80000000 0
    require eq (trunc_s_f32_to_i64 reinterpret_i32_to_f32 0x5effffff) pack 0x7fffff80 0
    require eq (trunc_u_f32_to_i64 reinterpret_i32_to_f32 -0x40c00000) pack 0 0
    require eq (trunc_u_f32_to_i64 reinterpret_i32_to_f32 0x5f7fffff) pack -0x00000100 0
    require eq (trunc_sat_s_f32_to_i64 reinterpret_i32_to_f32 0x7fc00000) pack 0 0
    require eq (trunc_sat_u_f32_to_i64 reinterpret_i32_to_f32 0x7fc00000) pack 0 0
    require eq (trunc_sat_s_f32_to_i64 reinterpret_i32_to_f32 -0x00800000) pack -0x80000000 0
    require eq (trunc_sat_s_f32_to_i64 reinterpret_i32_to_f32 0x7f800000) pack 0x7fffffff -1
    require eq (trunc_sat_s_f32_to_i64 reinterpret_i32_to_f32 0x5f000000) pack 0x7fffffff -1
    require eq (trunc_sat_s_f32_to_i64 reinterpret_i32_to_f32 -0x20ffffff) pack -0x80000000 0
    require eq (trunc_sat_u_f32_to_i64 reinterpret_i32_to_f32 -0x40800000) pack 0 0
    require eq (trunc_sat_u_f32_to_i64 reinterpret_i32_to_f32 0x5f800000) pack -1 -1
    require eq (trunc_sat_u_f32_to_i64 reinterpret_i32_to_f32 0x7f800000) pack -1 -1
    require eq (trunc_sat_u_f32_to_i64 reinterpret_i32_to_f32 -0x00800000) pack 0 0
    1
```

## f64 から 64 ビット整数への通常変換と飽和変換

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *
#import "core/math/i64/compare" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    require eq (trunc_s_f64_to_i64 reinterpret_i64_to_f64 pack -0x3c200000 0) pack -0x80000000 0
    require eq (trunc_s_f64_to_i64 reinterpret_i64_to_f64 pack 0x43dfffff -1) pack 0x7fffffff -0x00000400
    require eq (trunc_u_f64_to_i64 reinterpret_i64_to_f64 pack -0x40180000 0) pack 0 0
    require eq (trunc_u_f64_to_i64 reinterpret_i64_to_f64 pack 0x43efffff -1) pack -1 -0x00000800
    require eq (trunc_sat_s_f64_to_i64 reinterpret_i64_to_f64 pack 0x7ff80000 0) pack 0 0
    require eq (trunc_sat_u_f64_to_i64 reinterpret_i64_to_f64 pack 0x7ff80000 0) pack 0 0
    require eq (trunc_sat_s_f64_to_i64 reinterpret_i64_to_f64 pack -0x00100000 0) pack -0x80000000 0
    require eq (trunc_sat_s_f64_to_i64 reinterpret_i64_to_f64 pack 0x7ff00000 0) pack 0x7fffffff -1
    require eq (trunc_sat_s_f64_to_i64 reinterpret_i64_to_f64 pack 0x43e00000 0) pack 0x7fffffff -1
    require eq (trunc_sat_s_f64_to_i64 reinterpret_i64_to_f64 pack -0x3c200000 1) pack -0x80000000 0
    require eq (trunc_sat_u_f64_to_i64 reinterpret_i64_to_f64 pack -0x40100000 0) pack 0 0
    require eq (trunc_sat_u_f64_to_i64 reinterpret_i64_to_f64 pack 0x43f00000 0) pack -1 -1
    require eq (trunc_sat_u_f64_to_i64 reinterpret_i64_to_f64 pack 0x7ff00000 0) pack -1 -1
    require eq (trunc_sat_u_f64_to_i64 reinterpret_i64_to_f64 pack -0x00100000 0) pack 0 0
    1
```

## trunc_s_f32_to_i32 は NaN で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *

fn main %fn void i32 \void:
    trunc_s_f32_to_i32 reinterpret_i32_to_f32 0x7fc00000
```

## trunc_s_f32_to_i32 は 2^31 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *

fn main %fn void i32 \void:
    trunc_s_f32_to_i32 reinterpret_i32_to_f32 0x4f000000
```

## trunc_s_f32_to_i32 は −2^31 の直下で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *

fn main %fn void i32 \void:
    trunc_s_f32_to_i32 reinterpret_i32_to_f32 -0x30ffffff
```

## trunc_u_f32_to_i32 は −1 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *

fn main %fn void i32 \void:
    trunc_u_f32_to_i32 reinterpret_i32_to_f32 -0x40800000
```

## trunc_u_f32_to_i32 は 2^32 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *

fn main %fn void i32 \void:
    trunc_u_f32_to_i32 reinterpret_i32_to_f32 0x4f800000
```

## trunc_s_f64_to_i32 は −2147483649 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    trunc_s_f64_to_i32 reinterpret_i64_to_f64 pack -0x3e200000 0x00200000
```

## trunc_s_f64_to_i32 は 2^31 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    trunc_s_f64_to_i32 reinterpret_i64_to_f64 pack 0x41e00000 0
```

## trunc_u_f64_to_i32 は −1 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    trunc_u_f64_to_i32 reinterpret_i64_to_f64 pack -0x40100000 0
```

## trunc_u_f64_to_i32 は 2^32 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    trunc_u_f64_to_i32 reinterpret_i64_to_f64 pack 0x41f00000 0
```

## trunc_s_f32_to_i64 は −2^63 の直下で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_s_f32_to_i64 reinterpret_i32_to_f32 -0x20ffffff
```

## trunc_s_f32_to_i64 は 2^63 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_s_f32_to_i64 reinterpret_i32_to_f32 0x5f000000
```

## trunc_u_f32_to_i64 は −1 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_u_f32_to_i64 reinterpret_i32_to_f32 -0x40800000
```

## trunc_u_f32_to_i64 は 2^64 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_u_f32_to_i64 reinterpret_i32_to_f32 0x5f800000
```

## trunc_s_f64_to_i64 は −2^63 の直下で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_s_f64_to_i64 reinterpret_i64_to_f64 pack -0x3c200000 1
```

## trunc_s_f64_to_i64 は 2^63 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_s_f64_to_i64 reinterpret_i64_to_f64 pack 0x43e00000 0
```

## trunc_u_f64_to_i64 は −1 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_u_f64_to_i64 reinterpret_i64_to_f64 pack -0x40100000 0
```

## trunc_u_f64_to_i64 は 2^64 で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_u_f64_to_i64 reinterpret_i64_to_f64 pack 0x43f00000 0
```

## trunc_u_f64_to_i64 は NaN で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_u_f64_to_i64 reinterpret_i64_to_f64 pack 0x7ff80000 0
```

## trunc_s_f64_to_i64 は負の無限大で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i64" as *
#import "core/math/convert/reinterpret" as *
#import "core/math/convert/width" as *
#import "core/math/i64/arith" as *
#import "core/math/i64/bitwise/shift" as *

fn pack %fn i32 fn i32 i64 \hi\lo:
    let high shl (extend_u_i32_to_i64 hi) (extend_u_i32_to_i64 32)
    add high extend_u_i32_to_i64 lo

fn main %fn void i32 \void:
    wrap_i64_to_i32 trunc_s_f64_to_i64 reinterpret_i64_to_f64 pack -0x00100000 0
```

## trunc_u_f32_to_i32 は正の無限大で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/float/float_to_i32" as *
#import "core/math/convert/reinterpret" as *

fn main %fn void i32 \void:
    trunc_u_f32_to_i32 reinterpret_i32_to_f32 0x7f800000
```

## 整数変換では負の小数部も 0 方向に丸める

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/cast" as *
#import "core/math/i32/compare" as *

fn require %fn bool unit \ok:
    if:
        ok
        then unit
        else:
            #intrinsic "unreachable" <> ()

fn main %fn void i32 \void:
    let a %i32 cast 3.9
    let b %i32 cast -3.9
    require eq a 3
    require eq b -3
    1
```

## 組み込みの f32_to_i32 は正の無限大で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/convert/reinterpret" as *

fn main %fn void i32 \void:
    let x reinterpret_i32_to_f32 0x7f800000
    #intrinsic "f32_to_i32" <> (x)
```

## cast の通常変換は NaN で停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "core/cast" as *

fn main %fn void i32 \void:
    let x bitcast_i32_to_f32 0x7fc00000
    cast x
```

## unreachable の実行はトラップを生じる

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#indent 4
#no_prelude

fn main %fn void i32 \void:
    #intrinsic "unreachable" <> ()
```
