# セルフホストに必要な標準ライブラリの操作

コンパイラがソースを読み込み、識別子を検索し、診断文とバイト列を構築する際の操作を検査する。

## ファイルが存在しないときに `FsError` を返す

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"selfhost_req_file_io\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"missing file returns err\" expected=\"true\" actual=\"true\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std
#import "std/fs" as *
#import "core/result" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let path "__definitely_missing_selfhost_req_file__.txt"
    let res %Result str FsError path |> fs_read_to_string
    let ok match res:
        Result::Ok _:
            false
        Result::Err _:
            true
    let report:
        test_report_new "selfhost_req_file_io"
        |> test_report_push assert "missing file returns err" ok
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## バイト列から符号を拡張せずに数値を取り出す

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"selfhost_req_byte_manipulation\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"first byte as i32\" expected=\"222\" actual=\"222\" message=\"\"\n"
```neplg2

#entry main
#indent 4
#target std
#import "alloc/collections/vec" as *
#import "core/cast" as *
#import "core/option" as *
#import "core/result" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let first %u8 cast 0xDE
    let second %u8 cast 0xAD
    let buf %Vec u8:
        new |> unwrap_ok
        |> push first |> unwrap_ok
        |> push second |> unwrap_ok
    let actual %i32 match get &buf 0:
        Option::Some byte:
            cast byte
        Option::None:
            0
    free buf
    let report:
        test_report_new "selfhost_req_byte_manipulation"
        |> test_report_push assert_eq_i32 "first byte as i32" 222 actual
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## 関数宣言から名前を抽出する

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"selfhost_req_string_utils\" count=1 failed=0\nassertion index=0 status=ok kind=str_eq label=\"function name\" expected=\"main\" actual=\"main\" message=\"\"\n"
```neplg2

#entry main
#indent 4
#target std
#import "alloc/string" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as *
#import "core/option" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let source "  fn main(a: i32)  " |> str_trim
    let actual match source |> find "(":
        Option::Some start:
            if and str_starts_with source "fn " gt start 3:
                then:
                    source |> str_slice 3 start
                else:
                    ""
        Option::None:
            ""
    let report:
        test_report_new "selfhost_req_string_utils"
        |> test_report_push assert_str_eq "function name" "main" actual
    let shown test_report_print_stdout report
    test_report_exit_code shown

```

## 文字列のキーで値を検索する

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"selfhost_req_string_map\" count=1 failed=0\nassertion index=0 status=ok kind=eq_i32 label=\"hash map string key value\" expected=\"10\" actual=\"10\" message=\"\"\n"
```neplg2

#entry main
#indent 4
#target std
#import "alloc/collections/hashmap" as *
#import "core/traits/hash" as *
#import "core/option" as *
#import "core/result" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let map %HashMap str i32 DefaultHash32:
        DefaultHash32 |> new |> unwrap_ok
        |> insert "foo" 10 |> unwrap_ok
        |> insert "bar" 20 |> unwrap_ok
    let got match get &map "foo":
        Option::Some value:
            value
        Option::None:
            0
    free map
    let report:
        test_report_new "selfhost_req_string_map"
        |> test_report_push assert_eq_i32 "hash map string key value" 10 got
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## 数値と文字列を連結して診断文を構築する

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"selfhost_req_string_builder\" count=1 failed=0\nassertion index=0 status=ok kind=str_eq label=\"builder text\" expected=\"Error: 404 Not Found\" actual=\"Error: 404 Not Found\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std
#import "alloc/string" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let actual:
        string_builder_new
        |> sb_append "Error: "
        |> sb_append_i32 404
        |> sb_append " Not Found"
        |> sb_build
    let report:
        test_report_new "selfhost_req_string_builder"
        |> test_report_push assert_str_eq "builder text" "Error: 404 Not Found" actual
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## ハッシュ値が一致する異なる座標を区別する

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"selfhost_req_trait_extensions\" count=2 failed=0\nassertion index=0 status=ok kind=str_eq label=\"first key\" expected=\"Start\" actual=\"Start\" message=\"\"\nassertion index=1 status=ok kind=str_eq label=\"second key\" expected=\"Other\" actual=\"Other\" message=\"\"\n"
```neplg2

#entry main
#indent 4
#target std
#import "alloc/collections/hashmap" as *
#import "core/traits/hash" as *
#import "core/option" as *
#import "core/result" as *
#import "core/field" as field
#import "core/traits/copy" as *
#import "core/traits/hash_key" as *
#import "core/math" as *
#import "std/test" as *

struct Point:
    x %i32
    y %i32

impl HashKey for Point:
    fn eq %fn Point fn Point bool \a\b:
        let ax field::get a "x"
        let ay field::get a "y"
        let bx field::get b "x"
        let by field::get b "y"
        and eq ax bx eq ay by

    fn hash32 %fn Point i32 \self:
        xor field::get self "x" field::get self "y"

impl Clone for Point:
    fn clone %fn &Point Point \self:
        *self

impl Copy for Point:
    fn copy_mark %fn Point Point \self:
        self

fn main %impure fn void i32 \void:
    let map %HashMap Point str DefaultHash32:
        DefaultHash32 |> new |> unwrap_ok
        |> insert (Point 10 20) "Start" |> unwrap_ok
        |> insert (Point 20 10) "Other" |> unwrap_ok
    let first get &map (Point 10 20) |> unwrap_or ""
    let second get &map (Point 20 10) |> unwrap_or ""
    free map
    let report:
        test_report_new "selfhost_req_trait_extensions"
        |> test_report_push assert_str_eq "first key" "Start" first
        |> test_report_push assert_str_eq "second key" "Other" second
    let shown test_report_print_stdout report
    test_report_exit_code shown
```
