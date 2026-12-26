# 隣接する空きブロックの結合

## adjacent_blocks_merge_from_next

後続のブロックを先に解放すると、先頭のブロックを解放した時点で両者が結合する。

neplg2:test
ret: 1
```neplg2
#target core
#entry main
#import "core/mem/allocator" as allocator with tests

fn main %impure fn void i32 \void:
    if allocator::coalesces_adjacent_blocks true 1 0
```

## adjacent_blocks_merge_from_prev

先頭のブロックを先に解放すると、後続のブロックを解放した時点で両者が結合する。

neplg2:test
ret: 1
```neplg2
#target core
#entry main
#import "core/mem/allocator" as allocator with tests

fn main %impure fn void i32 \void:
    if allocator::coalesces_adjacent_blocks false 1 0
```

## fragmentation_pattern_avoids_growth

ページの末尾まで確保した後、隣接する二つのブロックを解放する。再確保時のアドレスが先頭のブロックに一致し、ページ数が増加しないことを確認する。

neplg2:test
ret: 1
```neplg2
#target core
#entry main
#import "core/mem/allocator" as allocator with tests

fn main %impure fn void i32 \void:
    if allocator::reuses_last_blocks 1 0
```

## preserves_block_tail

40 バイトのブロックを 32 バイトの要求に使用する。残り 8 バイトは単独の空きブロックを構成できない。解放後に 40 バイトの全域を再利用する。

neplg2:test
ret: 1
```neplg2
#target core
#entry main
#import "core/mem/allocator" as allocator with tests

fn main %impure fn void i32 \void:
    if allocator::preserves_block_tail 1 0
```

## coalesces_both_neighbors

両端のブロックを解放した後に中央のブロックを解放し、三つのブロックを結合して再利用する。

neplg2:test
ret: 1
```neplg2
#target core
#entry main
#import "core/mem/allocator" as allocator with tests

fn main %impure fn void i32 \void:
    if allocator::coalesces_both_neighbors 1 0
```
