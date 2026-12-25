//! セルフホスト用の入出力とデータ操作を検査する。
//! ファイル操作には WASI を使い、それ以外はホスト関数を持たない Wasm で実行する。

mod harness;
use harness::{run_main_i32, run_main_wasi_i32};

#[test]
fn test_req_file_io() {
    let src = r#"
#entry main
#indent 4
#target std
#import "std/fs" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let path "__definitely_missing_selfhost_req_file__.txt"
    let res %Result str FsError path |> fs_read_to_string
    match res:
        Result::Ok _:
            1
        Result::Err _:
            0
"#;
    assert_eq!(run_main_wasi_i32(src), 0);
}

#[test]
fn test_req_byte_manipulation() {
    let src = r#"
#entry main
#indent 4
#target core
#import "alloc/collections/vec" as *
#import "core/cast" as *
#import "core/math/i32/arith" as *
#import "core/option" as *
#import "core/result" as *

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
    let low %i32 match get &buf 1:
        Option::Some byte:
            cast byte
        Option::None:
            0
    free buf
    add mul actual 256 low
"#;
    assert_eq!(run_main_i32(src), 0xDEAD);
}

#[test]
fn test_req_string_utils() {
    let src = r#"
#entry main
#indent 4
#target core
#import "alloc/string" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as *
#import "core/option" as *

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
    if str_eq actual "main" then 0 else 1
"#;
    assert_eq!(run_main_i32(src), 0);
}

#[test]
fn test_req_string_map() {
    let src = r#"
#entry main
#indent 4
#target core
#import "alloc/collections/hashmap" as *
#import "core/traits/hash" as *
#import "core/option" as *
#import "core/result" as *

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
    got
"#;
    assert_eq!(run_main_i32(src), 10);
}

#[test]
fn test_req_string_builder() {
    let src = r#"
#entry main
#indent 4
#target core
#import "alloc/string" as *

fn main %impure fn void i32 \void:
    let message:
        string_builder_new
        |> sb_append "Error: "
        |> sb_append_i32 404
        |> sb_append " Not Found"
        |> sb_build
    if str_eq message "Error: 404 Not Found" then len message else 0
"#;
    assert_eq!(run_main_i32(src), 20);
}

#[test]
fn test_req_trait_extensions() {
    let src = r#"
#entry main
#indent 4
#target core
#import "alloc/collections/hashmap" as *
#import "core/traits/hash" as *
#import "core/option" as *
#import "core/result" as *
#import "core/field" as field
#import "core/traits/copy" as *
#import "core/traits/hash_key" as *
#import "core/math" as *
#import "alloc/string/search" as *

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
    if and str_eq first "Start" str_eq second "Other" then 0 else 1
"#;
    assert_eq!(run_main_i32(src), 0);
}
