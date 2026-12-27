mod harness;
use harness::run_main_i32;

#[test]
fn string_len_literal_returns_3() {
    let src = r#"
#entry main
#indent 4
#import "alloc/string" as *

fn main %fn void i32 \void:
    len "abc"
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn string_from_i32_len_matches_digits() {
    let src = r#"
#entry main
#indent 4
#import "alloc/string" as *

fn main %fn void i32 \void:
    1234 |> from_i32 |> len
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 4);
}

#[test]
fn string_from_to_roundtrip() {
    let src = r#"
#entry main
#indent 4
#target core
#import "alloc/string/integer/format" as *
#import "alloc/string/integer/parse" as *
#import "core/result" as *
#import "core/test" as *

fn roundtrip %fn i32 unit \value:
    let restored value |> from_i32 |> to_i32 |> unwrap_ok
    assert_eq value restored

fn main %fn void i32 \void:
    roundtrip 0
    roundtrip 5
    roundtrip 42
    roundtrip -42
    roundtrip -2147483648
    roundtrip 2147483647
    0
"#;

    assert_eq!(run_main_i32(src), 0);
}
