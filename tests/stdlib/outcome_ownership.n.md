# 処理結果と診断列の解放義務

## 成功値が所有する領域の回収

診断を付加した後も、成功値は確保時と同じ領域を所有する。`Result` への変換で診断列を解放し、取り出した成功値を使って領域を解放する。

neplg2:test
case: outcome_region_recovery
ret: 16
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 16
    let source %Result RegionToken u8 str Result::Ok region
    let owner %Outcome RegionToken u8 str convert source
    let tagged with_diags owner diags_one diag_warn "check"
    assert is_ok &tagged
    let recovered %Result RegionToken u8 str convert tagged
    let token unwrap_ok recovered
    let size region_size &token
    unwrap_ok dealloc_region token
    size
```

## 診断列の解放後に残る領域

診断列を解放しても、`Result` から取り出した `RegionToken` には領域を解放する義務が残る。

neplg2:test[compile_fail]
diag_code: resource.owner.leak
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 16
    let source %Result RegionToken u8 str Result::Ok region
    let owner %Outcome RegionToken u8 str convert source
    let tagged with_diags owner diags_one diag_warn "check"
    let recovered %Result RegionToken u8 str convert tagged
    let token unwrap_ok recovered
    region_size &token
```

## 借用による成否の判定後の解放漏れ

参照による成否の判定では領域の所有権を移さない。`Outcome` を消費せずに関数から復帰すると解放漏れとなる。

neplg2:test[compile_fail]
diag_code: resource.owner.leak
```neplg2
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 16
    let source %Result RegionToken u8 str Result::Ok region
    let owner %Outcome RegionToken u8 str convert source
    let tagged with_diags owner diags_one diag_warn "check"
    if is_ok &tagged 1 0
```
