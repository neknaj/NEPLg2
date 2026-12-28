# 相対パスの検査と正規化

## ルートと空成分、親への移動

区切りと同じバイトを含まない UTF-8 の文字列はそのまま保持する。正規形を再び正規化しても内容は変化しない。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/path" as path
#import "core/math/bool" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    assert path::is_normalized "."
    assert not path::is_normalized ""
    assert not path::is_normalized "a//b"
    assert not path::is_normalized "a/../b"
    assert_eq "." unwrap_ok path::normalize ""
    assert_eq "." unwrap_ok path::normalize "././"
    assert_eq "." unwrap_ok path::normalize "a/./b//../.."
    assert_eq "a/b" unwrap_ok path::normalize "a//./b///"
    assert_eq "a/c" unwrap_ok path::normalize "a/b//../c"
    assert_eq ".../..x" unwrap_ok path::normalize ".../..x"
    let source "資料/./下書き/../🙂/日本語.nepl"
    let key unwrap_ok path::normalize source
    assert_eq "資料/🙂/日本語.nepl" key
    assert path::is_normalized key
    assert_eq key unwrap_ok path::normalize key
    0
```

## 不正な成分は正規化で消える位置にあっても拒否する

ルートからさらに親へ進む入力、絶対パス、ドライブ指定、区切りの混在、NUL を含む名前は `InvalidPath` になる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/path" as path
#import "alloc/fs/path" as { PathError }
#import "core/result" as *
#import "core/test" as *

fn invalid %impure fn str bool \source:
    match path::normalize source:
        Result::Ok _: false
        Result::Err error:
            match error:
                PathError::InvalidPath: true
                PathError::Storage _: false

fn main %impure fn void i32 \void:
    assert invalid "/"
    assert invalid "/資料"
    assert invalid "//server/file"
    assert invalid ".."
    assert invalid "../file"
    assert invalid "dir//./../../file"
    assert invalid "dir/../.."
    assert invalid "C:"
    assert invalid "c:file"
    assert invalid "Z:/dir/../file"
    assert invalid "dir/a:b/../file"
    assert invalid "\\\\server\\file"
    assert invalid "dir/name\\file"
    assert invalid "\x00"
    assert invalid "a\x00b/../file"
    assert invalid "資料/\x00"
    0
```

## 直上の親と末尾の名前、辞書順

親子関係は正規化済みのパスの成分境界で判定する。辞書順では同じ接頭部を持つ短い名前を先に置く。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/path" as path
#import "core/math/bool" as *
#import "core/result" as *
#import "core/test" as *

fn main %fn void i32 \void:
    assert not path::parent_is "." "."
    assert path::parent_is "a" "."
    assert path::parent_is "a/あ" "a"
    assert path::parent_is "a/あ/🙂" "a/あ"
    assert not path::parent_is "a/あ/🙂" "a"
    assert not path::parent_is "ab/x" "a"
    assert not path::parent_is "a//x" "a"
    assert not path::parent_is "a/../x" "."
    assert not path::parent_is "a/X" "A"
    assert is_err path::name "."
    assert is_err path::name "a/"
    assert_eq "文書" unwrap_ok path::name "文書"
    assert_eq "🙂" unwrap_ok path::name "a/あ/🙂"
    assert path::less "a" "ab"
    assert path::less "A" "a"
    assert path::less "あ" "い"
    assert path::less "あ" "🙂"
    assert not path::less "あ" "あ"
    assert not path::less "ab" "a"
    0
```

## OS 向けの所有バッファと errno の互換性

文字列と独立したバッファの内容は一致する。不正なパスでは正規化とバッファの構築を区別し、どちらも errno 76 を返す。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "std/fs/path" as *
#import "std/fs/error" as *
#import "alloc/string/builder" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let input "資料//a/../表"
    let normalized unwrap_ok fs_normalize_relative input
    let buffer unwrap_ok fs_normalize_relative_builder input
    assert_eq "資料/表" normalized
    assert_eq normalized unwrap_ok try_build buffer
    let root unwrap_ok fs_normalize_relative_builder ""
    assert_eq "." unwrap_ok try_build root
    assert_eq 76 unwrap_err fs_normalize_relative_raw_errno "../outside"
    assert_eq 76 unwrap_err fs_normalize_relative_raw_errno "C:file"
    let error unwrap_err fs_normalize_relative "a\x00b"
    assert_eq "NormalizePath" fs_operation_name fs_error_operation &error
    assert_eq 76 fs_error_to_errno error
    match fs_normalize_relative_builder "a\x00b":
        Result::Ok owner:
            string_builder_free owner
            1
        Result::Err failure:
            assert_eq "NormalizePathBuilder" fs_operation_name fs_error_operation &failure
            assert_eq 76 fs_error_to_errno failure
            0
```

## 文字の途中で終わる成分のエラー

文字境界の誤りには `InvalidUtf8` を返す。型付き API は原因を保持し、従来の数値 API は互換番号 12 を返す。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/fs/path/ranges" as ranges
#import "alloc/string/builder" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "std/fs/path/normalize/build" as *
#import "std/fs/path/normalize/range_stack" as *
#import "core/option" as *
#import "core/result" as *
#import "std/fs/error" as *
#import "core/test" as *

fn check_boundary %fn FsError unit \cause:
    assert_eq "NormalizePathRanges" fs_operation_name fs_error_operation &cause
    assert is_none fs_error_errno &cause
    match unwrap fs_error_std_error &cause:
        StdErrorKind::InvalidUtf8: unit
        _: test_fail "文字境界の誤りを識別できない"

fn main %impure fn void i32 \void:
    let empty %Vec i32 v::empty
    let stack unwrap_ok fs_normalize_range_push empty 0 1
    let result ranges::build "あ" &stack
    check_boundary unwrap_err fs_normalize_build_ranges_builder "あ" &stack
    check_boundary unwrap_err fs_normalize_build_ranges "あ" &stack
    assert_eq 12 unwrap_err fs_normalize_build_ranges_builder_raw_errno "あ" &stack
    let legacy fs_normalize_build_ranges_raw_errno "あ" &stack
    v::free stack
    assert_eq 12 unwrap_err legacy
    match result:
        Result::Ok owner:
            string_builder_free owner
            1
        Result::Err kind:
            match kind:
                StdErrorKind::InvalidUtf8: 0
                _: 2
```

## 終端の欠けた範囲配列を借用する場合

開始位置だけを格納した配列では終端の取得に失敗する。診断後も呼び出し側が配列を保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "std/fs/error" as *
#import "std/fs/path/normalize/build" as *

fn main %impure fn void i32 \void:
    let initial %Vec i32 v::empty
    let stack unwrap_ok v::push initial 0
    let cause unwrap_err fs_normalize_build_ranges "a" &stack
    assert_eq 12 unwrap_err fs_normalize_build_ranges_raw_errno "a" &stack
    assert_eq 0 unwrap v::get &stack 0
    v::free stack
    assert is_none fs_error_errno &cause
    match unwrap fs_error_std_error &cause:
        StdErrorKind::IndexOutOfBounds: 0
        _: 1
```
