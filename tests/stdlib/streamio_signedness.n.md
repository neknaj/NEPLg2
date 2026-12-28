# StreamScanner の符号なし整数と互換 API

## 符号ビットを含む値の読取りと失敗後の位置

先頭に `+` のある最上位ビットのみが立つ値と、すべてのビットが立つ最大値を読み取る。
負号では `read_result` が失敗し、`read` がゼロを返す。いずれの操作も負号を消費しない。

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "core/cast" as *
#import "core/math" as *
#import "core/result" as *
#import "core/test" as *
#import "std/iotarget" as *
#import "std/streamio" as *
#import "std/streamio/scanner/state" as { stream_scanner_load_pos_result }

fn main %impure fn void i32 \void:
    let sc unwrap_ok open ReadStream::Text "+2147483648 +9223372036854775808 4294967295 18446744073709551615 -7"
    let high32 %u32 unwrap_ok read_result &sc
    let high64 %u64 unwrap_ok read_result &sc
    let max32 %u32 read &sc
    let max64 %u64 read &sc
    assert_eq %u32 cast -2147483648 high32
    let sign %i64 shl %i64 cast 1 %i64 cast 63
    assert_eq %u64 cast sign high64
    assert_eq %u32 cast -1 max32
    assert_eq %u64 cast %i64 cast -1 max64
    let rejected %Result u32 StreamScannerError read_result &sc
    assert is_err rejected
    let pos unwrap_ok stream_scanner_load_pos_result &sc
    let zero32 %u32 read &sc
    let zero64 %u64 read &sc
    assert_eq %u32 cast 0 zero32
    assert_eq %u64 cast %i64 cast 0 zero64
    assert_eq pos unwrap_ok stream_scanner_load_pos_result &sc
    let signed %i32 read &sc
    assert_eq -7 signed
    close sc
    0
```

## 互換関数の型とビット列

既存の 4 関数を `impure` の関数値として取得する。
符号付きの入力には互換関数と `cast` をこの順に適用し、逆方向も順序を入れ替えて検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "core/cast" as *
#import "core/math" as *
#import "core/test" as *
#import "core/traits/copy/primitive" as *
#import "std/streamio/convert" as *

fn main %impure fn void i32 \void:
    let encode32 %impure fn i32 u32 @streamio_i32_to_u32_bits
    let decode32 %impure fn u32 i32 @streamio_u32_to_i32_bits
    let encode64 %impure fn i64 u64 @streamio_i64_to_u64_bits
    let decode64 %impure fn u64 i64 @streamio_u64_to_i64_bits
    let high32 %u32 encode32 -2147483648
    assert_eq -2147483648 %i32 cast high32
    let all32 %u32 cast -1
    assert_eq -1 decode32 all32
    let sign %i64 shl %i64 cast 1 %i64 cast 63
    let high64 %u64 encode64 sign
    assert_eq sign %i64 cast high64
    let all64 %u64 cast %i64 cast -1
    assert_eq %i64 cast -1 decode64 all64
    0
```

## pure 関数からの互換関数の呼出し

既存の関数型は `impure` を含む。pure 関数からの直接呼出しには effect の診断を求める。

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target std
#no_prelude
#import "core/cast/signedness" as *
#import "std/streamio/convert" as *

fn main %fn void i32 \void:
    let bits %u32 streamio_i32_to_u32_bits -1
    cast bits
```
