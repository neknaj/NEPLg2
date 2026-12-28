mod harness;
use harness::run_main_i32;
use nepl_core::loader::Loader;
use nepl_core::{compile_module_with_source_map, CompileOptions, CompileTarget};
use std::fs;
use std::path::PathBuf;

// 型注釈は plan.md に従い、直後の式全体に適用する。
// NEPLg2.1 の `%T e` は、式 `e` に期待型 `T` を与える。
// 式の値を維持し、入れ子の式にも同じ規則を適用する。

#[test]
fn test_neplg21_percent_type_annot_basic() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/math" as *

fn main %fn void i32 \void:
    let a %i32 add %i32 10 %i32 20
    a
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 30);
}

#[test]
fn test_neplg21_unit_keyword_type_annotation_and_value() {
    let src = r#"
#entry main
#indent 4
#target wasm

fn main %fn void i32 \void:
    let marker %unit unit
    42
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 42);
}

#[test]
fn test_neplg21_void_marker_is_not_a_type_annotation() {
    let src = r#"
#entry main
#indent 4
#target wasm

fn main %fn void i32 \void:
    let marker %void unit
    42
"#;
    let result = nepl_core::compile_wasm(
        nepl_core::span::FileId(0),
        src,
        nepl_core::CompileOptions {
            target: None,
            verbose: false,
            profile: None,
            test_mode: false,
        },
    );
    assert!(result.is_err(), "expected void type annotation to fail");
}

#[test]
fn test_neplg21_void_marker_is_not_a_value_expression() {
    let src = r#"
#entry main
#indent 4
#target wasm

fn main %fn void i32 \void:
    void
"#;
    let result = nepl_core::compile_wasm(
        nepl_core::span::FileId(0),
        src,
        nepl_core::CompileOptions {
            target: None,
            verbose: false,
            profile: None,
            test_mode: false,
        },
    );
    assert!(result.is_err(), "expected void value expression to fail");
}

#[test]
fn test_neplg21_percent_after_normal_callee_remains_value_annotation() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/math" as *

fn bump %fn i32 i32 \x:
    add x 1

fn main %fn void i32 \void:
    bump %i32 41
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 42);
}

#[test]
fn test_neplg21_prefix_generic_type_annot() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/option" as *

fn main %fn void i32 \void:
    let opt %Option i32 some<i32> 42
    match opt:
        Option::Some v:
            v
        Option::None:
            0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 42);
}

#[test]
fn test_neplg21_prefix_generic_type_annot_forward_declared_user_type() {
    let src = r#"
#entry main
#indent 4
#target wasm
#no_prelude

fn make_later %fn void Later i32 \void:
    Later 42

struct Later<.T>:
    value %.T

fn main %fn void i32 \void:
    let later %Later i32 make_later
    42
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 42);
}

#[test]
fn test_neplg21_prefix_generic_type_annot_imported_user_type() {
    let dir = tempfile::tempdir().expect("create temporary NEPL module directory");
    let imported_path = dir.path().join("generic_box.nepl");
    fs::write(
        &imported_path,
        r#"
#indent 4
#no_prelude

pub struct ImportedBox<.T>:
    value %.T
"#,
    )
    .expect("write imported generic type module");

    let main_path = dir.path().join("main.nepl");
    fs::write(
        &main_path,
        r#"
#entry main
#indent 4
#target wasm
#no_prelude
#import "./generic_box" as *

fn main %fn void i32 \void:
    let boxed %ImportedBox i32 ImportedBox 77
    77
"#,
    )
    .expect("write entry module using imported generic type");

    let mut loader = Loader::new(test_stdlib_root());
    let loaded = loader.load(&main_path).expect("load imported generic type");
    compile_module_with_source_map(
        loaded.module,
        Some(&loaded.source_map),
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    )
    .expect("compile imported generic type");
}

#[test]
fn test_neplg21_expected_result_flows_through_generic_consumer_argument() {
    // The Vec result annotation must flow through `unwrap_ok` before `new` is
    // reduced, because `new` needs the expected `Result<Vec<i32>, E>` shape to
    // infer its generic payload type without the removed postfix type syntax.
    let src = r#"
#entry main
#indent 4
#target wasm
#import "alloc/collections/vec" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok new
    free v;
    0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 0);
}

#[test]
fn test_neplg21_block_result_flows_through_generic_consumer_argument() {
    // A block type annotation must reach the block's final expression before
    // nested calls are reduced, otherwise generic constructors inside a pipe
    // chain cannot infer the payload type that was written on the block result.
    let src = r#"
#entry main
#indent 4
#target wasm
#import "alloc/collections/vec" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v %Vec i32:
        unwrap_ok new
        |> push 1
        |> unwrap_ok
    free v;
    0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 0);
}

#[test]
fn test_neplg21_expected_result_flows_through_outer_consumer_after_inner_args() {
    // The outer expected result is checked after the inner call has collapsed
    // its own function and arguments into one value. This covers constructors
    // such as `with_capacity 2`, where using the current stack length would miss
    // the outer `unwrap_ok` result position.
    let src = r#"
#entry main
#indent 4
#target wasm
#import "alloc/collections/vec" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok with_capacity 2
    free v;
    0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 0);
}

#[test]
fn test_neplg21_block_pipe_result_flows_into_pending_segment_constructor() {
    // A leading pipe line reduces the left segment before the pipe target is
    // complete. The block result type is still the only available concrete
    // owner type, so it must be used to reduce the pending segment safely.
    let src = r#"
#entry main
#indent 4
#target wasm
#import "alloc/collections/vec" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let v %Vec i32:
        unwrap_ok with_capacity 2
        |> push 1
        |> unwrap_ok
    free v;
    0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 0);
}

#[test]
fn test_neplg21_prefix_type_arity_preload_reads_cyclic_facade_exports() {
    let dir = tempfile::tempdir().expect("create temporary NEPL entry directory");
    fs::write(
        dir.path().join("facade.nepl"),
        r#"
#indent 4
#no_prelude

pub #import "./types" as @merge
pub #import "./cycle" as @merge
"#,
    )
    .expect("write cyclic facade module");

    fs::write(
        dir.path().join("types.nepl"),
        r#"
#indent 4
#no_prelude

pub struct Vec<.T>:
    value %.T
"#,
    )
    .expect("write facade type module");

    fs::write(
        dir.path().join("cycle.nepl"),
        r#"
#indent 4
#no_prelude
#import "./facade" as v

pub struct Diag:
    items %Vec i32
"#,
    )
    .expect("write module that needs facade arity while the facade is processing");

    let main_path = dir.path().join("main.nepl");
    fs::write(
        &main_path,
        r#"
#entry main
#indent 4
#target wasm
#no_prelude
#import "./facade" as *

fn main %fn void i32 \void:
    0
"#,
    )
    .expect("write entry module importing cyclic facade");

    let mut loader = Loader::new(test_stdlib_root());
    loader
        .load(&main_path)
        .expect("load cyclic facade without losing prefix type arity hints");
}

#[test]
fn test_type_annot_basic() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    // 基本的なリテラルへの型注釈
    // 式 `123` は i32
    // `%i32` は値を保持し、リテラルの型を指定する。
    let a %i32 123

    // 式の結果をそのまま返す
    a
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 123);
}

#[test]
fn test_type_annot_nested_expr() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    // 計算式全体への型注釈
    // add 10 20 は i32 を返す
    let a %i32 add 10 20

    // 部分式への型注釈も可能
    // `%i32 10` と `%i32 20` はそれぞれ加算の引数となる。
    let b add %i32 10 %i32 20

    add a b
"#;
    // 30 + 30 = 60
    let v = run_main_i32(src);
    assert_eq!(v, 60);
}

#[test]
fn test_type_annot_on_let() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    // `let neg %bool lt n 0` の右辺全体に型注釈を適用する。
    // `lt` の引数は注釈の対象となる式に含まれる。

    let n 10

    // `%bool` は比較式 `lt n 0` の結果型を指定する。
    let neg %bool lt n 0

    if:
        neg
        then 1
        else 0
"#;
    // 10 < 0 は false なので else 0
    let v = run_main_i32(src);
    assert_eq!(v, 0);
}

#[test]
fn test_type_annot_block() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    // ブロック式全体への型注釈
    // ブロックの評価結果（最後の式の値）に対して型注釈がかかる

    let v %i32 block:
        let x 1
        let y 2
        add x y

    v
"#;
    // 1 + 2 = 3
    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn test_type_annot_nested_annot() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    // 型注釈は重ねても良い
    // `%i32 %i32 100` の値は 100 である。

    let v %i32 %i32 100
    v
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 100);
}

#[test]
fn test_type_annot_function_call() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn id %fn i32 i32 \x:
    x

fn main %impure fn void i32 \void:
    // 関数適用の結果に対する型注釈
    // `%i32 id 123` は `id` の結果に型を指定する。

    let v %i32 id 123
    v
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 123);
}

#[test]
fn test_type_annot_complex_expr() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    // 複雑な式の中での型注釈
    // `%i32 add mul %i32 2 3 %i32 4` は乗算の第 1 引数と加算の第 2 引数にも型を指定する。

    let v %i32 add mul %i32 2 3 %i32 4
    v
"#;
    // (2*3) + 4 = 10
    let v = run_main_i32(src);
    assert_eq!(v, 10);
}

#[test]
fn test_type_annot_if_expr() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    // if式全体、あるいは各ブランチへの型注釈

    let v %i32 if:
        %bool true
        then %i32 10
        else %i32 20
    v
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 10);
}

#[test]
fn test_type_annot_while_condition() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    let mut i 0
    let mut sum 0

    // while の条件式に型注釈
    while %bool lt i 3:
        do:
            set sum add sum i
            set i add i %i32 1

    sum
"#;
    // 0 + 1 + 2 = 3
    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn test_type_annot_generic_like() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    // ジェネリック型に対する型注釈
    // `%Option i32` を `some<i32> 42` に適用する。

    let opt %Option i32 some<i32> 42

    match opt:
        Option::Some v:
            v
        Option::None:
            0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 42);
}

#[test]
fn test_type_annot_deeply_nested() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    // 深くネストされた関数呼び出しと型注釈
    // `%i32 add %i32 add %i32 1 %i32 2 %i32 3` は各引数と各加算の結果に型を指定する。

    let v %i32 add %i32 add %i32 1 %i32 2 %i32 3
    v
"#;
    // (1+2)+3 = 6
    let v = run_main_i32(src);
    assert_eq!(v, 6);
}

#[test]
fn test_type_annot_mixed_with_blocks() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %impure fn void i32 \void:
    // ブロックとインラインの混在

    let v %i32 add: // 関数の引数で改行しているのは正しい インデントは各引数の先頭が+1で揃う
        %i32 block: // 型注釈付きの無名ブロックも正しい ブロックなので返り値はx
            let x 10
            x
        %i32 20
    v
"#;
    // 10 + 20 = 30
    let v = run_main_i32(src);
    assert_eq!(v, 30);
}

fn test_stdlib_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("stdlib")
}
