# 整列済み配列への挿入と探索

要素を降順で挿入し、32 件と 128 件で要素数を確認する。128 件の構築後に検索を行う例では、取得した値またはキーの有無を検査する。各例の実行時間には構築と解放の両方を含む。

## sorted_array_map_insert_32

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/sorted_array_map" as sorted_array_map
#import "alloc/collections/sorted_array_map" as { SortedArrayMap }
#import "alloc/diag/error" as *
#import "core/result" as *
#import "core/math" as *

fn build_desc_map %impure fn i32 SortedArrayMap i32 i32 \n:
    let mut m %SortedArrayMap i32 i32 unwrap_ok sorted_array_map::new;
    let mut i %i32 n;
    while gt i 0:
        do:
            let k %i32 sub i 1;
            set m unwrap_ok sorted_array_map::insert m k mul k 10;
            set i sub i 1;
    m

fn main %impure fn void i32 \void:
    let m %SortedArrayMap i32 i32 build_desc_map 32;
    let ok %bool eq sorted_array_map::len &m 32;
    sorted_array_map::free m;
    if ok 0 1
```

## sorted_array_map_insert_128

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/sorted_array_map" as sorted_array_map
#import "alloc/collections/sorted_array_map" as { SortedArrayMap }
#import "alloc/diag/error" as *
#import "core/result" as *
#import "core/math" as *

fn build_desc_map %impure fn i32 SortedArrayMap i32 i32 \n:
    let mut m %SortedArrayMap i32 i32 unwrap_ok sorted_array_map::new;
    let mut i %i32 n;
    while gt i 0:
        do:
            let k %i32 sub i 1;
            set m unwrap_ok sorted_array_map::insert m k mul k 10;
            set i sub i 1;
    m

fn main %impure fn void i32 \void:
    let m %SortedArrayMap i32 i32 build_desc_map 128;
    let ok %bool eq sorted_array_map::len &m 128;
    sorted_array_map::free m;
    if ok 0 1
```

## sorted_array_map_lookup_after_128

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/sorted_array_map" as sorted_array_map
#import "alloc/collections/sorted_array_map" as { SortedArrayMap }
#import "alloc/diag/error" as *
#import "core/option" as *
#import "core/result" as *
#import "core/math" as *

fn build_desc_map %impure fn i32 SortedArrayMap i32 i32 \n:
    let mut m %SortedArrayMap i32 i32 unwrap_ok sorted_array_map::new;
    let mut i %i32 n;
    while gt i 0:
        do:
            let k %i32 sub i 1;
            set m unwrap_ok sorted_array_map::insert m k mul k 10;
            set i sub i 1;
    m

fn main %impure fn void i32 \void:
    let m %SortedArrayMap i32 i32 build_desc_map 128;
    let value %Option i32 sorted_array_map::get &m 64;
    sorted_array_map::free m;
    match value:
        Option::Some v:
            if eq v 640 0 1
        Option::None:
            1
```

## sorted_array_set_insert_32

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/sorted_array_set" as sorted_array_set
#import "alloc/collections/sorted_array_set" as { SortedArraySet }
#import "alloc/diag/error" as *
#import "core/result" as *
#import "core/math" as *

fn build_desc_set %impure fn i32 SortedArraySet i32 \n:
    let mut s %SortedArraySet i32 unwrap_ok sorted_array_set::new;
    let mut i %i32 n;
    while gt i 0:
        do:
            let k %i32 sub i 1;
            set s unwrap_ok sorted_array_set::insert s k;
            set i sub i 1;
    s

fn main %impure fn void i32 \void:
    let s %SortedArraySet i32 build_desc_set 32;
    let ok %bool eq sorted_array_set::len &s 32;
    sorted_array_set::free s;
    if ok 0 1
```

## sorted_array_set_insert_128

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/sorted_array_set" as sorted_array_set
#import "alloc/collections/sorted_array_set" as { SortedArraySet }
#import "alloc/diag/error" as *
#import "core/result" as *
#import "core/math" as *

fn build_desc_set %impure fn i32 SortedArraySet i32 \n:
    let mut s %SortedArraySet i32 unwrap_ok sorted_array_set::new;
    let mut i %i32 n;
    while gt i 0:
        do:
            let k %i32 sub i 1;
            set s unwrap_ok sorted_array_set::insert s k;
            set i sub i 1;
    s

fn main %impure fn void i32 \void:
    let s %SortedArraySet i32 build_desc_set 128;
    let ok %bool eq sorted_array_set::len &s 128;
    sorted_array_set::free s;
    if ok 0 1
```

## sorted_array_set_contains_after_128

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target std

#import "alloc/collections/sorted_array_set" as sorted_array_set
#import "alloc/collections/sorted_array_set" as { SortedArraySet }
#import "alloc/diag/error" as *
#import "core/result" as *
#import "core/math" as *

fn build_desc_set %impure fn i32 SortedArraySet i32 \n:
    let mut s %SortedArraySet i32 unwrap_ok sorted_array_set::new;
    let mut i %i32 n;
    while gt i 0:
        do:
            let k %i32 sub i 1;
            set s unwrap_ok sorted_array_set::insert s k;
            set i sub i 1;
    s

fn main %impure fn void i32 \void:
    let s %SortedArraySet i32 build_desc_set 128;
    let ok %bool sorted_array_set::contains &s 64;
    sorted_array_set::free s;
    if ok 0 1
```
