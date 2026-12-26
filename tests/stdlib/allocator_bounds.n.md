# ヒープ終端とページ数の上限

## allocator_rejects_unrepresentable_end

ヘッダーと整列後のブロック長だけなら表現できる要求でも、ヒープの先頭を加算すると上限を超える。失敗後の小さな要求には通常どおり応答する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#import "core/mem/allocator" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match alloc 2147483632:
        Result::Ok large:
            let _ dealloc large 2147483632
            0
        Result::Err _:
            match alloc 1:
                Result::Err _:
                    0
                Result::Ok small:
                    match dealloc small 1:
                        Result::Ok _:
                            1
                        Result::Err _:
                            0
```

## memory_growth_rejects_oversized_request

ページ数の上限を超えた拡張は失敗し、失敗前のページ数を保持する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#import "core/mem/raw" as memory with tests

fn main %impure fn void i32 \void:
    if memory::oversized_growth_preserves_pages 1 0
```
