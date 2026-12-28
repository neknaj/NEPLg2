# ファイル操作におけるディレクトリの指定

## 正規化後に既存のファイルを指す入力を拒否し、所有者と元のデータを保持する

文字列、バイト列、バイト列の区間を同じファイルへ書き込む。いずれも末尾がディレクトリを指定するため、データを置換する前に拒否する。途中の区切りと親への移動は通常どおり正規化する。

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
#import "core/math/bool" as *
#import "core/test" as *

fn rejected %impure fn UpdateError MemoryFs MemoryFs \failure:
    match error_kind &failure:
        VfsErrorKind::InvalidPath: unit
        _: test_fail "通常ファイルへの更新でパスの形式を見落とした"
    let owner into_owner failure
    assert_eq "保存" unwrap_ok %Result str VfsError read &owner "途中/../keep"
    owner

fn main %impure fn void i32 \void:
    let start unwrap_ok new MemoryLimits 3 32 16
    let initial unwrap_ok write start "途中/../keep" "保存"
    let data unwrap_ok %Result ByteBuf VfsError read &initial "./keep"
    let a rejected unwrap_err write initial "keep/" ""
    let b rejected unwrap_err write a "keep/." &data
    let c rejected unwrap_err write_slice b "keep/節/.." &data 0 3
    assert buf::eq &data "保存"
    buf::free data
    let d rejected unwrap_err write c "new/" "x"
    assert not unwrap_ok exists &d "new"
    let read_error unwrap_err %Result str VfsError read &d "keep/."
    match read_error.kind:
        VfsErrorKind::InvalidPath: unit
        _: test_fail "末尾の指定を失った"
    let e rejected unwrap_err remove_file d "keep/節/.."
    let denied unwrap_err remove e "keep/"
    match error_kind &denied:
        VfsErrorKind::NotDirectory: unit
        _: test_fail "通常ファイルをディレクトリとして削除した"
    let f into_owner denied
    assert_eq "保存" unwrap_ok %Result str VfsError read &f "keep"
    let directory unwrap_ok create_dir f "資料/."
    let g unwrap_ok remove directory "資料/"
    assert not unwrap_ok exists &g "資料"
    free g
    0
```

## ルートへの操作は対象の種別に従って診断する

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
    let initial unwrap_ok new MemoryLimits 1 8 8
    let reading unwrap_err %Result str VfsError read &initial ""
    match reading.kind:
        VfsErrorKind::IsDirectory: unit
        _: test_fail "空文字列はルートを表す"
    let writing unwrap_err write initial "a/.." "x"
    match error_kind &writing:
        VfsErrorKind::IsDirectory: unit
        _: test_fail "ルートをファイルとして書き込んだ"
    let deleting unwrap_err remove_file into_owner writing "./"
    match error_kind &deleting:
        VfsErrorKind::InvalidOperation: unit
        _: test_fail "ルートの削除を許可した"
    let restored into_owner deleting
    assert unwrap_ok is_dir &restored "."
    free restored
    0
```

## OS 版でも末尾の指定を保持し、ファイルを開く前に更新を拒否する

新しいディレクトリを作成できた場合だけ、配下のファイルを作成する。書込みと削除を拒否した後に本文を取得し、作成した項目を削除する。

neplg2:test
ret: 0
```neplg2
#entry main
#target wasi
#no_prelude
#import "std/fs/host" as host
#import "std/fs/os" as *
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *

fn rejected %impure fn UpdateError OsFs OsFs \failure:
    let cause error &failure
    assert is_none cause.errno
    match cause.kind:
        VfsErrorKind::InvalidPath: unit
        _: test_fail "パスの形式を検査せずにファイルを操作した"
    into_owner failure

fn main %impure fn void i32 \void:
    let dir unwrap_ok create_dir host::directory "tmp/vfs_directory_spelling/"
    let name "tmp/vfs_directory_spelling/keep"
    let initial unwrap_ok write dir name "保存"
    let a rejected unwrap_err write initial "tmp/vfs_directory_spelling/keep/" ""
    let b rejected unwrap_err remove_file a "tmp/vfs_directory_spelling/keep/."
    let reading unwrap_err %Result str VfsError read &b "tmp/vfs_directory_spelling/keep/child/.."
    assert is_none reading.errno
    match reading.kind:
        VfsErrorKind::InvalidPath: unit
        _: test_fail "末尾がディレクトリを指定する入力を読取りに使用した"
    let denied unwrap_err remove b "tmp/vfs_directory_spelling/keep/."
    match error_kind &denied:
        VfsErrorKind::NotDirectory: unit
        _: test_fail "通常ファイルをディレクトリとして削除した"
    let restored into_owner denied
    let value unwrap_ok %Result str VfsError read &restored "tmp/vfs_directory_spelling/child/../keep"
    let empty unwrap_ok remove_file restored name
    free unwrap_ok remove empty "tmp/vfs_directory_spelling/."
    assert_eq "保存" value
    0
```
