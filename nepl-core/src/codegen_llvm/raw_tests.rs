use super::{emit_ll_from_module, tests::parse_module};
use alloc::format;

const I32: &str = r#"
fn choice %fn i32 i32 \a:
    #llvmir:
        define i32 @choice(i32 %a) {
        entry:
            ret i32 3
        }
"#;
const BOOL: &str = r#"
fn choice %fn bool i32 \a:
    #llvmir:
        define i32 @"choice"(i32 %a) {
        entry:
            ret i32 7
        }
"#;
const I64: &str = r#"
fn choice %fn i64 i32 \a:
    #if[target=llvm]
    #llvmir:
        define i32 @choice(i64 %a) {
        entry:
            ret i32 5
        }
"#;

#[test]
fn selected_overloads_retain_their_own_raw_definitions() {
    for defs in [[I32, BOOL, I64], [I64, BOOL, I32], [BOOL, I64, I32]] {
        let src = format!(
            "#target llvm\n#no_prelude\n#entry main\n{}\n{}",
            defs.join("\n"),
            r#"fn wide %fn void i64 \void:
    #llvmir:
        define i64 @wide() {
        entry:
            ret i64 2
        }
fn main %fn void i32 \void:
    let a %i32 choice 1
    let b %i32 choice true
    let c %i32 choice wide
    if true a if true b c
"#
        );
        let ll = emit_ll_from_module(&parse_module(&src)).unwrap();
        for (ty, abi, value) in [("i32", "i32", 3), ("bool", "i32", 7), ("i64", "i64", 5)] {
            let sym = format!("@\"choice__{ty}__i32__pure\"({abi} ");
            assert!(ll.contains(&format!("call i32 {sym}")), "{ll}");
            let (_, body) = ll.split_once(&format!("define i32 {sym}")).expect(&ll);
            let (body, _) = body.split_once('}').unwrap();
            assert!(body.contains(&format!("ret i32 {value}")), "{ll}");
        }
    }
}

#[test]
fn renaming_keeps_comments_constants_and_other_global_names() {
    let original = crate::ast::LlvmIrBlock {
        span: crate::span::Span::dummy(),
        lines: alloc::vec![
            alloc::string::String::from(r#"define i32 @"pick" (i32 %x) { ; @pick("#),
            alloc::string::String::from(r#"  %t = select i1 true, ptr @pick, ptr @pick.other"#),
            alloc::string::String::from(r#"  %u = call i32 @pick(i32 %x)"#),
            alloc::string::String::from(r#"@s = constant [6 x i8] c"@pick(""#),
        ],
    };
    let rewritten = super::rewrite_llvmir_symbol(&original, "pick", "pick__typed");
    assert_eq!(
        rewritten.lines[0],
        r#"define i32 @"pick__typed" (i32 %x) { ; @pick("#
    );
    assert_eq!(
        rewritten.lines[1],
        r#"  %t = select i1 true, ptr @"pick__typed", ptr @pick.other"#
    );
    assert_eq!(
        rewritten.lines[2],
        r#"  %u = call i32 @"pick__typed"(i32 %x)"#
    );
    assert_eq!(rewritten.lines[3], original.lines[3]);
}

#[test]
fn scalar_helpers_do_not_interpose_on_libm() {
    let src = r#"
#target llvm
#no_prelude
#entry main
fn floor %fn f64 f64 \x:
    #llvmir:
        declare double @llvm.floor.f64(double)
        define double @floor(double %x) {
        entry:
            %r = call double @llvm.floor.f64(double %x)
            ret double %r
        }
fn source %fn void f64 \void:
    #llvmir:
        define double @source() {
        entry:
            ; @floor and @"floor" are comments
            ret double 1.5
        }
fn main %fn void i32 \void:
    let x %f64 floor source
    0
"#;
    let ll = emit_ll_from_module(&parse_module(src)).unwrap();
    assert!(
        super::llvm_output_has_function(&ll, "floor__f64__f64__pure"),
        "{ll}"
    );
    assert!(!super::llvm_output_has_function(&ll, "floor"), "{ll}");
}

#[test]
fn raw_body_calls_the_explicitly_referenced_nepl_function() {
    let src = r#"
#target llvm
#no_prelude
#entry main
fn same__value %fn i32 i32 \x:
    x
fn main %fn void i32 \void:
    #llvmir:
        define i32 @main() {
        entry:
            %r = call i32 @same__value(i32 7)
            ret i32 %r
        }
"#;
    let ll = emit_ll_from_module(&parse_module(src)).unwrap();
    assert!(super::llvm_output_has_function(&ll, "same__value"), "{ll}");
    assert!(!super::llvm_output_has_function(&ll, "same"), "{ll}");
}

#[test]
fn unit_arguments_keep_their_evaluation_order_without_llvm_storage() {
    let src = r#"#target llvm
#no_prelude
#entry main
fn touch %fn i32 unit \value: unit
fn consume %fn unit fn i32 fn unit i32 \first\x\last:
    first;
    last;
    x
fn main %fn void i32 \void:
    let apply %fn unit fn i32 fn unit i32 @consume
    let x consume (touch 1) 42 (touch 2)
    apply (touch 3) x (touch 4)
"#;
    let ll = emit_ll_from_module(&parse_module(src)).unwrap();
    assert!(!ll.contains("void %p"), "{ll}");
    assert!(!ll.contains("alloca void"), "{ll}");
    assert!(ll.contains("(i32 %p1)"), "{ll}");
    let calls = ll
        .lines()
        .filter(|l| l.contains("call void") && l.contains("touch"))
        .collect::<alloc::vec::Vec<_>>();
    assert_eq!(calls.len(), 4, "{ll}");
    for (i, call) in calls.iter().enumerate() {
        assert!(call.ends_with(&format!("(i32 {})", i + 1)), "{ll}");
    }
}
