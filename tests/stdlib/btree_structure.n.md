# B 木の構造と順序付きコレクションの契約

## 分割、再平衡化、節点の再利用

最小次数 4、根から葉までの辺数を h とする。根が空の場合を除き、最小要素数は 2 × 4^h − 1 である。
各節点の使用数、子が担当するキーの区間、葉の深さ、親との接続、要素番号と位置の一対一対応を調べる。
未使用領域より手前の節点は、根から到達できる集合か空き列のいずれか一方に属する。

先に 0、1、2、4、5、6、7、3 の順に挿入する。根の 4 を削除すると、その直前のキー 3 は要素配列の末尾から根へ移る。
続いて 3 を削除し、併合と根の縮退で空いた 2 節点を容量 8 から 16 への拡張後に再利用する。
再分割後に左端と右端を順に削除し、左右それぞれの兄弟からキーを移した後の根と逆索引を確認する。

160 個を昇順に挿入し、73 刻みで全キーを一度ずつ削除する。逆順の挿入と初期化後の再利用も検査する。

探索では、各段の対象節点にある最大 7 個のキーだけを参照できる配列を用意する。
経路外の欄を参照すると `Unordered` が返る。挿入と削除では、更新前後で逆索引の位置が変化した要素番号を数える。
挿入では各段の分割前の節点にあった 7 個、削除では各段の対象節点と両隣の兄弟の最大 21 個に、
末尾の要素の移動 1 個を加えた値を上限とする。この個数は異なる位置に移った要素を表し、同じ欄への書き込み回数を含まない。

neplg2:test
ret: 61
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/collections/vec" as vec
#import "alloc/collections/vec" as { Vec }
#import "alloc/collections/btree/index" as tree
#import "alloc/collections/btree/search" as { InsertionPoint }
#import "alloc/collections/btree/probe" as probe
#import "alloc/collections/btree/insert" as insertion
#import "alloc/collections/btree/remove" as removal
#import "alloc/collections/btree/slots" as slots

fn mark %impure fn &Vec i32 impure fn &Vec bool impure fn i32 unit \table\seen\node:
    assert ge node 3
    assert lt node tree::read table 2
    assert_eq node tree::node_of node
    let number div_s sub node 3 17
    assert not unwrap vec::get seen number
    vec::replace seen number true

fn visit %impure fn &Vec i32 impure fn &Vec Option i32 impure fn &Vec bool impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \table\keys\seen\size\node\depth\lo\hi:
    mark table seen node
    let used tree::count table node
    assert le used 7
    if eq node tree::root table:
        then:
            assert_eq 0 tree::parent table node
            assert ge used if eq size 0 then 0 else 1
        else assert ge used 3
    assert eq eq depth 0 tree::leaf table node
    let mut sum0 used
    let mut lower lo
    let mut i 0
    while le i used:
        do:
            let upper:
                if lt i used:
                    then:
                        let id tree::entry table node i
                        assert ge id 0
                        assert lt id size
                        assert_eq tree::key_cell node i tree::location table id
                        let saved unwrap slots::get keys id
                        assert lt lower saved
                        assert lt saved hi
                        saved
                    else hi
            if gt depth 0:
                then:
                    let branch tree::child table node i
                    assert_eq node tree::parent table branch
                    let subtotal visit table keys seen size branch sub depth 1 lower upper
                    set sum0 add sum0 subtotal
                else unit
            set lower upper
            set i add i 1
    sum0

fn audit %impure fn &Vec i32 impure fn &Vec Option i32 impure fn i32 i32 \table\keys\size:
    let capacity vec::len keys
    let limit tree::read table 2
    assert le limit sub vec::len table capacity
    assert_eq 0 rem_s sub limit 3 17
    let reserved div_s sub limit 3 17
    let seen %Vec bool unwrap_ok vec::filled reserved false
    let mut cursor tree::root table
    let mut depth 0
    let mut minimum 1
    while not tree::leaf table cursor:
        do:
            set depth add depth 1
            set minimum sub mul 4 add minimum 1 1
            assert ge size minimum
            set cursor tree::child table cursor 0
    assert_eq size visit table keys &seen size tree::root table depth -1 10000
    set cursor tree::read table 1
    while ne cursor 0:
        do:
            mark table &seen cursor
            set cursor tree::read table cursor
    let mut i 0
    while lt i reserved:
        do:
            assert unwrap vec::get &seen i
            set i add i 1
    vec::free seen
    depth

fn inspect_path %impure fn &Vec i32 impure fn &Vec Option i32 impure fn i32 impure fn i32 unit \table\keys\depth\query:
    let visible %Vec Option i32 unwrap_ok vec::filled vec::len keys none
    let mut node tree::root table
    let mut count 0
    let mut answer -1
    let mut hole -1
    while gt node 0:
        do:
            let used tree::count table node
            let mut pos 0
            let mut i 0
            while lt i used:
                do:
                    let id tree::entry table node i
                    let saved unwrap slots::get keys id
                    vec::replace &visible id some saved
                    if lt saved query then set pos add pos 1 else unit
                    if eq saved query then set answer id else unit
                    set i add i 1
            set count add count used
            if ge answer 0:
                then set node 0
                else:
                    if tree::leaf table node:
                        then:
                            set hole tree::key_cell node pos
                            set node 0
                        else set node tree::child table node pos
    assert le count mul 7 add depth 1
    match probe::locate table &visible query:
        InsertionPoint::Existing id:
            assert_eq answer id
        InsertionPoint::Vacant pos:
            assert_eq hole pos
        InsertionPoint::Unordered: assert false
    vec::free visible

fn moved %fn &Vec i32 fn &Vec i32 fn i32 i32 \before\after\remaining:
    let mut total 0
    let mut id 0
    while lt id remaining:
        do:
            if ne tree::location before id tree::location after id:
                then set total add total 1
                else unit
            set id add id 1
    total

fn append %impure fn &Vec i32 impure fn &Vec Option i32 impure fn i32 impure fn i32 unit \table\keys\key\id:
    match probe::locate table keys key:
        InsertionPoint::Vacant hole:
            insertion::attach table hole id
            vec::replace keys id some key
        _: assert false

fn erase %impure fn &Vec i32 impure fn &Vec Option i32 impure fn i32 impure fn i32 unit \table\keys\key\last:
    match probe::locate table keys key:
        InsertionPoint::Existing id:
            assert_eq key unwrap slots::get keys id
            removal::detach table id last
            if ne id last then vec::replace keys id slots::get keys last else unit
            vec::replace keys last none
        _: assert false

fn verify_reuse %impure fn void unit \void:
    let original unwrap_ok tree::allocate 8
    let source %Vec Option i32 unwrap_ok vec::filled 8 none
    let mut i 0
    while lt i 7:
        do:
            let key if lt i 3 then i else add i 1
            append &original &source key i
            set i add i 1
    append &original &source 3 7
    assert_eq 1 audit &original &source 8
    assert_eq 4 unwrap slots::get &source tree::entry &original tree::root &original 0
    erase &original &source 4 7
    assert_eq 1 audit &original &source 7
    assert_eq 3 unwrap slots::get &source tree::entry &original tree::root &original 0
    erase &original &source 3 6
    assert_eq 0 audit &original &source 6
    let spare tree::read &original 1
    let limit tree::read &original 2
    assert gt spare 0
    assert gt tree::read &original spare 0

    let table unwrap_ok tree::allocate 16
    let keys %Vec Option i32 unwrap_ok vec::filled 16 none
    slots::copy_live_slots &source &keys 6
    tree::transfer &original &table 6
    vec::free source
    vec::free original
    assert_eq 0 audit &table &keys 6
    assert_eq spare tree::read &table 1
    assert_eq limit tree::read &table 2
    append &table &keys 3 6
    append &table &keys 4 7
    assert_eq 1 audit &table &keys 8
    assert_eq 0 tree::read &table 1
    assert_eq limit tree::read &table 2

    erase &table &keys 0 7
    assert_eq 1 audit &table &keys 7
    assert_eq 4 unwrap slots::get &keys tree::entry &table tree::root &table 0
    append &table &keys 0 7
    erase &table &keys 7 7
    assert_eq 1 audit &table &keys 7
    assert_eq 3 unwrap slots::get &keys tree::entry &table tree::root &table 0
    append &table &keys 7 7
    assert_eq 1 audit &table &keys 8
    set i 0
    while lt i 8:
        do:
            match probe::locate &table &keys i:
                InsertionPoint::Existing id: assert_eq i unwrap slots::get &keys id
                _: assert false
            set i add i 1
    vec::free keys
    vec::free table

fn main %impure fn void i32 \void:
    verify_reuse
    let table unwrap_ok tree::allocate 160
    let keys %Vec Option i32 unwrap_ok vec::filled 160 none
    let snapshot unwrap_ok tree::allocate 160
    let mut height 0
    assert_eq 0 audit &table &keys 0
    let mut i 0
    while lt i 160:
        do:
            let sample eq rem_s i 16 7
            if sample:
                then:
                    set height audit &table &keys i
                    tree::transfer &table &snapshot i
                else unit
            append &table &keys i i
            if sample:
                then:
                    assert le moved &snapshot &table i mul 7 add height 1
                    assert ge audit &table &keys add i 1 0
                else unit
            set i add i 1
    assert_eq 3 audit &table &keys 160
    inspect_path &table &keys 3 -1
    inspect_path &table &keys 3 0
    inspect_path &table &keys 3 77
    inspect_path &table &keys 3 159
    inspect_path &table &keys 3 160
    set i 0
    while lt i 160:
        do:
            let key rem_s mul i 73 160
            let sample or eq rem_s i 16 7 gt i 151
            if sample:
                then:
                    set height audit &table &keys sub 160 i
                    tree::transfer &table &snapshot sub 160 i
                else unit
            erase &table &keys key sub 159 i
            if sample:
                then:
                    assert le moved &snapshot &table sub 159 i add 1 mul 21 add height 1
                    assert ge audit &table &keys sub 159 i 0
                else unit
            set i add i 1
    assert_eq 0 audit &table &keys 0
    set i 0
    while lt i 160:
        do:
            append &table &keys sub 159 i i
            set i add i 1
    assert ge audit &table &keys 160 2
    tree::reset &table
    assert_eq 0 audit &table &keys 0
    append &table &keys 9 0
    assert_eq 0 audit &table &keys 1
    vec::free snapshot
    vec::free keys
    vec::free table
    61
```

## 公開 API による辞書と集合の照合

80 と互いに素な 37、23 を用いて挿入順と削除順を変える。整列配列と B 木を同じ入力で操作し、
容量の倍増、既存のキーの更新、存在しないキーの削除、全消去後の再挿入を検査する。

neplg2:test
ret: 62
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/collections/btreemap" as dict
#import "alloc/collections/btreemap" as { BTreeMap }
#import "alloc/collections/btreeset" as group
#import "alloc/collections/btreeset" as { BTreeSet }
#import "alloc/collections/sorted_array_map" as flat
#import "alloc/collections/sorted_array_map" as { SortedArrayMap }
#import "alloc/collections/sorted_array_set" as members
#import "alloc/collections/sorted_array_set" as { SortedArraySet }

fn main %impure fn void i32 \void:
    let mut items %BTreeMap i32 i32 unwrap_ok dict::new
    let mut keys %BTreeSet i32 unwrap_ok group::new
    let mut rows %SortedArrayMap i32 i32 unwrap_ok flat::new
    let mut values %SortedArraySet i32 unwrap_ok members::new
    let mut i 0
    while lt i 80:
        do:
            let k rem_s mul i 37 80
            set items unwrap_ok dict::insert items k i
            set keys unwrap_ok group::insert keys k
            set rows unwrap_ok flat::insert rows k i
            set values unwrap_ok members::insert values k
            set i add i 1
    set i 0
    while lt i 80:
        do:
            let k rem_s mul i 37 80
            assert_eq i unwrap dict::get &items k
            assert_eq i unwrap flat::get &rows k
            assert group::contains &keys k
            assert members::contains &values k
            set items unwrap_ok dict::insert items k mul k 3
            set keys unwrap_ok group::insert keys k
            set rows unwrap_ok flat::insert rows k mul k 3
            set values unwrap_ok members::insert values k
            set i add i 1
    assert_eq 80 dict::len &items
    assert_eq 80 group::len &keys
    set i 0
    while lt i 80:
        do:
            let k rem_s mul i 23 80
            assert_eq mul k 3 unwrap dict::get &items k
            assert_eq mul k 3 unwrap flat::get &rows k
            assert group::contains &keys k
            assert members::contains &values k
            set items dict::remove items k
            set keys group::remove keys k
            set rows flat::remove rows k
            set values members::remove values k
            assert is_none dict::get &items k
            assert is_none flat::get &rows k
            assert not group::contains &keys k
            assert not members::contains &values k
            set items dict::remove items k
            set keys group::remove keys k
            assert_eq sub 79 i dict::len &items
            assert_eq flat::len &rows dict::len &items
            assert_eq members::len &values group::len &keys
            set i add i 1
    flat::free rows
    members::free values
    while gt i 0:
        do:
            set i sub i 1
            set items unwrap_ok dict::insert items i i
            set keys unwrap_ok group::insert keys i
    set items dict::clear items
    set keys group::clear keys
    assert_eq 0 dict::len &items
    assert_eq 0 group::len &keys
    assert not dict::contains &items 2
    assert not group::contains &keys 2
    set items unwrap_ok dict::insert items 9 91
    set keys unwrap_ok group::insert keys 9
    assert_eq 91 unwrap dict::get &items 9
    assert group::contains &keys 9
    dict::free items
    group::free keys
    62
```

## 索引の語数と容量の上限

索引の語数は 20 + c + 17 × floor(c / 3) である。確保可能なバイト数の整数上限 2,147,483,632 に対し、
容量 c が 80,530,634 の場合に上限内、80,530,635 の場合に上限超過となる。
最大容量では整数演算だけを検査し、上限を超える入力では確保を開始せずに診断を返す。

neplg2:test
ret: 63
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "alloc/diag/error" as *
#import "alloc/collections/vec" as vec
#import "alloc/collections/btree/index" as tree

fn rejects %impure fn i32 unit \capacity:
    assert not tree::fits capacity
    match tree::allocate capacity:
        Result::Err d:
            match diag_std_error_kind &d:
                Option::Some kind:
                    match kind:
                        StdErrorKind::CapacityExceeded: unit
                        _: assert false
                Option::None: assert false
        Result::Ok table:
            vec::free table
            assert false

fn main %impure fn void i32 \void:
    rejects -1
    assert tree::fits 0
    assert tree::fits 80530634
    rejects 80530635
    rejects 2147483647
    let mut capacity 0
    while lt capacity 17:
        do:
            let table unwrap_ok tree::allocate capacity
            let expected add add capacity 20 mul 17 div_s capacity 3
            assert_eq expected vec::len &table
            assert_eq 0 tree::count &table tree::root &table
            vec::free table
            set capacity add capacity 1
    63
```

## 同名の API と独自の順序

4 型のモジュールを同時に読み込み、期待型と第 1 引数の型で同名の関数を選択する。
同一のグループ内では順位の降順で比較し、タグの違いを無視する。別のグループのキーとは比較できない。
容量 32 に達した後、同順位の挿入で要素数が変わらないこと、比較不能の診断から回収した全要素が元の値を保つことを確認する。

neplg2:test
ret: 64
```neplg2
#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "core/traits/copy" as *
#import "core/traits/ord" as ord
#import "alloc/diag/error" as *
#import "alloc/collections/btreemap" as *
#import "alloc/collections/btreeset" as *
#import "alloc/collections/sorted_array_map" as *
#import "alloc/collections/sorted_array_set" as *

struct Key:
    group %i32
    rank %i32
    tag %i32

impl Clone for Key:
    fn clone %fn &Key Key \k:
        *k

impl Copy for Key:
    fn copy_mark %fn Key Key \k:
        k

impl Ord for Key:
    fn lt %fn Key fn Key bool \a\b:
        and eq field::get a "group" field::get b "group" gt field::get a "rank" field::get b "rank"
    fn le %fn Key fn Key bool \a\b:
        and eq field::get a "group" field::get b "group" ge field::get a "rank" field::get b "rank"

fn invalid %fn Diag unit \error:
    match diag_std_error_kind &error:
        Option::Some kind:
            match kind:
                StdErrorKind::InvalidOperation: unit
                _: assert false
        Option::None: assert false

fn main %impure fn void i32 \void:
    let mut items %BTreeMap Key i32 unwrap_ok new
    let mut keys %BTreeSet Key unwrap_ok new
    let mut rows %SortedArrayMap Key i32 unwrap_ok new
    let mut values %SortedArraySet Key unwrap_ok new
    let mut i 0
    while lt i 32:
        do:
            let key Key 1 i 0
            set items unwrap_ok insert items key i
            set keys unwrap_ok insert keys key
            set rows unwrap_ok insert rows key i
            set values unwrap_ok insert values key
            set i add i 1
    let equal_rank Key 1 15 1
    set items unwrap_ok insert items equal_rank 90
    set keys unwrap_ok insert keys equal_rank
    set rows unwrap_ok insert rows equal_rank 90
    set values unwrap_ok insert values equal_rank
    let foreign Key 2 15 1
    let bad_items unwrap_err insert items foreign 88
    let bad_keys unwrap_err insert keys foreign
    let bad_rows unwrap_err insert rows foreign 88
    let bad_values unwrap_err insert values foreign
    invalid diagnostic &bad_items
    invalid diagnostic &bad_keys
    invalid diagnostic &bad_rows
    invalid diagnostic &bad_values
    let m into_owner bad_items
    let s into_owner bad_keys
    let a into_owner bad_rows
    let b into_owner bad_values
    assert_eq 32 len &m
    assert_eq 32 len &s
    assert_eq 32 len &a
    assert_eq 32 len &b
    assert not contains &m foreign
    assert not contains &s foreign
    assert not contains &a foreign
    assert not contains &b foreign
    while gt i 0:
        do:
            set i sub i 1
            let key Key 1 i 0
            let expected if eq i 15 then 90 else i
            assert_eq expected unwrap get &m key
            assert_eq expected unwrap get &a key
            assert contains &s key
            assert contains &b key
    free m
    free s
    free a
    free b
    64
```
