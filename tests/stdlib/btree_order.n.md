# 整列済み配列による BTreeMap と BTreeSet の探索および挿入

## BTreeMap は f32 の NaN を拒否し、既存のキーを保持する

neplg2:test
ret: 31
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *
#import "alloc/collections/btreemap" as *

fn check_diagnostic %fn Diag unit \d:
    let invalid match diag_std_error_kind &d:
        Option::Some kind:
            match kind:
                StdErrorKind::InvalidOperation: true
                _: false
        Option::None: false
    assert invalid

fn main %impure fn void i32 \void:
    let nan reinterpret_i32_to_f32 0x7fc00000
    let valid reinterpret_i32_to_f32 0x3f800000
    let empty %BTreeMap f32 i32 unwrap_ok new
    let first unwrap_err insert empty nan 13
    check_diagnostic diagnostic &first
    let initial into_owner first
    assert_eq_i32 0 len &initial
    let with_key unwrap_ok insert initial valid 13
    assert not contains &with_key nan
    assert is_none get &with_key nan
    let unchanged remove with_key nan
    assert_eq_i32 1 len &unchanged
    let rejected unwrap_err insert unchanged nan 99
    check_diagnostic diagnostic &rejected
    let recovered into_owner rejected
    assert_eq_i32 1 len &recovered
    assert contains &recovered valid
    assert_eq_i32 13 unwrap get &recovered valid
    free recovered
    31
```

## BTreeSet は f64 の NaN を拒否し、既存のキーを保持する

neplg2:test
ret: 32
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *
#import "alloc/collections/btreeset" as *

fn check_diagnostic %fn Diag unit \d:
    let invalid match diag_std_error_kind &d:
        Option::Some kind:
            match kind:
                StdErrorKind::InvalidOperation: true
                _: false
        Option::None: false
    assert invalid

fn main %impure fn void i32 \void:
    let nan promote_f32_to_f64 reinterpret_i32_to_f32 0x7fc00000
    let valid promote_f32_to_f64 reinterpret_i32_to_f32 0x3f800000
    let empty %BTreeSet f64 unwrap_ok new
    let first unwrap_err insert empty nan
    check_diagnostic diagnostic &first
    let initial into_owner first
    assert_eq_i32 0 len &initial
    let with_key unwrap_ok insert initial valid
    assert not contains &with_key nan
    let unchanged remove with_key nan
    assert_eq_i32 1 len &unchanged
    let rejected unwrap_err insert unchanged nan
    check_diagnostic diagnostic &rejected
    let recovered into_owner rejected
    assert_eq_i32 1 len &recovered
    assert contains &recovered valid
    free recovered
    32
```

## BTreeMap は満杯でも重複キーの処理で再確保しない

neplg2:test
ret: 33
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *
#import "alloc/collections/btreemap" as *

fn main %impure fn void i32 \void:
    let mut data %BTreeMap i32 i32 unwrap_ok new
    let initial *field::get_ref &data "cap"
    assert gt initial 0
    let mut i 0
    while lt i initial:
        do:
            set data unwrap_ok insert data (sub initial i) i
            set i add i 1
    assert_eq_i32 initial len &data
    let updated data |> insert 1 911 |> unwrap_ok
    assert_eq_i32 initial len &updated
    assert_eq_i32 initial *field::get_ref &updated "cap"
    assert_eq_i32 911 unwrap get &updated 1
    let grown updated |> insert 0 300 |> unwrap_ok
    assert_eq_i32 (add initial 1) len &grown
    assert_eq_i32 (mul initial 2) *field::get_ref &grown "cap"
    assert contains &grown 0
    assert contains &grown initial
    assert_eq_i32 911 unwrap get &grown 1
    let removed remove grown 1
    assert not contains &removed 1
    assert contains &removed 0
    assert contains &removed initial
    let cleared clear removed
    assert_eq_i32 0 len &cleared
    free cleared
    33
```

## BTreeSet は満杯でも重複キーの処理で再確保しない

neplg2:test
ret: 34
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *
#import "alloc/collections/btreeset" as *

fn main %impure fn void i32 \void:
    let mut data %BTreeSet i32 unwrap_ok new
    let initial *field::get_ref &data "cap"
    assert gt initial 0
    let mut i 0
    while lt i initial:
        do:
            set data unwrap_ok insert data (sub initial i)
            set i add i 1
    assert_eq_i32 initial len &data
    let updated data |> insert 1 |> unwrap_ok
    assert_eq_i32 initial len &updated
    assert_eq_i32 initial *field::get_ref &updated "cap"
    let grown updated |> insert 0 |> unwrap_ok
    assert_eq_i32 (add initial 1) len &grown
    assert_eq_i32 (mul initial 2) *field::get_ref &grown "cap"
    assert contains &grown 0
    assert contains &grown initial
    let removed remove grown 1
    assert not contains &removed 1
    assert contains &removed 0
    assert contains &removed initial
    let cleared clear removed
    assert_eq_i32 0 len &cleared
    free cleared
    34
```

## 降順の比較と同順位の検出は同じ Ord 実装を用いる

neplg2:test
ret: 35
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *
#import "core/traits/copy" as *
#import "core/traits/ord" as ord
#import "alloc/collections/btreemap" as *
#import "alloc/collections/btreeset" as *
#import "alloc/collections/btreemap/search" as *
#import "alloc/collections/btreeset/search" as *
#import "alloc/collections/btreemap/storage" as *
#import "alloc/collections/btreeset/storage" as *

struct Entry:
    rank %i32
    id %i32

impl Clone for Entry:
    fn clone %fn &Entry Entry \a:
        *a

impl Copy for Entry:
    fn copy_mark %fn Entry Entry \a:
        a

impl Ord for Entry:
    fn lt %fn Entry fn Entry bool \a\b:
        gt (field::get a "rank") (field::get b "rank")
    fn le %fn Entry fn Entry bool \a\b:
        ge (field::get a "rank") (field::get b "rank")

fn main %impure fn void i32 \void:
    let a Entry 3 1
    let b Entry 8 2
    let c Entry 3 42
    let m %BTreeMap Entry i32 unwrap_ok new
    let s %BTreeSet Entry unwrap_ok new
    let items m |> insert a 10 |> unwrap_ok |> insert b 20 |> unwrap_ok |> insert c 30 |> unwrap_ok
    let keys s |> insert b |> unwrap_ok |> insert a |> unwrap_ok |> insert c |> unwrap_ok
    assert_eq_i32 2 len &items
    assert_eq_i32 2 len &keys
    assert_eq_i32 30 unwrap get &items a
    assert_eq_i32 20 unwrap get &items b
    let map_store %BTreeMapStorage Entry i32 unwrap_ok allocate 2
    let set_store %BTreeSetStorage Entry unwrap_ok allocate 2
    store_key &map_store 0 some b
    store_key &map_store 1 some a
    store_key &set_store 0 some b
    store_key &set_store 1 some a
    assert_eq_i32 0 lower_bound &map_store b 0 2
    assert_eq_i32 1 lower_bound &set_store a 0 2
    assert is_at &map_store 2 1 c
    assert is_at &set_store 2 0 b
    free map_store
    free set_store
    let trimmed remove keys c
    assert not contains &trimmed a
    assert contains &trimmed b
    free trimmed
    free items
    35
```

## 容量の倍増と探索区間の中央位置で i32 の境界値を処理する

neplg2:test
ret: 36
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *
#import "alloc/collections/btree/slots" as slots
#import "alloc/collections/btree/search" as *
#import "alloc/collections/vec" as vec

fn rejects %fn i32 bool \cap:
    match slots::next_capacity cap:
        Result::Ok _: false
        Result::Err kind:
            match kind:
                StdErrorKind::CapacityExceeded: true
                _: false

fn main %impure fn void i32 \void:
    assert rejects -1
    assert_eq_i32 1 unwrap_ok slots::next_capacity 0
    assert_eq_i32 2147483646 unwrap_ok slots::next_capacity 1073741823
    assert rejects 1073741824
    assert rejects 2147483647
    let data %Vec Option i32 unwrap_ok vec::filled 2 none
    assert_eq_i32 0 lower_bound &data 10 0 0
    assert_eq_i32 1 lower_bound &data 10 0 2
    // 未使用位置で探索を停止させ、巨大な配列を確保せずに最初の中央位置を確認する。
    assert_eq_i32 2147483646 lower_bound &data 10 2147483645 2147483647
    assert not is_at &data 2 -1 10
    assert not is_at &data 2 2 10
    vec::free data
    36
```

## 自己比較が可能でも、既存のキーと比較不能な値の挿入は拒否する

neplg2:test
ret: 37
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *
#import "core/traits/copy" as *
#import "core/traits/ord" as ord
#import "alloc/collections/btreeset" as *

struct Item:
    group %i32
    rank %i32

impl Clone for Item:
    fn clone %fn &Item Item \a:
        *a

impl Copy for Item:
    fn copy_mark %fn Item Item \a:
        a

impl Ord for Item:
    fn lt %fn Item fn Item bool \a\b:
        and (eq (field::get a "group") (field::get b "group")) (lt (field::get a "rank") (field::get b "rank"))
    fn le %fn Item fn Item bool \a\b:
        and (eq (field::get a "group") (field::get b "group")) (le (field::get a "rank") (field::get b "rank"))

fn main %impure fn void i32 \void:
    let first Item 1 2
    let second Item 2 2
    let empty %BTreeSet Item unwrap_ok new
    let data unwrap_ok insert empty first
    assert ord::le second second
    assert not contains &data second
    let rejected unwrap_err insert data second
    let recovered into_owner rejected
    assert_eq_i32 1 len &recovered
    assert contains &recovered first
    let extended unwrap_ok insert recovered (Item 1 1)
    assert_eq_i32 2 len &extended
    free extended
    37
```
