# ホストのディレクトリとメモリ上のファイルシステム

## OS のファイルをメモリ上へ複製する

読み取り専用のディレクトリを借用してバイト列を取得する。
メモリ版への書き込みで同じバイト列を借用し、保存先を解放した後にも読み取り結果を利用できることを確認する。

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "std/fs/host" as host
#import "std/fs/os" as *
#import "core/result" as *
#import "alloc/fs/memory" as *
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/test" as *

fn main %impure fn void i32 \void:
    let source host::directory
    let path "tests/fixtures/fs/read_sample.txt"
    let input unwrap_ok %Result ByteBuf VfsError read read_only &source path
    let text unwrap_ok %Result str VfsError read &source path
    free source
    let empty unwrap_ok new MemoryLimits 1 24 64
    let stored unwrap_ok write empty "資料" &input
    let copy unwrap_ok %Result ByteBuf VfsError read &stored "./資料"
    let restored unwrap_ok %Result str VfsError read &stored "資料"
    free stored
    assert buf::eq &input &copy
    assert buf::eq &input text
    assert_eq text restored
    buf::free copy
    buf::free input
    0
```

## 書き込みの失敗を同じ操作名と種別で識別する

ルートより上位を参照するパスでは、保存先の種類を問わず更新を開始しない。
両方の所有者を回収し、メモリ版だけを更新する。

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "std/fs/host" as host
#import "std/fs/os" as *
#import "core/result" as *
#import "alloc/fs/memory" as *
#import "core/test" as *

fn rejected %fn VfsError bool \cause:
    match cause.operation:
        VfsOperation::Write:
            match cause.kind:
                VfsErrorKind::InvalidPath: true
                _: false
        _: false

fn main %impure fn void i32 \void:
    let path "a/../../b"
    let first unwrap_err write host::directory path "x"
    let memory unwrap_ok new MemoryLimits 1 1 1
    let second unwrap_err write memory path "x"
    assert rejected error &first
    assert rejected error &second
    free into_owner first
    let stored unwrap_ok write into_owner second "b" "x"
    assert_eq "x" unwrap_ok %Result str VfsError read &stored "b"
    free stored
    0
```

## ホストの番号と標準ライブラリの原因を区別する

要求した操作名を保持する。ホスト由来の失敗では元の番号を、文字列の変換失敗では標準ライブラリのエラー種別を保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/error" as *
#import "std/fs/os/error" as adapter
#import "std/fs/error" as legacy
#import "std/fs/error" as { FsOperation }
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let denied adapter::host VfsOperation::CreateDir 76
    match denied.kind:
        VfsErrorKind::PermissionDenied: unit
        _: test_fail "権限不足を識別できない"
    match denied.operation:
        VfsOperation::CreateDir: unit
        _: test_fail "要求した操作を保持していない"
    match denied.errno:
        Option::Some n: assert_eq 76 n
        Option::None: test_fail "ホストの番号を保持していない"
    let raw legacy::fs_error_from_errno FsOperation::OpenRead 44
    let missing adapter::host VfsOperation::Read raw
    match missing.kind:
        VfsErrorKind::NotFound: unit
        _: test_fail "存在しない項目を識別できない"
    let incoming adapter::host VfsOperation::Write 12
    match incoming.kind:
        VfsErrorKind::Host: unit
        _: test_fail "WASI の番号を旧 API 独自の番号と混同した"
    let allocated adapter::host VfsOperation::Read legacy::fs_error_from_errno FsOperation::OpenRead 12
    match allocated.kind:
        VfsErrorKind::Storage: unit
        _: test_fail "旧 API の領域確保失敗を識別できない"
    let converted adapter::host VfsOperation::Read legacy::fs_error_from_errno FsOperation::BytesToString 84
    match converted.kind:
        VfsErrorKind::InvalidUtf8: unit
        _: test_fail "旧 API の文字列の変換失敗を識別できない"
    let bad legacy::fs_error_from_std_error FsOperation::BytesToString StdErrorKind::InvalidUtf8
    let invalid adapter::host VfsOperation::Read bad
    match invalid.kind:
        VfsErrorKind::InvalidUtf8: unit
        _: test_fail "不正な UTF-8 を識別できない"
    match invalid.detail:
        Option::Some detail:
            match detail:
                StdErrorKind::InvalidUtf8: unit
                _: test_fail "標準ライブラリの原因が異なる"
        Option::None: test_fail "標準ライブラリの原因を保持していない"
    match invalid.errno:
        Option::None: unit
        Option::Some _: test_fail "文字列変換の失敗にホストの番号を付与した"
    0
```

## 操作用のモジュールからはディレクトリを取得できない

作業ディレクトリの取得には起動時の入口を明示する必要がある。

neplg2:test[compile_fail]
```neplg2
#entry main
#target std
#no_prelude
#import "std/fs/os" as *

fn main %impure fn void i32 \void:
    let fs %OsFs directory
    free fs
    0
```

## 読み取り専用の値から更新の許可を構築できない

更新権限の型と構築子はプラットフォームの実装に属する。利用側には公開しない。

neplg2:test[compile_fail]
```neplg2
#entry main
#target std
#no_prelude
#import "platforms/fs" as *

fn main %impure fn void i32 \void:
    let reader into_read_only directory
    let fs OsFs reader UpdateGrant::Preopened
    free fs
    0
```

## WASI でディレクトリを作成し、ファイルを置換して削除する

作成できた専用ディレクトリだけを更新する。非空ディレクトリの削除失敗から所有者を回収した後、バイナリと文字列を再度読み取る。ファイルを先に削除し、最後にディレクトリを削除する。
列挙は同じディレクトリの記述子に対する事前の確認と照合する。`ENOSYS` の場合は `ReadDir`、`Unsupported`、元のエラー番号を検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target wasi
#no_prelude
#import "std/fs/host" as host
#import "std/fs/os" as *
#import "std/fs" as low
#import "core/result" as *
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "alloc/io/bytebuilder" as builder
#import "alloc/collections/vec" as vec
#import "core/math/bool" as *
#import "core/option" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let root "tmp/os_fs_directory_roundtrip"
    let first "tmp/os_fs_directory_roundtrip/a"
    let second "tmp/os_fs_directory_roundtrip/b"
    let start unwrap_ok create_dir host::directory root
    let prepared unwrap_ok builder::push builder::byte_builder_empty 255
    let data unwrap_ok builder::finish prepared
    let saved unwrap_ok write start second &data
    let longer unwrap_ok write saved first "長い文字列"
    let short unwrap_ok write longer first "x\x00"
    let denied unwrap_err remove_dir short root
    let cause error &denied
    let fs into_owner denied
    let fd unwrap_ok low::fs_open_dir root
    let probe low::fs_read_dir_fd_raw_errno fd
    let closed low::fs_close fd
    let listing read_dir &fs root
    let folder unwrap_ok is_dir &fs root
    let regular unwrap_ok is_file &fs first
    let value unwrap_ok %Result str VfsError read read_only &fs first
    let invalid unwrap_err %Result str VfsError read &fs second
    let copy unwrap_ok %Result ByteBuf VfsError read &fs second
    let one unwrap_ok remove_file fs first
    let blank unwrap_ok remove one second
    let done unwrap_ok remove blank root
    let absent not unwrap_ok exists &done root
    free done
    assert folder
    assert regular
    assert absent
    assert_eq "x\x00" value
    assert is_ok closed
    match probe:
        Result::Ok sample:
            vec::free sample
            let names unwrap_ok listing
            assert_eq 2 vec::len &names
            assert_eq "a" unwrap vec::get &names 0
            assert_eq "b" unwrap vec::get &names 1
            vec::free names
        Result::Err code:
            assert_eq 52 code
            let problem unwrap_err listing
            match problem.operation:
                VfsOperation::ReadDir: unit
                _: test_fail "失敗した操作が列挙と異なる"
            match problem.kind:
                VfsErrorKind::Unsupported: unit
                _: test_fail "列挙が未対応以外の理由で失敗した"
            assert_eq 52 unwrap problem.errno
    assert buf::eq &data &copy
    buf::free copy
    buf::free data
    match cause.kind:
        VfsErrorKind::DirectoryNotEmpty: unit
        _: test_fail "空でないディレクトリを識別できない"
    match invalid.kind:
        VfsErrorKind::InvalidUtf8: unit
        _: test_fail "不正な UTF-8 を識別できない"
    0
```
