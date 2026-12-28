# 整列済みの列の探索と重複除去

## 文字列の比較順と二分探索の境界

短い接頭辞と UTF-8 の複数バイトの文字を含む辞書順の列を用いる。列の前後と途中に存在しない値、同順位の区間、探索後の所有権の移送を確認する。

neplg2:test
case: kpsearch_string_bounds
ret: 4
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "kp/kpsearch" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let words %Vec str:
        unwrap_ok with_capacity 6
        |> push "a" |> unwrap_ok
        |> push "aa" |> unwrap_ok
        |> push "aa" |> unwrap_ok
        |> push "あ" |> unwrap_ok
        |> push "あ" |> unwrap_ok
        |> push "い" |> unwrap_ok
    assert_eq 0 lower_bound &words ""
    assert_eq 0 upper_bound &words ""
    assert not contains_sorted &words ""
    assert_eq 1 lower_bound &words "aa"
    assert_eq 3 upper_bound &words "aa"
    assert_eq 3 lower_bound &words "z"
    assert_eq 0 count_equal_range &words "z"
    assert not contains_sorted &words "z"
    assert contains_sorted &words "あ"
    assert contains &words "い"
    assert_eq 2 count_equal_range &words "あ"
    assert_eq 6 upper_bound &words "い"
    assert_eq 6 lower_bound &words "う"
    assert not contains_sorted &words "う"
    assert_eq 6 len &words
    let unique words |> unique_sorted
    assert_eq "a" unwrap get &unique 0
    assert_eq "aa" unwrap get &unique 1
    assert_eq "あ" unwrap get &unique 2
    assert_eq "い" unwrap get &unique 3
    assert is_none get &unique 4
    let n len &unique
    free unique
    n
```

## 要素数と重複除去後の有効長

`backing_len` で検査時に限って物理長を確認する。列の長さの取得に要素の型制約は不要であり、複製と解放には `Copy` だけを要求する。

neplg2:test
case: kpsearch_compacted_storage
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "kp/kpsearch" as * with tests
#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "core/traits/copy" as *

fn valid_count <.T> %fn &UniqueSortedVec .T i32 \items:
    len items

fn first_and_release <.T: Copy> %impure fn UniqueSortedVec .T Option .T \items:
    let first get &items 0
    free items
    first

fn main %impure fn void i32 \void:
    let empty %Vec i32 unwrap_ok new
    assert_eq 0 lower_bound &empty 0
    assert_eq 0 upper_bound &empty 0
    assert not contains_sorted &empty 0
    assert_eq 0 count_equal_range &empty 0
    let none_left unique_sorted empty
    assert_eq 0 valid_count &none_left
    assert_eq 0 backing_len &none_left
    assert is_none first_and_release none_left
    let data unwrap_ok filled 4 -7
    assert_eq 4 count_equal_range &data -7
    let compact unique_sorted data
    let n valid_count &compact
    assert_eq 4 backing_len &compact
    assert is_none get &compact -1
    assert is_none get &compact 1
    assert is_none get &compact 3
    assert is_none get &compact 4
    assert_eq -7 unwrap first_and_release compact
    n
```

## 移動済みの入力の再利用

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "kp/kpsearch" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let data unwrap_ok filled 2 5
    let compact unique_sorted data
    free data
    free compact
    0
```

## 重複除去後の二重解放

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "kp/kpsearch" as *
#import "alloc/collections/vec" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let compact unique_sorted unwrap_ok filled 1 5
    free compact
    free compact
    0
```
