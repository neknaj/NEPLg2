# MemoryFs のスナップショット

## 空の状態はヘッダと照合値だけで表す

ルートは保存対象から除外する。全上限がゼロでも、復元後にルートを参照できる。識別子と版、項目数、本文総量の各バイトを固定値と照合する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as fs
#import "alloc/fs/memory" as { MemoryLimits }
#import "alloc/fs/snapshot" as snapshot
#import "alloc/io/bytebuf" as buf
#import "alloc/io/endian/little" as little
#import "core/hash/fnv1a32" as fnv
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let bound MemoryLimits 0 0 0
    let empty unwrap_ok fs::new bound
    let bytes unwrap_ok snapshot::encode &empty
    fs::free empty
    assert_eq 20 buf::len &bytes
    assert_eq 78 buf::byte_at_or &bytes 0 -1
    assert_eq 77 buf::byte_at_or &bytes 1 -1
    assert_eq 70 buf::byte_at_or &bytes 2 -1
    assert_eq 83 buf::byte_at_or &bytes 3 -1
    assert_eq 1 unwrap little::read &bytes 4
    assert_eq 0 unwrap little::read &bytes 8
    assert_eq 0 unwrap little::read &bytes 12
    let expected "NMFS\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00"
    assert_eq fnv::finalize fnv::update fnv::new expected 0 16 unwrap little::read &bytes 16
    let restored unwrap_ok snapshot::decode &bytes bound
    buf::free bytes
    assert_eq 0 fs::len &restored
    assert_eq 0 fs::data_len &restored
    assert unwrap_ok fs::is_dir &restored "."
    fs::free restored
    1
```

## 登録順、空の項目、バイナリと上限を照合する

項目数 4、パス長 5 バイト、本文総量 3 バイトの上限をそれぞれ使い切る。日本語、大小文字、空ディレクトリ、空ファイル、UTF-8 として不正な本文を区別する。復元後に入力を解放し、再度保存した出力を元の出力と比較する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as fs
#import "alloc/fs/memory" as { MemoryFs, MemoryLimits, VfsError, UpdateError }
#import "alloc/fs/snapshot" as snapshot
#import "alloc/fs/snapshot" as { SnapshotError }
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "alloc/io/bytebuilder" as *
#import "core/math/bool" as *
#import "core/result" as *
#import "core/test" as *

fn checked %impure fn Result MemoryFs UpdateError MemoryFs MemoryFs \result:
    match result:
        Result::Ok next: next
        Result::Err e:
            fs::free fs::into_owner e
            #intrinsic "unreachable"

fn limited %impure fn &ByteBuf impure fn MemoryLimits unit \bytes\bound:
    match snapshot::decode bytes bound:
        Result::Ok unexpected:
            fs::free unexpected
            assert false
        Result::Err e:
            match e:
                SnapshotError::LimitExceeded _: unit
                _: assert false

fn main %impure fn void i32 \void:
    let data:
        byte_builder_empty
        |> push 0 |> unwrap_ok
        |> push 255 |> unwrap_ok
        |> push 128 |> unwrap_ok
        |> finish |> unwrap_ok
    let bound MemoryLimits 4 5 3
    let root unwrap_ok fs::new bound
    let first checked fs::create_dir root "資"
    let second checked fs::create_dir first "空"
    let third checked fs::write second "資/A" ""
    let source checked fs::write third "資/a" &data
    let bytes unwrap_ok snapshot::encode &source
    assert_eq 87 buf::len &bytes
    assert_eq 3 fs::data_len &source
    limited &bytes MemoryLimits 3 5 3
    limited &bytes MemoryLimits 4 4 3
    limited &bytes MemoryLimits 4 5 2
    let restored unwrap_ok snapshot::decode &bytes bound
    buf::free bytes
    assert_eq 4 fs::len &restored
    assert unwrap_ok fs::is_dir &restored "空"
    assert unwrap_ok fs::is_file &restored "資/A"
    assert not unwrap_ok fs::exists &restored "資/b"
    let empty unwrap_ok %Result ByteBuf VfsError fs::read &restored "資/A"
    assert_eq 0 buf::len &empty
    buf::free empty
    let payload unwrap_ok %Result ByteBuf VfsError fs::read &restored "資/a"
    assert buf::eq &payload &data
    buf::free payload
    buf::free data
    let before unwrap_ok snapshot::encode &source
    let after unwrap_ok snapshot::encode &restored
    fs::free source
    fs::free restored
    assert buf::eq &before &after
    buf::free before
    buf::free after
    1
```

## 保存の中断と本文の破損を拒否する

1 バイトの本文を持つファイルを保存する。任意の位置で中断した保存分と、長さを維持したまま本文だけを変更した保存分を拒否する。直前の完全な保存分からは引き続き復元できる。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as fs
#import "alloc/fs/memory" as { MemoryLimits, VfsError }
#import "alloc/fs/snapshot" as snapshot
#import "alloc/fs/snapshot" as { SnapshotError }
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "alloc/io/bytebuilder" as *
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *

fn reject %impure fn ByteBuf SnapshotError \bytes:
    let n buf::len &bytes
    match snapshot::decode &bytes MemoryLimits 1 1 1:
        Result::Ok unexpected:
            fs::free unexpected
            buf::free bytes
            #intrinsic "unreachable"
        Result::Err e:
            assert_eq n buf::len &bytes
            buf::free bytes
            e

fn main %impure fn void i32 \void:
    let bound MemoryLimits 1 1 1
    let root unwrap_ok fs::new bound
    let source unwrap_ok fs::write root "p" "x"
    let previous unwrap_ok snapshot::encode &source
    fs::free source
    let n buf::len &previous
    assert_eq 34 n
    let mut end 0
    while lt end n:
        do:
            let prefix unwrap_ok push_slice byte_builder_empty &previous 0 end
            let _ reject unwrap_ok finish prefix
            set end add end 1
    let changed:
        byte_builder_empty
        |> push_slice &previous 0 29 |> unwrap_ok
        |> push "y" |> unwrap_ok
        |> push_slice &previous 30 n |> unwrap_ok
        |> finish |> unwrap_ok
    match reject changed:
        SnapshotError::ChecksumMismatch: unit
        _: assert false
    let restored unwrap_ok snapshot::decode &previous bound
    buf::free previous
    let content unwrap_ok %Result str VfsError fs::read &restored "p"
    assert_eq "x" content
    fs::free restored
    1
```

## 照合値が一致しても不正な形式を拒否する

各入力の末尾には、本文を含む全バイトから計算した正しい照合値を付ける。項目を 1 件以上登録した後に失敗する例も含む。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as fs
#import "alloc/fs/memory" as { MemoryLimits, VfsErrorKind }
#import "alloc/fs/snapshot" as snapshot
#import "alloc/fs/snapshot" as { SnapshotError }
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuilder" as *
#import "alloc/io/endian/little" as little
#import "alloc/hash/fnv1a32" as fnv
#import "core/result" as *
#import "core/str" as text
#import "core/test" as *

fn word %fn ByteBuilder fn i32 ByteBuilder \out\n:
    unwrap_ok little::append out n

fn put %fn ByteBuilder fn str ByteBuilder \out\value:
    unwrap_ok push out value

fn header %fn i32 fn i32 ByteBuilder \count\total:
    byte_builder_empty |> put "NMFS" |> word 1 |> word count |> word total

fn file %fn ByteBuilder fn str ByteBuilder \out\name:
    out |> word 2 |> word text::len name |> word 0 |> put name

fn reject %impure fn ByteBuilder SnapshotError \out:
    let raw unwrap_ok finish out
    let checksum fnv::finalize fnv::update fnv::new &raw
    let packed unwrap_ok push byte_builder_empty raw
    let bytes unwrap_ok finish word packed checksum
    let outcome snapshot::decode &bytes MemoryLimits 4 32 8
    buf::free bytes
    match outcome:
        Result::Ok unexpected:
            fs::free unexpected
            #intrinsic "unreachable"
        Result::Err e: e

fn bad_path %impure fn str unit \name:
    match reject file header 1 0 name:
        SnapshotError::InvalidPath at: assert_eq 28 at
        _: assert false

fn main %impure fn void i32 \void:
    let other byte_builder_empty |> put "NMFX" |> word 1 |> word 0 |> word 0
    match reject other:
        SnapshotError::InvalidMagic: unit
        _: assert false
    let future byte_builder_empty |> put "NMFS" |> word 2 |> word 0 |> word 0
    match reject future:
        SnapshotError::UnsupportedVersion version: assert_eq 2 version
        _: assert false
    match reject header -1 0:
        SnapshotError::InvalidCount at: assert_eq 8 at
        _: assert false
    match reject header 2147483647 0:
        SnapshotError::LimitExceeded at: assert_eq 8 at
        _: assert false
    match reject header 0 -1:
        SnapshotError::InvalidLength at: assert_eq 12 at
        _: assert false
    match reject file header 2 0 "x":
        SnapshotError::InvalidCount at: assert_eq 8 at
        _: assert false
    let tag header 1 0 |> word 3 |> word 1 |> word 0 |> put "a"
    match reject tag:
        SnapshotError::InvalidKind at: assert_eq 16 at
        _: assert false
    let directory header 1 1 |> word 1 |> word 1 |> word 1 |> put "az"
    match reject directory:
        SnapshotError::InvalidLength at: assert_eq 24 at
        _: assert false
    let huge header 1 0 |> word 2 |> word 2147483647 |> word 0 |> put "a"
    match reject huge:
        SnapshotError::LimitExceeded at: assert_eq 20 at
        _: assert false
    let negative header 1 0 |> word 2 |> word 1 |> word -1 |> put "a"
    match reject negative:
        SnapshotError::InvalidLength at: assert_eq 24 at
        _: assert false
    let overflow header 1 0 |> word 2 |> word 1 |> word 2147483647 |> put "a"
    match reject overflow:
        SnapshotError::InvalidLength at: assert_eq 24 at
        _: assert false
    let short header 1 0 |> word 2 |> word 2 |> word 0 |> put "a"
    match reject short:
        SnapshotError::UnexpectedEnd at: assert_eq 29 at
        _: assert false
    match reject file header 1 1 "aa":
        SnapshotError::InvalidLength at: assert_eq 12 at
        _: assert false
    let excess header 1 0 |> file "a" |> put "b"
    match reject excess:
        SnapshotError::TrailingData at: assert_eq 29 at
        _: assert false
    let prefix header 1 0 |> word 2 |> word 1 |> word 0
    match reject unwrap_ok push prefix 255:
        SnapshotError::InvalidUtf8 at: assert_eq 28 at
        _: assert false
    bad_path "."
    bad_path ".."
    bad_path "/a"
    bad_path "a//b"
    bad_path "a/../b"
    bad_path "a\\b"
    bad_path "a:b"
    bad_path "a\x00b"
    let duplicate header 2 0 |> file "a" |> file "a"
    match reject duplicate:
        SnapshotError::DuplicatePath at: assert_eq 41 at
        _: assert false
    match reject file header 1 0 "a/b":
        SnapshotError::FileSystem cause:
            match cause.kind:
                VfsErrorKind::NotFound: unit
                _: assert false
        _: assert false
    let conflict header 2 0 |> file "a" |> file "a/b"
    match reject conflict:
        SnapshotError::FileSystem cause:
            match cause.kind:
                VfsErrorKind::NotDirectory: unit
                _: assert false
        _: assert false
    1
```
