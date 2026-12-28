# ディレクトリの列挙開始位置

同じディレクトリのファイル記述子を連続して使用する。
`fs_read_dir_fd` と `fs_read_dir_fd_raw_errno` は、それぞれ初期値がゼロの 64 ビットの cookie を渡して先頭から列挙する。
列挙に対応するホストでは、両方の結果に書き込んだファイル名が含まれることを検査する。
事前の列挙が `ENOSYS` を返すホストでは、操作名とホストのエラー番号を検査する。
どちらの場合も、作成した専用ディレクトリとファイルだけを削除する。

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/collections/vec" as v
#import "core/result" as *
#import "core/option" as opt
#import "std/fs/os" as os
#import "std/fs/host" as host
#import "core/test" as *
#import "core/traits/copy/primitive" as *
#import "core/traits/eq" as *
#import "std/fs" as *

fn main %impure fn void i32 \void:
    let folder "tmp/fs_dir_cookie_fixture"
    let file "tmp/fs_dir_cookie_fixture/列挙の開始位置.txt"
    let created unwrap_ok os::create_dir host::directory folder
    let written unwrap_ok os::write created file "abc"
    let present unwrap_ok os::is_dir &written folder
    let contents unwrap_ok %Result str os::VfsError os::read &written file
    let fd unwrap_ok fs_open_dir folder
    let probe fs_read_dir_fd_raw_errno fd
    let first fs_read_dir_fd fd
    let second fs_read_dir_fd_raw_errno fd
    let closed fs_close fd
    let emptied unwrap_ok os::remove_file written file
    let done unwrap_ok os::remove_dir emptied folder
    os::free done
    assert present
    assert_eq "abc" contents
    assert is_ok closed
    match probe:
        Result::Ok listing:
            v::free listing
            let typed unwrap_ok first
            let raw unwrap_ok second
            assert v::contains &typed "列挙の開始位置.txt"
            assert v::contains &raw "列挙の開始位置.txt"
            v::free typed
            v::free raw
        Result::Err code:
            assert_eq 52 code
            let cause unwrap_err first
            match fs_error_operation &cause:
                FsOperation::ReadDirFd: unit
                _: test_fail "列挙が失敗した操作を識別できない"
            match fs_error_kind &cause:
                FsErrorKind::HostErrno: unit
                _: test_fail "列挙のホストエラーを識別できない"
            assert_eq 52 opt::unwrap fs_error_errno &cause
            assert_eq 52 unwrap_err second
    0
```
