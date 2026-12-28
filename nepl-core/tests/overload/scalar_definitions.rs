//! 演算の認定とコード生成が型検査の選んだ定義を使うことを確認する。

use super::*;
use nepl_core::hir::HirModule;
use nepl_core::resource::{
    lower_hir_module, I32ArithmeticPrimitive, I32ComparisonPrimitive, ResourceCallTarget,
    ResourceOp, ResourceScalar,
};
use nepl_core::types::TypeCtx;

fn operations(module: &HirModule, types: &TypeCtx) -> Vec<Option<ResourceScalar>> {
    let ir = lower_hir_module(module, types);
    let main = ir
        .functions
        .iter()
        .find(|f| f.origin_name == "main")
        .unwrap();
    main.blocks
        .iter()
        .flat_map(|b| &b.ops)
        .filter_map(|op| match op {
            ResourceOp::Call {
                target: ResourceCallTarget::User { scalar, .. },
                ..
            } => Some(*scalar),
            _ => None,
        })
        .collect()
}

fn check(source: &str, expected: &[Option<ResourceScalar>], result: i32) {
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let checked = typecheck_src_with_target(source, target);
        let module = checked.module.unwrap();
        let mut types = checked.types;
        assert_eq!(
            operations(&module, &types),
            expected,
            "before specialization, {target:?}"
        );
        let mono = nepl_core::monomorphize::monomorphize(&mut types, module);
        assert!(mono.unresolved_trait_calls.is_empty());
        assert_eq!(
            operations(&mono.module, &types),
            expected,
            "after specialization, {target:?}"
        );
    }
    assert_eq!(run_main_i32(source), result, "{source}");
}

const DIFFERENCE: &str = r"fn add %fn i32 fn i32 i32 \x\y:
    #if[target=wasm]
    #wasm:
        local.get $x
        local.get $y
        i32.sub
    #if[target=llvm]
    #llvmir:
        define i32 @add(i32 %x, i32 %y) {
        entry:
            %out = sub i32 %x, %y
            ret i32 %out
        }";

const PREDICATE: &str = r"fn add %fn i32 fn i32 bool \x\y: false";

fn programs(body: &str) -> [String; 2] {
    [(DIFFERENCE, PREDICATE), (PREDICATE, DIFFERENCE)].map(|(first, second)| {
        format!(
            r#"#entry main
#target core
#no_prelude
#import "core/math/i32/arith" as arithmetic
{first}
{second}
fn main %fn void i32 \void:
    {body}
"#
        )
    })
}

#[test]
fn direct_calls_and_function_values_use_the_same_selected_overload() {
    let body = r"let difference %i32 add 51 9
    let rejected %bool add 51 9
    let sum arithmetic::add difference 5
    let subtract %fn i32 fn i32 i32 @add
    let test %fn i32 fn i32 bool @add
    if rejected 1 if test 51 9 2 subtract sum 5";
    for source in programs(body) {
        check(
            &source,
            &[
                Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Sub)),
                None,
                Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Add)),
            ],
            42,
        );
    }
}

#[test]
fn an_unknown_result_cannot_choose_between_the_two_add_definitions() {
    for source in programs("let unused add 51 9\n    0") {
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let errors = diagnostics_for_src_with_target(&source, target);
            let error = errors
                .iter()
                .find(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous))
                .unwrap_or_else(|| panic!("{target:?}: {errors:#?}"));
            let span = error.primary.span;
            assert_eq!(span.start as usize, source.rfind("add 51").unwrap());
            assert_eq!(&source[span.start as usize..span.end as usize], "add");
        }
    }
}

#[test]
fn a_shared_backend_representation_does_not_identify_an_operation() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/traits/copy/primitive" as *
fn and %fn i32 fn i32 i32 \x\y:
    #if[target=wasm]
    #wasm:
        local.get $x
        local.get $y
        i32.and
    #if[target=llvm]
    #llvmir:
        define i32 @and(i32 %x, i32 %y) {
        entry:
            %out = and i32 %x, %y
            ret i32 %out
        }
fn eq %fn bool fn bool bool \x\y:
    #if[target=wasm]
    #wasm:
        local.get $x
        local.get $y
        i32.eq
    #if[target=llvm]
    #llvmir:
        define i32 @eq(i32 %x, i32 %y) {
        entry:
            %bit = icmp eq i32 %x, %y
            %out = zext i1 %bit to i32
            ret i32 %out
        }
fn eq %fn i32 fn i32 bool \x\y:
    #if[target=wasm]
    #wasm:
        local.get $x
        local.get $y
        i32.lt_s
    #if[target=llvm]
    #llvmir:
        define i32 @eq(i32 %x, i32 %y) {
        entry:
            %bit = icmp slt i32 %x, %y
            %out = zext i1 %bit to i32
            ret i32 %out
        }
fn main %fn void i32 \void:
    let bits and 43 62
    let equal eq true false
    let smaller eq bits 43
    if equal 1 if smaller bits 2
"#;
    check(
        source,
        &[
            None,
            None,
            Some(ResourceScalar::Comparison(I32ComparisonPrimitive::Lt)),
        ],
        42,
    );
}
