# LLVM の戻り値とプロセス終了コード

`ret` は符号付き 32 ビットの値を照合する。POSIX の終了状態には下位 8 ビットしか含まれないため、同じ終了状態になる異なる戻り値を検査する。

## 下位 8 ビットが 0 の正の値

neplg2:test
ret: 256
```neplg2
#entry main
#target core
#no_prelude
fn main %fn void i32 \void: 256
```

## 符号付き整数の下限

neplg2:test
ret: -2147483648
```neplg2
#entry lower
#target core
#no_prelude
fn lower %fn void i32 \void: -2147483648
```

## 符号付き整数の上限

neplg2:test
ret: 2147483647
```neplg2
#entry main
#target core
#no_prelude
fn main %fn void i32 \void: 2147483647
```

## 負数とプロセスの異常終了を区別する

neplg2:test
ret: -1
```neplg2
#entry main
#target core
#no_prelude
fn main %fn void i32 \void: -1
```
