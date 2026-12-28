# 連続する添字の分割と逐次処理

## 余りの配分と空の入力

10 件を 3 区間に分けると、各区間の長さは順に 4、3、3 となる。並列度が件数を超えるときは、各区間に 1 件を割り当てる。空の入力には区間がなく、最初と最後の境界が 0 で一致する。

neplg2:test
ret: 3
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/partition" as partition
#import "core/option" as *
#import "core/math/i32/compare" as *
#import "core/test" as *

fn main %fn void i32 \void:
    assert eq 3 unwrap partition::count 10 3
    assert eq 0 unwrap partition::boundary 10 3 0
    assert eq 4 unwrap partition::boundary 10 3 1
    assert eq 7 unwrap partition::boundary 10 3 2
    assert eq 10 unwrap partition::boundary 10 3 3
    assert eq 0 unwrap partition::count 0 1
    assert eq 0 unwrap partition::boundary 0 1 0
    assert eq 2 unwrap partition::boundary 3 8 2
    unwrap partition::count 3 8
```

## 無効な件数、並列度、境界番号

負の件数と 1 未満の並列度は受理しない。境界番号の上限は実際の分割数に等しい。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/partition" as partition
#import "core/option" as *
#import "core/test" as *

fn main %fn void i32 \void:
    assert is_none partition::count -1 1
    assert is_none partition::count 1 -2147483648
    assert is_none partition::count 0 0
    assert is_none partition::boundary -2147483648 1 0
    assert is_none partition::boundary 1 0 0
    assert is_none partition::boundary 0 3 1
    assert is_none partition::boundary 7 2 -1
    assert is_none partition::boundary 3 8 4
    assert is_none partition::boundary 10 3 2147483647
    1
```

## 全区間の被覆と長さの差

件数 0 から 16、並列度 1 から 12 の全組み合わせについて、境界が 0 から件数まで単調に増加することを確かめる。各区間は空でなく、長さは前の区間以下で、最初の区間との差が 1 以下である。

neplg2:test
ret: 204
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/partition" as partition
#import "core/option" as *
#import "core/math/i32" as *
#import "core/test" as *

fn verify %fn i32 fn i32 unit \total\parallelism:
    let parts unwrap partition::count total parallelism
    assert eq parts min total parallelism
    let mut start unwrap partition::boundary total parallelism 0
    assert eq 0 start
    let mut widest 0
    let mut previous total
    let mut index 0
    while lt index parts:
        do:
            let end unwrap partition::boundary total parallelism add index 1
            let width sub end start
            assert gt width 0
            assert le width previous
            set widest max widest width
            assert le sub widest width 1
            set previous width
            set start end
            set index add index 1
    assert eq start total

fn main %fn void i32 \void:
    let mut cases 0
    let mut total 0
    while le total 16:
        do:
            let mut parallelism 1
            while le parallelism 12:
                do:
                    verify total parallelism
                    set cases add cases 1
                    set parallelism add parallelism 1
            set total add total 1
    cases
```

## 32 ビット符号付き整数の上限

最大件数の分割で、中間の境界と最後の境界を求める。末尾の 2 件だけを処理すると、最後に訪れる添字は最大値より 1 小さい。

neplg2:test
ret: 2147483646
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/partition" as partition
#import "core/option" as *
#import "core/result" as *
#import "core/math/i32/compare" as *
#import "core/test" as *

fn last %fn i32 fn i32 i32 \_\index:
    index

fn main %fn void i32 \void:
    let limit 2147483647
    assert eq limit unwrap partition::count limit limit
    assert eq limit unwrap partition::boundary limit 1 1
    assert eq 1073741824 unwrap partition::boundary limit 2 1
    assert eq 1431655765 unwrap partition::boundary limit 3 2
    assert eq 2147483646 unwrap partition::boundary limit limit 2147483646
    assert eq limit unwrap partition::boundary limit limit limit
    unwrap_ok partition::fold 2147483645 limit 0 @last
```

## 順序に依存する状態の引き継ぎ

各添字に 1 を足して十進表記の末尾に付け加える。第 2 区間の初期値には第 1 区間の結果が必要である。二つの区間を順番に処理し、全範囲を一度に処理した結果と照合する。

neplg2:test
ret: 123456
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/partition" as partition
#import "core/option" as *
#import "core/result" as *
#import "core/math/i32" as *
#import "core/test" as *

fn append %fn i32 fn i32 i32 \digits\index:
    add mul digits 10 add index 1

fn main %fn void i32 \void:
    let whole unwrap_ok partition::fold 0 6 0 @append
    let middle unwrap partition::boundary 6 2 1
    let first unwrap_ok partition::fold 0 middle 0 @append
    let second unwrap_ok partition::fold middle 6 first @append
    assert eq whole second
    second
```

## 空の範囲と不正な範囲での初期値の回収

状態に `i64` を用いる。空の範囲は成功し、不正な範囲は失敗する。いずれの場合も関数値を呼び出さず初期値を返す。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/task/partition" as partition
#import "core/result" as *
#import "core/math/i32/compare" as *
#import "core/math/i64/arith" as *
#import "core/math/convert/width" as *
#import "core/test" as *

fn advance %fn i64 fn i32 i64 \state\_:
    add state extend_s 1

fn main %fn void i32 \void:
    let seed extend_s 40
    assert eq 40 wrap unwrap_ok partition::fold 0 0 seed @advance
    assert eq 40 wrap unwrap_ok partition::fold 2147483647 2147483647 seed @advance
    assert eq 40 wrap unwrap_err partition::fold -1 0 seed @advance
    assert eq 40 wrap unwrap_err partition::fold 4 3 seed @advance
    wrap unwrap_ok partition::fold 4 6 seed @advance
```
