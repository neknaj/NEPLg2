# 再帰呼び出しが返すフィールドの別名

## recursive_counts_keep_only_value_projections

構造体の二つのカウンタを、各段階で一方だけ更新する。加算に伴うアドレス計算を戻り値のフィールドに含めると、関数の再検査のたびに同じオフセットが増加する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#import "core/math" as *
#import "core/result" as *

struct Counts:
    left %i32
    right %i32

fn bump %fn Counts fn i32 Counts \counts\tag:
    if eq tag 0:
        then Counts (add counts.left 1) counts.right
        else:
            if eq tag 1:
                then Counts counts.left (add counts.right 1)
                else counts

fn visit %fn Counts fn i32 Result Counts i32 \counts\idx:
    if ge idx 3:
        then Result::Ok counts
        else visit (bump counts idx) (add idx 1)

fn main %fn void i32 \void:
    match visit (Counts 10 30) 0:
        Result::Ok totals: add totals.left totals.right
        Result::Err error: error
```
