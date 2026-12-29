use nepl_core::codegen_llvm::{emit_ll_with_options, LlvmEmitOptions, LlvmEntry};
use nepl_core::loader::Loader;
use nepl_core::{BuildProfile, CompileTarget};
use std::path::Path;

fn library(source: &str) -> String {
    let mut loader = Loader::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../stdlib"));
    let loaded = loader
        .load_inline("llvm_frame.nepl".into(), source.to_string())
        .expect("load");
    emit_ll_with_options(
        &loaded.module,
        CompileTarget::Llvm,
        BuildProfile::Release,
        LlvmEmitOptions { entry: LlvmEntry::Library, ..Default::default() },
        Some(&loaded.source_map),
    )
    .expect("LLVM lowering")
}

fn function<'a>(ir: &'a str, name: &str) -> &'a str {
    let symbol = format!("@\"{name}__");
    ir.split("define ")
        .find(|s| s.lines().next().is_some_and(|l| l.contains(&symbol)))
        .and_then(|s| s.split_once("\n}").map(|(body, _)| body))
        .unwrap_or_else(|| panic!("missing {name}"))
}

const REPEATED: &str = r#"#target llvm
#entry count
#no_prelude
#import "core/mem/allocator" as *
#import "core/field" as field
#import "core/math/i32" as *

struct Cell:
    value %i32

fn make %fn i32 Cell \n:
    Cell n

fn apply %fn fn i32 Cell fn i32 Cell \f\n:
    f n

fn descend %fn i32 Cell \n:
    if eq n 0:
        then: apply @make 42
        else: descend sub n 1

pub fn count %fn i32 i32 \n:
    let mut i 0
    let mut total 0
    while lt i n:
        do:
            let sample descend 2
            set total add total field::get sample "value"
            set i add i 1
    total
"#;

/// 戻り値を呼び出し元に保存してから解放する。暗黙に必要な解放関数も
/// 到達集合に含め、呼び出し元の反復内には領域の確保を残さない。
#[test]
fn recursive_and_indirect_calls_receive_distinct_caller_owned_outputs() {
    let source = REPEATED
        .replace(
            "fn descend",
            "fn other %fn i32 Cell \\n: Cell add n 1\n\nfn descend",
        )
        .replace("if eq n 0:", "if lt n 2:")
        .replace("apply @make 42", "apply if eq n 1 @make @other 42");
    let ir = library(&source);
    let caller = function(&ir, "count");
    assert!(!caller.contains("%nepl.result"), "{caller}");
    let (before, body) = caller.split_once("while_cond_").unwrap();
    assert_eq!(before.matches("%nepl.frame = call i32").count(), 1, "{caller}");
    assert!(!body.contains("call i32 @\"__nepl_rt_alloc"), "{body}");
    assert_eq!(body.matches("call void @\"__nepl_rt_dealloc").count(), 1, "{body}");
    assert!(function(&ir, "apply").contains("calli_case_"));
    let make = function(&ir, "make");
    assert!(make.contains("ret i32 %nepl.result"), "{make}");
    assert!(!make.contains("%nepl.frame") && !make.contains("store i8"), "{make}");
    for name in ["apply", "descend"] {
        let body = function(&ir, name);
        assert!(body.lines().next().unwrap().contains("i32 %nepl.result"), "{body}");
        let copy = body.rfind("store i8").expect("result copied to the caller");
        let release = body.find("call void @\"__nepl_rt_dealloc").expect("release");
        let ret = body.find("ret i32 %nepl.result").expect("return caller storage");
        assert!(copy < release && release < ret, "{body}");
    }
}

/// 呼び出し先が確定すると、直接呼び出しでも呼び出し元の領域を使用する。
#[test]
fn specialized_calls_forward_caller_owned_outputs() {
    let ir = library(REPEATED);
    let apply = function(&ir, "apply");
    assert!(!apply.contains("calli_case_"), "{apply}");
    assert!(apply.contains("call i32 @\"make__"), "{apply}");
    for name in ["make", "apply", "descend"] {
        let body = function(&ir, name);
        assert!(body.lines().next().unwrap().contains("i32 %nepl.result"), "{body}");
        assert!(body.contains("ret i32 %nepl.result"), "{body}");
    }
}

#[test]
fn exported_values_and_user_allocators_keep_their_original_abi() {
    let exported = REPEATED.replace("#entry count", "#entry make")
        .replace("fn make %fn", "pub fn make %fn");
    let ir = library(&exported);
    assert!(!function(&ir, "make").contains("%nepl.result"));
    assert!(!ir.contains("%nepl.frame"));
    let untrusted = REPEATED.replace(
        "#import \"core/mem/allocator\" as *",
        "fn alloc_raw %fn i32 i32 \\_: 32\nfn dealloc_raw %fn i32 fn i32 unit \\_\\_: unit",
    );
    let ir = library(&untrusted);
    assert!(!ir.contains("%nepl.result"));
    assert!(!ir.contains("%nepl.frame"));
}

/// 可変変数の格納先を次の反復で上書きすると、保存した値も書き換わる。
/// 寿命の異なる値を同じ一時領域へ置かない。
#[test]
fn carried_values_do_not_alias_the_next_iteration() {
    let source = r#"#target llvm
#entry run
#no_prelude
#import "core/mem/allocator" as *
#import "core/field" as field
#import "core/math/i32" as *
#import "core/traits/copy" as *

struct Pair:
    left %i32
    right %i32

impl Clone for Pair:
    fn clone %fn &Pair Pair \p: *p
impl Copy for Pair:
    fn copy_mark %fn Pair Pair \p: p

pub fn run %fn i32 i32 \n:
    let mut current Pair 1 2
    let original current
    field::put current "left" 7
    let borrowed %i32 *field::get_ref &current "left"
    let mut previous Pair 3 4
    let mut i 0
    while lt i n:
        do:
            set previous current
            set current Pair i i
            set i add i 1
    add add field::get original "left" borrowed field::get previous "left"
"#;
    let ir = library(source);
    let body = function(&ir, "run");
    assert_eq!(body.matches("%nepl.frame = call i32").count(), 1, "{body}");
    let (_, loop_body) = body.split_once("while_cond_").unwrap();
    assert!(!loop_body.contains("call i32 @\"__nepl_rt_alloc"), "{body}");
    assert_eq!(loop_body.matches("call void @\"__nepl_rt_dealloc").count(), 1, "{body}");
}

#[test]
fn borrowed_results_keep_the_source_lifetime_and_existing_signature() {
    let source = r#"#target llvm
#entry inspect
#no_prelude
#import "core/mem/allocator" as *
#import "core/field" as field

struct Number:
    value %i32

struct View:
    source %&Number

fn view %fn &Number View \source:
    View source

pub fn inspect %fn i32 i32 \value:
    let number Number value
    let item view &number
    let source %&Number field::get item "source"
    *field::get_ref source "value"
"#;
    let ir = library(source);
    let body = function(&ir, "view");
    assert!(!body.contains("%nepl.result") && !body.contains("%nepl.frame"), "{body}");
}

/// 分岐の返値と列挙子の payload は呼び出し側が予約した別々の位置を使う。
#[test]
fn nested_constructors_use_their_final_offsets_on_each_returning_branch() {
    let ir = library(r#"#target llvm
#entry sample
#no_prelude
#import "core/mem/allocator" as *
#import "core/field" as field

struct Number:
    value %i32

enum Reading:
    Current %Number
    Previous %Number

fn select_reading %fn bool Reading \current:
    if current:
        then: Reading::Current Number 37
        else: Reading::Previous Number 42

pub fn sample %fn bool i32 \current:
    match select_reading current:
        Reading::Current item: field::get item "value"
        Reading::Previous item: field::get item "value"
"#);
    let body = function(&ir, "select_reading");
    assert!(body.contains("i32 %nepl.result"), "{body}");
    assert!(!body.contains("%nepl.frame"), "{body}");
    assert!(body.contains("store i32 37,") && body.contains("store i32 42,"), "{body}");
    assert_eq!(body.matches("add i32 %nepl.result, 4").count(), 2, "{body}");
}
