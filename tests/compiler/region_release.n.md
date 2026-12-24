# 領域の解放と借用の有効期間

## deallocate_after_last_read

最後の読み出しが終われば、参照を宣言したブロック内でも領域を解放できる。

neplg2:test
ret: 4
```neplg2
#entry main
#target std
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let region %RegionToken i32 unwrap_ok alloc_region 1
    let view &region
    let bytes region_size view
    let _ unwrap_ok dealloc_region region
    bytes
```

## deallocate_before_last_read

解放後にも参照を使うため、所有者を解放関数へ渡す操作を拒否する。

neplg2:test[compile_fail]
diag_code: resource.borrow.move_from_shared
```neplg2
#entry main
#target std
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let region %RegionToken i32 unwrap_ok alloc_region 1
    let view &region
    let _ unwrap_ok dealloc_region region
    region_size view
```

## deallocate_token_twice

解放関数は領域の所有者を消費する。戻り値を破棄しても、同じ所有者を再利用できない。

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target std
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let region %RegionToken i32 unwrap_ok alloc_region 1
    let _ unwrap_ok dealloc_region region
    let _ unwrap_ok dealloc_region region
    0
```
