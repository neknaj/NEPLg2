# ファイル記述子と相対パス

## 正規化後の名前と UTF-8 のバイト数

削除する成分が実際には存在しなくても、正規化後のファイルを開く。
書き込みと読み込みで異なる綴りを指定し、同じ内容を取得できることを検査する。
末尾にディレクトリを指定した書き込みが失敗した後も内容を保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/str" as *
#import "core/test" as *
#import "std/fs" as *

fn main %impure fn void i32 \void:
    let value "先頭\x00末尾\n"
    assert is_ok fs_write "tmp//未作成/../資料_開く.txt" value
    let fd unwrap_ok fs_open_read "tmp/./資料_開く.txt"
    assert is_ok fs_close fd
    assert eq unwrap_err fs_open_write_raw_errno "tmp/資料_開く.txt/" fs_errno_inval
    assert eq unwrap_err fs_open_write_raw_errno "tmp/資料_開く.txt/." fs_errno_inval
    assert eq unwrap_err fs_open_write_raw_errno "tmp/資料_開く.txt/項目/.." fs_errno_inval
    let actual %Result str FsError fs_read "tmp/資料_開く.txt"
    assert eq unwrap_ok actual value
    let directory unwrap_ok fs_open_dir "tmp/項目/../."
    assert is_ok fs_close directory
    let root unwrap_ok fs_open_dir_raw_errno ""
    assert is_ok fs_close_raw_errno root
    0
```

## 不正なパスの操作名と errno

ファイル名の NUL と空文字には 28 を返す。ディレクトリの NUL と許可範囲外の
パスには 76 を返す。型付きのエラーは呼び出した操作を保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/str" as *
#import "core/test" as *
#import "std/fs" as *

fn verify %fn FsError fn str fn i32 unit \cause\operation\errno:
    assert eq fs_operation_name fs_error_operation &cause operation
    assert eq fs_error_to_errno cause errno

fn main %impure fn void i32 \void:
    verify unwrap_err fs_open_read "親/../../外" "OpenRead" fs_errno_notcapable
    verify unwrap_err fs_open_write "tmp/名前\x00続き" "OpenWrite" fs_errno_inval
    verify unwrap_err fs_open_with_flags "/絶対" 0 fs_right_fd_read "OpenWithFlags" fs_errno_notcapable
    verify unwrap_err fs_open_dir "親/../../外" "OpenDir" fs_errno_notcapable
    assert eq unwrap_err fs_open_read_raw_errno "" fs_errno_inval
    assert eq unwrap_err fs_open_read_raw_errno "先\x00後" fs_errno_inval
    assert eq unwrap_err fs_open_dir_raw_errno "先\x00後" fs_errno_notcapable
    assert eq unwrap_err fs_open_read_raw_errno "C:名前" fs_errno_notcapable
    assert eq unwrap_err fs_open_read_raw_errno "親\\名前" fs_errno_notcapable
    assert eq unwrap_err fs_open_with_flags_raw_errno "../名前" 0 fs_right_fd_read fs_errno_notcapable
    0
```
