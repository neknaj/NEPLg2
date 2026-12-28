# ファイル操作の型と所有権

## 戻り値と引数から読み書きの実装を選択する

`fs_read` は関数の戻り値、関数値の型、パイプ全体の期待型から読み込み形式を選択する。
`fs_write` は第 2 引数の型に従う。文字列とバイト列の両方で、NUL と改行を含む UTF-8 を保存する。

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/io" as *
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/str" as *
#import "core/test" as *
#import "std/fs" as *

fn read_source %impure fn str Result str FsError \path:
    fs_read path

fn main %impure fn void i32 \void:
    let source "tmp/fs_overload_source.txt"
    let copy "tmp/fs_overload_copy.bin"
    let value "前\x00後\n"
    let save %impure fn str impure fn str Result unit FsError fs_write
    let load %impure fn str Result ByteBuf FsError fs_read
    assert is_ok save source value
    let bytes unwrap_ok load source
    assert eq len &bytes 8
    assert is_ok fs_write copy bytes
    let restored %Result str FsError copy |> fs_read
    assert eq unwrap_ok restored value
    assert eq unwrap_ok read_source copy value
    assert eq unwrap_ok fs_read_checked copy value
    0
```

## エラー番号への変換と成功値の保持

成功時の文字列とバイト列は `fs_read` と同じである。ファイルを開けない場合は、`FsError` に記録したエラー番号と `fs_read_errno` の結果を照合する。

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#no_prelude
#import "alloc/io" as *
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/str" as *
#import "core/test" as *
#import "std/fs" as *

fn main %impure fn void i32 \void:
    let path "tmp/fs_errno_source.txt"
    let copy "tmp/fs_errno_copy.bin"
    let missing "__missing_fs_overload_fixture__.txt"
    assert is_ok fs_write_errno path "あ\x00い"
    let bytes unwrap_ok %Result ByteBuf i32 fs_read_errno path
    assert is_ok fs_write_errno copy bytes
    assert eq unwrap_ok %Result str i32 fs_read_errno copy "あ\x00い"
    let error unwrap_err %Result str FsError fs_read missing
    let errno unwrap_err %Result str i32 fs_read_errno missing
    assert eq fs_error_to_errno error errno
    0
```

## パスだけでは文字列とバイト列を区別できない

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target std
#import "std/fs" as *

fn main %impure fn void i32 \void:
    let contents fs_read "tests/fixtures/fs/read_sample.txt"
    0
```

## 異なるエラー型を要求した場合は拒否する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target std
#import "core/result" as *
#import "std/fs" as *

fn main %impure fn void i32 \void:
    let value %Result str FsError fs_read_errno "tests/fixtures/fs/read_sample.txt"
    if is_ok value 0 1
```

## 真偽値の直接書き込みを拒否する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target std
#import "core/result" as *
#import "std/fs" as *

fn main %impure fn void i32 \void:
    let value fs_write "tmp/fs_invalid_type.txt" true
    if is_ok value 0 1
```

## 書き込みに渡したバッファの再解放を拒否する

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target std
#import "alloc/io" as *
#import "core/result" as *
#import "std/fs" as *

fn main %impure fn void i32 \void:
    let data unwrap_ok from_str "content"
    let _ fs_write "tmp/fs_reused_buffer.bin" data
    free data
    0
```
