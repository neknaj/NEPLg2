//! 定義の選択、型引数の対応、空の転送で実際に評価される分岐の検査。

use super::*;
use nepl_core::loader::LoaderError;

fn call_values(hir: &HirModule, types: &TypeCtx) -> Vec<ResourceExprKind> {
    let resource = lower_hir_module(hir, types);
    let main = resource.functions.iter().find(|f| f.origin_name == "main").unwrap();
    let mut values = Vec::new();
    for block in &main.blocks {
        for (idx, op) in block.ops.iter().enumerate() {
            let ResourceOp::Call { output, .. } = op else { continue };
            let value = block.ops[idx + 1..].iter().find_map(|op| match op {
                ResourceOp::Expr { kind, output: result, .. } if result == output => Some(*kind),
                _ => None,
            });
            values.push(value.expect("result of a direct call"));
        }
    }
    values
}

fn check_layout_calls(source: &str, expected: &[ResourceExprKind]) {
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let (hir, mut types) = typecheck_resource_source_with_target(source, target);
        assert_eq!(call_values(&hir, &types), expected, "generic HIR, {target:?}");
        let mono = nepl_core::monomorphize::monomorphize(&mut types, hir);
        assert!(mono.unresolved_trait_calls.is_empty(), "{:?}", mono.unresolved_trait_calls);
        assert_eq!(call_values(&mono.module, &types), expected, "specialized HIR, {target:?}");
    }
}

#[test]
fn layout_names_cannot_make_user_calls_constant() {
    let source = r#"
#entry main
#target core
#no_prelude

fn size_of <.T> %fn void i32 \void:
    31

fn align_of <.T> %fn void i32 \void:
    23

fn main %fn void i32 \void:
    let n size_of %i32
    align_of %u8
"#;
    check_layout_calls(source, &[ResourceExprKind::Call, ResourceExprKind::Call]);
}

#[test]
fn layout_uses_the_operation_and_type_argument_in_the_body() {
    let source = r#"
#entry main
#target core
#no_prelude

struct Pair:
    left %i32
    right %i32

fn size_of <.T> %fn void i32 \void:
    #intrinsic "align_of" <.T>

fn align_of <.T> %fn void i32 \void:
    #intrinsic "size_of" <Pair>

fn selected <.T, .U> %fn void i32 \void:
    #intrinsic "size_of" <.U>

fn main %fn void i32 \void:
    let n size_of %Pair
    let a align_of %u8
    selected<u8,Pair>
"#;
    check_layout_calls(source, &[4, 8, 8].map(ResourceExprKind::LiteralI32));
}

#[test]
fn address_offsets_use_i32_results_in_arguments_and_return_expressions() {
    use ResourceOffset::{Known, Unknown};

    for (expression, argument, expected) in [
        ("add n 1", i32::MAX, Unknown),
        ("sub n 1", i32::MIN, Known(2_147_483_647)),
        ("mul n 65536", 65536, Known(0)),
        ("mul n 4", 1_073_741_825, Known(4)),
        ("mul mul n n 4", i32::MAX, Known(4)),
        ("mul n base", 0, Known(0)),
        ("mul base n", 0, Known(0)),
    ] {
        let actual = expression.replace('n', &argument.to_string());
        let program = format!(
            r#"#entry main
#target core
#no_prelude
#import "core/math/i32/arith" as *
#import "core/traits/copy/primitive" as *

fn displaced %fn i32 fn i32 i32 \base\n:
    add base {expression}

fn shifted %fn i32 fn i32 i32 \base\n:
    add {expression} base

fn main %fn i32 i32 \base:
    let direct add base {actual}
    let commuted add {actual} base
    let first displaced base {argument}
    shifted base {argument}
"#
        );
        let calls = [
            program.rfind("add base").unwrap(),
            program.rfind(&format!("add {actual} base")).unwrap(),
            program.rfind("displaced base").unwrap(),
            program.rfind("shifted base").unwrap(),
        ];
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let (hir, types) = monomorphize_resource_source_with_target(&program, target);
            let ir = lower_hir_module(&hir, &types);
            let main = ir.functions.iter().find(|f| f.origin_name == "main").unwrap();
            let offsets: Vec<_> = main.blocks.iter().flat_map(|block| &block.ops)
                .filter_map(|op| match op {
                    ResourceOp::RawAddressView { source, kind: RawAddressViewKind::Offset, span, .. }
                        if calls.contains(&(span.start as usize)) => source.projections.last(),
                    _ => None,
                })
                .collect();
            let projection = PlaceProjection::StorageOffset(expected.clone());
            assert_eq!(offsets, [&projection; 4], "{target:?}\n{program}\n{}", ir.dump_text());
        }
    }
}

#[test]
fn byte_reads_use_the_same_range_for_each_grouping_of_index_and_header() {
    for expression in [
        "add address s add 4 idx",
        "add address s add idx 4",
        "add add address s 4 idx",
        "add add address s idx 4",
    ] {
        let program = format!(r#"#entry main
#target core
#no_prelude
#import "core/math/i32/arith" as *
#import "core/mem/raw" as raw

fn address %fn str i32 \s:
    #intrinsic "str_addr" s

fn read %fn str fn i32 i32 \s\idx:
    raw::load_u8 {expression}

fn main %fn void i32 \void:
    let htext "ab"
    let _ read htext 0
    let _ read htext 1
    let _ read htext -1
    let _ read htext 2
    read htext 2147483647
"#);
        assert_byte_read_diagnostics(&program, &["read htext -1", "read htext 2\n", "read htext 2147483647"]);
    }
}

#[test]
fn shifted_and_scaled_reads_cannot_reuse_the_first_loop_index() {
    let program = r#"#entry main
#target core
#no_prelude
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/mem/raw" as raw

fn address %fn str i32 \s:
    #intrinsic "str_addr" s

fn grouped %fn str fn i32 i32 \s\idx:
    raw::load_u8 add address s add 4 idx

fn trailing %fn str fn i32 i32 \s\idx:
    raw::load_u8 add add address s idx 4

fn doubled %fn str fn i32 i32 \s\idx:
    raw::load_u8 add add address s 4 mul 2 idx

fn shifted %fn str fn i32 i32 \s\idx:
    let lower -4
    raw::load_u8 add address s sub idx lower

fn main %fn void i32 \void:
    let htext "ab"
    let mut i 0
    while lt i 3:
        do:
            let _ grouped htext 1
            let _ trailing htext 1
            let _ doubled htext 0
            let _ shifted htext 1
            let _ grouped htext i
            let _ trailing htext i
            let _ doubled htext i
            let _ shifted htext i
            set i add i 1
    0
"#;
    let indexed = ["grouped htext i", "trailing htext i", "doubled htext i", "shifted htext i"];
    assert_byte_read_diagnostics(program, &indexed);
    let two = program.replace("while lt i 3", "while lt i 2");
    assert_byte_read_diagnostics(&two, &["doubled htext i"]);
    assert_byte_read_diagnostics(&two.replace("\"ab\"", "\"abc\""), &[]);
    let reversed = two.replace("while lt i 2", "while gt 2 i");
    assert_byte_read_diagnostics(&reversed, &["doubled htext i"]);
    let computed = two.replace("while lt i 2", "while lt sub i 1 2");
    assert_byte_read_diagnostics(&computed, &indexed);
    let negative = two.replace("let mut i 0", "let mut i -1");
    assert_byte_read_diagnostics(&negative, &indexed);
    let advanced = two.replace("            set i add i 1\n", "")
        .replace("        do:\n", "        do:\n            set i add i 1\n");
    assert_byte_read_diagnostics(&advanced, &indexed);
    let overflow = program.replace("while lt i 3", "while lt i 2147483647");
    assert_byte_read_diagnostics(&overflow, &indexed);
}

fn assert_byte_read_diagnostics(program: &str, calls: &[&str]) {
    let expected: Vec<_> = calls.iter().map(|call| program.find(*call).unwrap()).collect();
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let (hir, types) = monomorphize_resource_source_with_target(program, target);
        let ir = lower_hir_module(&hir, &types);
        let report = check_resource_initialized_moves(&ir, &types);
        let mut rejected = Vec::new();
        for diagnostic in &report.diagnostics {
            match diagnostic {
                ResourceCheckDiagnostic::CellUnavailable {
                    operation: ResourceCheckOperation::RawMemoryLoadCell,
                    state: CellState::Uninit,
                    span,
                    ..
                } if span.file_id == FileId(0) => rejected.push(span.start as usize),
                other => panic!("{target:?} {program}: {other:#?}"),
            }
        }
        rejected.sort_unstable();
        assert_eq!(rejected, expected, "{target:?} {program}");
    }
}

const BULK: &str = include_str!("../../../stdlib/core/mem/pointer/bulk.nepl");

fn zero_transfer_facts(bulk: &str, target: CompileTarget) -> Vec<(RawMemoryOp, bool)> {
    let source = r#"
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *

fn main %fn MemPtr u8 fn MemPtr u8 Result unit str \dst\src:
    let copied mem_copy dst src 0
    mem_move dst src 0
"#;
    let (hir, types) = typecheck_with_bulk(source, bulk, target);
    let resource = lower_hir_module(&hir, &types);
    let main = resource.functions.iter().find(|f| f.origin_name == "main").unwrap();
    main.blocks.iter().flat_map(|block| &block.ops).filter_map(|op| match op {
        ResourceOp::Call { effect: EffectOp::UnsafeMemory { operation }, args, .. } => {
            Some((*operation, args[2].root == PlaceRoot::I32Constant(0)))
        }
        _ => None,
    }).collect()
}

#[test]
fn empty_transfer_requires_a_verified_path_before_any_memory_access() {
    use RawMemoryOp::{BulkCopy, BulkMove};

    let other_guard = BULK.replace("eq count 0", "eq count 1");
    let read_first = BULK.replacen(
        "let src_raw %i32 mem_ptr_addr src;",
        "let src_raw %i32 mem_ptr_addr src;\n    mem_copy dst_raw src_raw 1",
        1,
    );
    assert_ne!(other_guard, BULK);
    assert_ne!(read_first, BULK);
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        assert_eq!(zero_transfer_facts(BULK, target), [(BulkCopy, true), (BulkMove, true)]);
        assert_eq!(zero_transfer_facts(&other_guard, target), [(BulkCopy, false), (BulkMove, false)]);
        assert_eq!(zero_transfer_facts(&read_first, target), [(BulkCopy, false), (BulkMove, true)]);
    }
}

fn typecheck_with_bulk(source: &str, bulk: &str, target: CompileTarget) -> (HirModule, TypeCtx) {
    let loaded = Loader::new(stdlib_root())
        .load_inline_with_provider(PathBuf::from("bulk.nepl"), source.to_string(), &mut |path| {
            if path.ends_with("core/mem/pointer/bulk.nepl") {
                Ok(bulk.to_string())
            } else {
                std::fs::read_to_string(path).map_err(|e| LoaderError::Io(format!("{path:?} {e}")))
            }
        })
        .expect("load the selected transfer definitions");
    let checked = nepl_core::typecheck::typecheck(
        &loaded.module, target, BuildProfile::Debug, Some(&loaded.source_map),
    );
    let hir = checked.module.unwrap_or_else(|| panic!("{:?}", checked.diagnostics));
    assert!(
        checked.diagnostics.iter().all(|d| !matches!(d.severity, Severity::Error)),
        "{:#?}", checked.diagnostics
    );
    (hir, checked.types)
}

fn transfer_source(operation: &str, before: &str) -> String {
    format!(
        r#"#entry main
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let region %RegionToken i32 unwrap_ok alloc_region 4
    let src region_ptr &region
    let second %MemPtr i32 unwrap_ok region_ptr_at &region 4
    let dst %MemPtr i32 unwrap_ok region_ptr_at &region 8
    let last %MemPtr i32 unwrap_ok region_ptr_at &region 12
    unwrap_ok store src 21
    {before}
    unwrap_ok {operation} dst src 2
    let value unwrap load last
    unwrap_ok dealloc_region region
    value
"#
    )
}

fn assert_last_cell(report: &ResourceCheckReport, readable: bool) {
    if readable {
        assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
    } else {
        assert!(
            matches!(report.diagnostics.as_slice(), [
                ResourceCheckDiagnostic::CellUnavailable {
                    function,
                    operation: ResourceCheckOperation::RawMemoryLoadCell,
                    state: CellState::Uninit,
                    ..
                }
            ] if function.starts_with("main__")),
            "{:#?}", report.diagnostics
        );
    }
}

#[test]
fn checked_bulk_uses_the_actual_byte_count_and_every_success_path() {
    use nepl_core::resource::{
        check_resource_initialized_moves_with_summary_cache, ResourceSummaryValueCache,
        ResourceSummaryValueCacheContext,
    };

    let short = BULK.replace("mul count width", "1");
    let wrong_op = BULK.replace("mul count width", "add count width");
    let fixed = BULK.replace("mul count width", "8");
    let mut duplicate = BULK.to_owned();
    let mut no_op = BULK.to_owned();
    for name in ["mem_copy", "mem_move"] {
        let call = format!("{name} dst_raw src_raw mul count width");
        let one = format!("{name} dst_raw src_raw 1");
        duplicate = duplicate.replace(&call, &format!("{one}\n                                            {one}"));
        no_op = no_op.replace(&call, "unit");
    }
    let skipped = BULK.replace("eq count 0", "eq count 2");
    let wrong_width = BULK.replace("let width size_of %.T", "let width size_of %u8");
    let reversed = BULK.replace("dst_raw src_raw mul count width", "src_raw dst_raw mul count width");
    let commuted = BULK.replace("mul count width", "mul width count");
    for alternative in [
        &short, &skipped, &wrong_width, &reversed, &commuted, &wrong_op, &fixed, &duplicate, &no_op,
    ] {
        assert_ne!(alternative.as_str(), BULK);
    }
    for (target, operation) in [(CompileTarget::Wasm, "mem_copy"), (CompileTarget::Llvm, "mem_move")] {
        let mut cache = ResourceSummaryValueCache::new();
        let initialized = "unwrap_ok store second 39";
        for (bulk, before, readable) in [
            (BULK, initialized, true),
            (&short, initialized, false),
            (&skipped, initialized, false),
            (&wrong_width, initialized, false),
            (&wrong_op, initialized, false),
            (&reversed, initialized, false),
            (&duplicate, initialized, false),
            (&no_op, initialized, false),
            (&fixed, "unwrap_ok store last 71", false),
            (&fixed, "let stale store last 71", false),
            (&commuted, initialized, true),
            (BULK, initialized, true),
        ] {
            let mut source = transfer_source(operation, before);
            if before.starts_with("let stale") {
                source = source.replace("let value", "unwrap_ok stale\n    let value");
            }
            let (module, mut types) = typecheck_with_bulk(&source, bulk, target);
            let mono = nepl_core::monomorphize::monomorphize(&mut types, module);
            assert!(mono.unresolved_trait_calls.is_empty(), "{:?}", mono.unresolved_trait_calls);
            let resource = lower_hir_module(&mono.module, &types);
            let mut context = ResourceSummaryValueCacheContext::new(7);
            for function in &resource.functions {
                context.insert_source_policy_hash(function.span.file_id, 1);
            }
            let cached = check_resource_initialized_moves_with_summary_cache(
                &resource, &types, &mut cache, &context,
            );
            let fresh = check_resource_initialized_moves(&resource, &types);
            assert_eq!(cached.diagnostics, fresh.diagnostics, "{operation}, {target:?}");
            assert_last_cell(&fresh, readable);
        }
    }
}

#[test]
fn only_unchanged_forwarding_transfers_initialization() {
    for (call, readable) in [
        ("mem_copy dst src count", true),
        ("mem_move dst src count", true),
        ("mem_copy dst src 1", false),
        ("mem_copy src dst count", false),
        ("Result::Ok unit", false),
    ] {
        let source = transfer_source("relay", "unwrap_ok store second 39").replace(
            "fn main ",
            &format!(
                r#"fn relay %fn MemPtr i32 fn MemPtr i32 fn i32 Result unit str \dst\src\count:
    forward dst src count

fn forward %fn MemPtr i32 fn MemPtr i32 fn i32 Result unit str \dst\src\count:
    {call}

fn main "#
            ),
        );
        let (module, types) = monomorphize_resource_source(&source);
        let resource = lower_hir_module(&module, &types);
        assert_last_cell(&check_resource_initialized_moves(&resource, &types), readable);
    }
}
