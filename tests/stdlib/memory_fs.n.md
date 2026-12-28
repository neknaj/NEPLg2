# メモリ上のファイル操作

## ファイルの追加と置換で他のファイルの内容を保持する

テキストとバイナリの選択には戻り値の期待型を使用する。先に読み出したバイト列は、元の FS を解放した後にも参照できる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/result" as *
#import "core/math/i32/compare" as *
#import "core/str" as text
#import "core/test" as *

fn source %impure fn &MemoryFs impure fn str Result str VfsError \fs\name:
    read fs name

fn main %impure fn void i32 \void:
    let fs0 unwrap_ok new MemoryLimits 4 16 16
    let fs1 unwrap_ok write fs0 "first" "A\x00あ"
    let fs2 unwrap_ok write fs1 "empty" ""
    let fs3 unwrap_ok write fs2 "last" "tail"
    let original unwrap_ok %Result ByteBuf VfsError read &fs3 "first"
    assert eq data_len &fs3 9
    let fs4 unwrap_ok write fs3 "./first" "B"
    assert eq data_len &fs4 5
    assert eq len &fs4 3
    assert text::eq unwrap_ok source &fs4 "last" "tail"
    let fs5 unwrap_ok write fs4 "empty" "後"
    let fs6 unwrap_ok remove_file fs5 "last"
    assert eq data_len &fs6 4
    assert text::eq unwrap_ok source &fs6 "empty" "後"
    let loaded %Result str VfsError &fs6 |> read "first"
    assert text::eq unwrap_ok loaded "B"
    let fs7 unwrap_ok write fs6 "first" ""
    let blank unwrap_ok %Result ByteBuf VfsError read &fs7 "first"
    assert eq buf::len &blank 0
    assert unwrap_ok is_file &fs7 "first"
    buf::free blank
    free fs7
    assert buf::eq &original "A\x00あ"
    buf::free original
    0
```

## バイナリと UTF-8 を区別し、入力を借用する

不正な UTF-8 の読み取りに失敗した後も、同じ本文をバイナリで取得できる。出力への追記と区間の書き込みでは別のファイルのバイトを含めない。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "alloc/io/bytebuilder" as builder
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/result" as *
#import "core/math/i32/compare" as *
#import "core/str" as text
#import "core/test" as *

fn main %impure fn void i32 \void:
    let b0 unwrap_ok builder::push builder::byte_builder_empty 0
    let b1 unwrap_ok builder::push b0 255
    let input unwrap_ok builder::finish unwrap_ok builder::push b1 "A"
    let fs0 unwrap_ok new MemoryLimits 4 16 32
    let fs1 unwrap_ok write fs0 "bin" &input
    let fs2 unwrap_ok write_slice fs1 "part" &input 2 3
    let cause unwrap_err %Result str VfsError read &fs2 "bin"
    let invalid match error_kind &cause:
        VfsErrorKind::InvalidUtf8: true
        _: false
    assert invalid
    assert text::eq unwrap_ok %Result str VfsError read &fs2 "part" "A"
    let copy unwrap_ok %Result ByteBuf VfsError read &fs2 "bin"
    assert buf::eq &copy &input
    assert eq buf::byte_at_or &copy 0 -1 0
    assert eq buf::byte_at_or &copy 1 -1 255
    buf::free copy
    let rejected unwrap_err write_slice fs2 "part" &input -1 2
    let fs3 into_owner rejected
    let fs4 into_owner unwrap_err write_slice fs3 "part" &input 1 4
    let fs5 into_owner unwrap_err write_slice fs4 "part" &input 2 1
    let first unwrap_ok entry_at &fs5 0
    assert text::eq first.path "bin"
    let second unwrap_ok entry_at &fs5 1
    assert text::eq second.path "part"
    let prefix unwrap_ok builder::push builder::byte_builder_empty 9
    let appended unwrap_ok append_at &fs5 1 prefix
    let packet unwrap_ok builder::finish appended
    assert buf::eq &packet "\tA"
    buf::free packet
    let failed unwrap_err append_at &fs5 2 builder::byte_builder_empty
    builder::free failed
    free fs5
    assert eq buf::len &input 3
    buf::free input
    0
```

## 直下の列挙、親の存在、空ディレクトリの削除

登録順とは独立に直下の名前をバイト順で返す。`a` と `ab` の区切りを区別する。ディレクトリの削除に失敗した後も子を保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "alloc/collections/vec/access/header" as header
#import "alloc/collections/vec/query/get" as items
#import "alloc/collections/vec/mutation/cleanup" as cleanup
#import "core/option" as opt
#import "core/result" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as *
#import "core/str" as text
#import "core/test" as *

fn main %impure fn void i32 \void:
    let fs0 unwrap_ok new MemoryLimits 8 20 32
    assert unwrap_ok is_dir &fs0 ""
    assert not unwrap_ok is_file &fs0 "."
    assert not unwrap_ok exists &fs0 "missing/file"
    let missing unwrap_err write fs0 "missing/file" "x"
    let not_found match error_kind &missing:
        VfsErrorKind::NotFound: true
        _: false
    assert not_found
    let fs1 unwrap_ok create_dir into_owner missing "a"
    let fs2 unwrap_ok create_dir fs1 "ab"
    let fs3 unwrap_ok write fs2 "ab/x" "outside"
    let fs4 unwrap_ok write fs3 "a/あ" "one"
    let fs5 unwrap_ok create_dir fs4 "a/z"
    let fs6 unwrap_ok write fs5 "a/z/x" "nested"
    let fs7 unwrap_ok write fs6 "a/A" "two"
    let children unwrap_ok read_dir &fs7 "./a//z/../"
    assert eq header::len &children 3
    assert text::eq opt::unwrap items::get &children 0 "A"
    assert text::eq opt::unwrap items::get &children 1 "z"
    assert text::eq opt::unwrap items::get &children 2 "あ"
    cleanup::free children
    let denied unwrap_err remove_dir fs7 "a"
    let occupied match error_kind &denied:
        VfsErrorKind::DirectoryNotEmpty: true
        _: false
    assert occupied
    let fs8 into_owner denied
    assert unwrap_ok exists &fs8 "a/z/x"
    let fs9 unwrap_ok remove fs8 "a/あ"
    let fs10 unwrap_ok remove_file fs9 "a/A"
    let fs11 unwrap_ok remove fs10 "a/z/x"
    let fs12 unwrap_ok remove_dir fs11 "a/z"
    let empty unwrap_ok read_dir &fs12 "a"
    assert eq header::len &empty 0
    cleanup::free empty
    let fs13 unwrap_ok remove fs12 "a"
    assert not unwrap_ok exists &fs13 "a"
    assert unwrap_ok exists &fs13 "ab/x"
    free fs13
    0
```

## パスと容量の検査に失敗した場合も既存の内容を維持する

上限は正規化後のパスと論理上の本文に適用する。上限に達していても同じ長さのファイルに置換できる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "core/result" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as *
#import "core/str" as text
#import "core/test" as *

fn check_limit %fn UpdateError MemoryFs MemoryFs \e:
    let limited match error_kind &e:
        VfsErrorKind::LimitExceeded: true
        _: false
    assert limited
    into_owner e

fn check_path %impure fn &MemoryFs impure fn str unit \fs\input:
    let e unwrap_err exists fs input
    let invalid match error_kind &e:
        VfsErrorKind::InvalidPath: true
        _: false
    assert invalid

fn rejects %impure fn MemoryLimits bool \bound:
    match new bound:
        Result::Ok fs:
            free fs
            false
        Result::Err e:
            match error_kind &e:
                VfsErrorKind::InvalidOperation: true
                _: false

fn main %impure fn void i32 \void:
    assert rejects MemoryLimits -1 3 3
    assert rejects MemoryLimits 1 -1 3
    assert rejects MemoryLimits 1 3 -1
    let fs0 unwrap_ok new MemoryLimits 1 3 3
    check_path &fs0 "/a"
    check_path &fs0 "../a"
    check_path &fs0 "a/../../b"
    check_path &fs0 "a\x00b"
    check_path &fs0 "a\\b"
    check_path &fs0 "C:x"
    let fs1 check_limit unwrap_err write fs0 "あa" ""
    let fs2 unwrap_ok write fs1 "./あ" "123"
    let fs3 check_limit unwrap_err create_dir fs2 "x"
    let fs4 check_limit unwrap_err write fs3 "あ" "four"
    assert text::eq unwrap_ok %Result str VfsError read &fs4 "あ" "123"
    let fs5 unwrap_ok write fs4 "あ" "漢"
    assert eq data_len &fs5 3
    assert text::eq unwrap_ok %Result str VfsError read &fs5 "あ" "漢"
    let root unwrap_err remove fs5 "."
    let forbidden match error_kind &root:
        VfsErrorKind::InvalidOperation: true
        _: false
    assert forbidden
    let fs6 unwrap_ok remove_file into_owner root "あ"
    let fs7 unwrap_ok create_dir fs6 "d"
    assert eq data_len &fs7 0
    assert eq len &fs7 1
    free fs7
    0
```

## ファイルとディレクトリの取り違え

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let fs0 unwrap_ok new MemoryLimits 3 12 32
    let fs1 unwrap_ok create_dir fs0 "d"
    let fs2 unwrap_ok write fs1 "f" "data"
    let duplicate unwrap_err create_dir fs2 "./d"
    let exists_already match error_kind &duplicate:
        VfsErrorKind::AlreadyExists: true
        _: false
    assert exists_already
    let conflict unwrap_err write into_owner duplicate "d" "value"
    let directory match error_kind &conflict:
        VfsErrorKind::IsDirectory: true
        _: false
    assert directory
    let child unwrap_err write into_owner conflict "f/child" "value"
    let file match error_kind &child:
        VfsErrorKind::NotDirectory: true
        _: false
    assert file
    let fs3 into_owner child
    let listing unwrap_err read_dir &fs3 "f"
    let wrong_dir match error_kind &listing:
        VfsErrorKind::NotDirectory: true
        _: false
    assert wrong_dir
    let fs4 into_owner unwrap_err remove_dir fs3 "f"
    let fs5 into_owner unwrap_err remove_file fs4 "d"
    assert unwrap_ok is_dir &fs5 "d"
    assert unwrap_ok is_file &fs5 "f"
    free fs5
    0
```

## 読み取り専用の借用からの更新を拒否する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "core/result" as *

fn update %impure fn &MemoryFs Result MemoryFs UpdateError MemoryFs \fs:
    write fs "file" "new"

fn main %impure fn void i32 \void:
    0
```

## 期待型がなければ読み取り形式を選べない

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *

fn inspect %impure fn &MemoryFs i32 \fs:
    let content read fs "file"
    0

fn main %impure fn void i32 \void:
    0
```

## 更新に渡した所有者の再利用を拒否する

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let fs unwrap_ok new MemoryLimits 1 16 12
    let next unwrap_ok write fs "file" "content"
    free fs
    free next
    0
```

## 読み取り専用の借用から本文の格納領域を公開する操作を拒否する

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.field_access_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as { MemoryFs }
#import "alloc/io/bytebuilder" as { ByteBuilder }
#import "core/field" as field

fn inspect %fn &MemoryFs i32 \fs:
    let _data %&ByteBuilder field::get_ref fs "data"
    0

fn main %fn void i32 \void:
    0
```

## 読み取り専用の借用から項目の格納領域を公開する操作を拒否する

neplg2:test[compile_fail]
diag_code: type.owner_aggregate.field_access_restricted
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as { MemoryFs, MemoryEntry }
#import "alloc/collections/vec/types" as { Vec }
#import "core/field" as field

fn inspect %fn &MemoryFs i32 \fs:
    let _entries %&Vec MemoryEntry field::get_ref fs "entries"
    0

fn main %fn void i32 \void:
    0
```

## 同長の置換と長さの変わる置換で前後の本文を保持する

上限まで使用した状態で、空ファイルに挟まれた本文を更新する。旧本文があった場所を再利用するときも、他のファイルの位置を再計算するときも、登録順と各ファイルの内容を維持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/result" as *
#import "core/math/i32/compare" as *
#import "core/str" as text
#import "core/test" as *

fn check %impure fn &MemoryFs impure fn i32 impure fn str impure fn str unit \fs\index\name\value:
    let item unwrap_ok entry_at fs index
    assert text::eq name item.path
    let bytes unwrap_ok %Result ByteBuf VfsError read fs name
    assert buf::eq &bytes value
    buf::free bytes

fn main %impure fn void i32 \void:
    let fs0 unwrap_ok new MemoryLimits 5 1 7
    let fs1 unwrap_ok write fs0 "p" "ab"
    let fs2 unwrap_ok write fs1 "x" ""
    let fs3 unwrap_ok write fs2 "m" "xyz"
    let fs4 unwrap_ok write fs3 "y" ""
    let fs5 unwrap_ok write fs4 "s" "cd"
    let input unwrap_ok buf::from_str "_あ_"
    let fs6 unwrap_ok write_slice fs5 "m" &input 1 4
    assert eq data_len &fs6 7
    check &fs6 0 "p" "ab"
    check &fs6 1 "x" ""
    check &fs6 2 "m" "あ"
    check &fs6 3 "y" ""
    check &fs6 4 "s" "cd"
    let fs7 unwrap_ok write fs6 "m" "A\x00B"
    check &fs7 2 "m" "A\x00B"
    let rejected unwrap_err write_slice fs7 "m" &input 1 5
    let full match error_kind &rejected:
        VfsErrorKind::LimitExceeded: true
        _: false
    assert full
    let fs8 into_owner rejected
    check &fs8 2 "m" "A\x00B"
    let fs9 unwrap_ok write fs8 "m" "X"
    let fs10 unwrap_ok write fs9 "x" "12"
    let fs11 unwrap_ok remove_file fs10 "m"
    let fs12 unwrap_ok write fs11 "y" "!"
    assert eq len &fs12 4
    assert eq data_len &fs12 7
    check &fs12 0 "p" "ab"
    check &fs12 1 "x" "12"
    check &fs12 2 "y" "!"
    check &fs12 3 "s" "cd"
    free fs12
    assert buf::eq &input "_あ_"
    buf::free input
    0
```

## 本文の上限が 0 の場合も空ファイルとディレクトリを保持する

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "alloc/collections/vec" as v
#import "core/math/i32/compare" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as text
#import "core/test" as *

fn main %impure fn void i32 \void:
    let fs0 unwrap_ok new MemoryLimits 2 1 0
    let fs1 unwrap_ok create_dir fs0 "z"
    let fs2 unwrap_ok write fs1 "a" ""
    let rejected unwrap_err write fs2 "a" "x"
    let full match error_kind &rejected:
        VfsErrorKind::LimitExceeded: true
        _: false
    assert full
    let fs3 unwrap_ok write into_owner rejected "a" ""
    let names unwrap_ok read_dir &fs3 "."
    let fs4 unwrap_ok remove fs3 "a"
    let fs5 unwrap_ok remove fs4 "z"
    assert eq len &fs5 0
    assert eq data_len &fs5 0
    free fs5
    assert eq v::len &names 2
    assert text::eq unwrap v::get &names 0 "a"
    assert text::eq unwrap v::get &names 1 "z"
    v::free names
    0
```

## 同じ失敗値から所有者を二度回収する操作を拒否する

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let fs unwrap_ok new MemoryLimits 1 1 0
    let rejected unwrap_err write fs "a" "x"
    let first into_owner rejected
    let second into_owner rejected
    free first
    free second
    0
```

## メモリ FS の外部から本文の上書き位置を直接指定する操作を拒否する

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as storage
#import "alloc/fs/memory/types" as { MemoryChange }
#import "alloc/fs/memory/body" as { MemoryInput }
#import "alloc/io/bytebuilder" as { ByteBuilder, ByteBuilderError }
#import "core/result" as *

fn external %fn ByteBuilder fn MemoryChange fn MemoryInput Result ByteBuilder ByteBuilderError \data\plan\input:
    storage::overwrite data plan input

fn main %fn void i32 \void:
    0
```

## 本文を準備するモジュールから上書きの内部処理を取得する操作を拒否する

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory/body" as storage
#import "alloc/fs/memory/types" as { MemoryChange }
#import "alloc/fs/memory/body" as { MemoryInput }
#import "alloc/io/bytebuilder" as { ByteBuilder, ByteBuilderError }
#import "core/result" as *

fn external %fn ByteBuilder fn MemoryChange fn MemoryInput Result ByteBuilder ByteBuilderError \data\plan\input:
    storage::overwrite data plan input

fn main %fn void i32 \void:
    0
```
