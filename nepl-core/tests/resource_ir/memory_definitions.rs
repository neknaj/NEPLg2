use super::*;

fn main_ops(resource: &ResourceModule) -> impl Iterator<Item = &ResourceOp> {
    resource.functions.iter().find(|f| f.origin_name == "main").expect("main")
        .blocks.iter().flat_map(|block| &block.ops)
}

#[test]
fn ordinary_integer_functions_never_project_compiler_memory_fields() {
    let source = r#"
#entry main
#target core
#no_prelude

fn region_new %fn i32 fn i32 i32 \x\y:
    y

fn mem_ptr_wrap %fn i32 fn i32 i32 \x\y:
    y

fn mem_ptr_add %fn i32 fn i32 i32 \x\y:
    y

fn region_ptr %fn i32 i32 \x:
    x

fn region_ptr_at %fn i32 fn i32 i32 \x\y:
    y

fn region_token_raw_ref %fn i32 i32 \x:
    x

fn main %fn void i32 \void:
    let a region_new 3 5
    let b mem_ptr_wrap 4 a
    let c mem_ptr_add 6 b
    region_token_raw_ref region_ptr region_ptr_at 7 c
"#;
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let (hir, types) = typecheck_resource_source_with_target(source, target);
        let resource = lower_hir_module(&hir, &types);
        assert_eq!(main_ops(&resource).filter(|op| matches!(op, ResourceOp::Call { .. })).count(), 6);
        for op in main_ops(&resource) {
            assert!(!matches!(op,
                ResourceOp::RawAddressAlias { .. } | ResourceOp::RawAddressView { .. }
                | ResourceOp::StorageOrigin { .. }
                | ResourceOp::Call {
                    target: ResourceCallTarget::User { non_owning_address_view: true, .. }, ..
                }
            ), "{target:?}: {op:?}");
        }
        if target == CompileTarget::Llvm {
            let loaded = Loader::new(stdlib_root())
                .load_inline(PathBuf::from("/virtual/entry.nepl"), source.to_owned())
                .expect("ordinary integer source");
            nepl_core::compiler::prepare_module_for_llvm_codegen_with_source_map(
                &loaded.module, target, BuildProfile::Debug, &["main".into()], Some(&loaded.source_map),
            ).expect("ordinary integer calls in the LLVM pipeline");
        } else {
            compile_resource_source_with_target(source, target).expect("ordinary integer calls");
        }
    }
}

#[test]
fn the_pointer_signature_alone_does_not_establish_a_projection() {
    let source = r#"
#entry main
#target core
#no_prelude
#import "core/mem/types" as *
#import "core/result" as *

fn mem_ptr_addr %fn MemPtr u8 i32 \p:
    7

fn mem_ptr_add %fn MemPtr u8 fn i32 MemPtr u8 \p\off:
    p

fn region_ptr_at %fn &RegionToken u8 fn i32 Result MemPtr u8 str \token\off:
    Result::Err "empty"

fn str_addr %fn str i32 \s:
    11

fn main %fn MemPtr u8 fn &RegionToken u8 i32 \p\t:
    let v region_ptr_at t 2
    let n str_addr "value"
    mem_ptr_addr mem_ptr_add p n
"#;
    let (hir, types) = typecheck_resource_source(source);
    let resource = lower_hir_module(&hir, &types);
    assert_eq!(main_ops(&resource).filter(|op| matches!(op, ResourceOp::Call { .. })).count(), 4);
    for op in main_ops(&resource) {
        assert!(!matches!(op,
            ResourceOp::RawAddressView { .. }
            | ResourceOp::Call {
                target: ResourceCallTarget::User { non_owning_address_view: true, .. }, ..
            }
        ), "{op:?}");
    }
}

#[test]
fn the_selected_helpers_preserve_the_owner_and_both_address_overloads() {
    let source = r#"
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let token %RegionToken u8 region_new 64 8
    let ptr %MemPtr u8 region_ptr &token
    let next mem_ptr_add ptr 1
    let x mem_ptr_addr next
    let y mem_ptr_addr &ptr
    let q %MemPtr u8 mem_ptr_wrap y
    let r %&i32 region_token_raw_ref &token
    let checked %Result MemPtr u8 str region_ptr_at<u8,u8> &token 2
    x
"#;
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let (hir, mut types) = typecheck_resource_source_with_target(source, target);
        let inspect = |hir: &HirModule, types: &TypeCtx| {
            let resource = lower_hir_module(hir, types);
            let count = |check: fn(&ResourceOp) -> bool| main_ops(&resource).filter(|op| check(op)).count();
            assert_eq!(count(|op| matches!(op, ResourceOp::Call {
                target: ResourceCallTarget::User { non_owning_address_view: true, .. }, ..
            })), 3, "{target:?}\n{}", resource.dump_text());
            assert_eq!(count(|op| matches!(op, ResourceOp::StorageOrigin {
                origin: StorageOrigin::Owned, ..
            })), 1);
            assert_eq!(count(|op| matches!(op, ResourceOp::RawAddressAlias {
                kind: RawAddressAliasKind::OwnerTokenConstruct, ..
            })), 1);
            assert_eq!(count(|op| matches!(op, ResourceOp::RawAddressAlias {
                kind: RawAddressAliasKind::InternalHelper, ..
            })), 1);
            assert_eq!(count(|op| matches!(op, ResourceOp::RawAddressView {
                kind: RawAddressViewKind::MemPtrOffset, source, ..
            } if source.projections.contains(&PlaceProjection::StorageOffset(ResourceOffset::Known(1))))), 1);
            assert_eq!(count(|op| matches!(op, ResourceOp::RawAddressView {
                kind: RawAddressViewKind::NonOwningProjection, source, ..
            } if source.projections.contains(&PlaceProjection::StorageOffset(ResourceOffset::Known(2))))), 1);
            assert_eq!(count(|op| matches!(op, ResourceOp::RawAddressView {
                kind: RawAddressViewKind::InternalHelper, ..
            })), 3);
        };
        inspect(&hir, &types);
        let mono = nepl_core::monomorphize::monomorphize(&mut types, hir);
        assert!(mono.unresolved_trait_calls.is_empty(), "{:?}", mono.unresolved_trait_calls);
        inspect(&mono.module, &types);
    }
}

#[test]
fn a_verified_projection_follows_the_definition_across_a_symbol_rename() {
    let source = r#"
#entry main
#target core
#no_prelude
#import "core/mem/types" as *
#import "core/mem/internal" as *

fn main %fn MemPtr u8 i32 \p:
    mem_ptr_addr p
"#;
    let (mut hir, types) = typecheck_resource_source(source);
    let count_views = |module: &HirModule| {
        let resource = lower_hir_module(module, &types);
        let count = main_ops(&resource).filter(|op| matches!(op,
            ResourceOp::Call {
                target: ResourceCallTarget::User { non_owning_address_view: true, .. }, ..
            }
        )).count();
        count
    };
    let main = hir.functions.iter_mut().find(|f| f.origin_name == "main").unwrap();
    let different_span = main.span;
    let HirBody::Block(block) = &mut main.body else { panic!("main body") };
    let HirExprKind::Call { callee: FuncRef::User(symbol, ..), .. } = &mut block.lines[0].expr.kind
    else { panic!("direct projection") };
    let old = std::mem::replace(symbol, "inspect".to_string());
    let selected = hir.functions.iter_mut().find(|f| f.name == old).unwrap();
    selected.name = "inspect".to_string();
    selected.origin_name = "inspect".to_string();
    assert_eq!(count_views(&hir), 1);

    let mut ambiguous = hir.clone();
    let duplicate = ambiguous.functions.iter().find(|f| f.name == "inspect").unwrap().clone();
    ambiguous.functions.push(duplicate);
    assert_eq!(count_views(&ambiguous), 0);

    let main = hir.functions.iter_mut().find(|f| f.origin_name == "main").unwrap();
    let HirBody::Block(block) = &mut main.body else { panic!("main body") };
    let HirExprKind::Call { callee: FuncRef::User(_, _, selected), .. } = &mut block.lines[0].expr.kind
    else { panic!("direct projection") };
    *selected = Some(nepl_core::resolve::DefId::from_span(different_span).unwrap());
    assert_eq!(count_views(&hir), 0);
}

fn selected_raw_body(raw: &str, target: CompileTarget) -> nepl_core::typecheck::TypeCheckResult {
    use nepl_core::loader::LoaderError;
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem/raw" as raw

fn main %impure fn void i32 \void:
    raw::mem_copy 4 8 4
    raw::load_i32 4
"#;
    let loaded = Loader::new(stdlib_root())
        .load_inline_with_provider(PathBuf::from("selected_body.nepl"), source.to_string(), &mut |path| {
            if path.ends_with("core/mem/raw.nepl") {
                Ok(raw.to_string())
            } else {
                std::fs::read_to_string(path).map_err(|e| LoaderError::Io(format!("{path:?} {e}")))
            }
        })
        .expect("load target-specific memory definitions");
    nepl_core::typecheck::typecheck(
        &loaded.module, target, BuildProfile::Debug, Some(&loaded.source_map),
    )
}

#[test]
fn only_the_selected_backend_can_prove_a_direct_memory_operation() {
    use nepl_core::diagnostic_codes::EffectDiagnosticCode;

    let raw = include_str!("../../../stdlib/core/mem/raw.nepl").replace("\r\n", "\n");
    let no_wasm_copy = raw.replacen(
        "local.get $dst\n        local.get $src\n        local.get $len\n        memory.copy",
        "nop",
        1,
    );
    let no_llvm_copy: String = raw.lines()
        .filter(|line| !line.trim_start().starts_with("call void @llvm.memcpy."))
        .map(|line| format!("{line}\n"))
        .collect();
    let no_wasm_load = raw.replacen("local.get $p\n        i32.load\n", "i32.const 0\n", 1);
    let conflicting = raw.replacen(
        "        memory.copy\n",
        "        memory.copy\n        local.get $src\n        i32.load\n        drop\n",
        1,
    );
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let checked = selected_raw_body(&raw, target);
        assert!(checked.module.is_some(), "{:#?}", checked.diagnostics);
        for (changed, affected, name) in [
            (&no_wasm_copy, CompileTarget::Wasm, "mem_copy"),
            (&no_llvm_copy, CompileTarget::Llvm, "mem_copy"),
            (&no_wasm_load, CompileTarget::Wasm, "load_i32"),
            (&conflicting, CompileTarget::Wasm, "mem_copy"),
        ] {
            assert_ne!(changed, &raw);
            let result = selected_raw_body(changed, target);
            if target != affected {
                assert!(result.module.is_some(), "{:#?}", result.diagnostics);
                continue;
            }
            let error = result.diagnostics.iter().find(|error| {
                error.code == DiagnosticCode::Effect(EffectDiagnosticCode::RawBodyTargetMismatch)
                    && error.message.contains(name)
            }).unwrap_or_else(|| panic!("{target:?} {name}: {:#?}", result.diagnostics));
            assert!(!error.helps.is_empty());
            assert!(error.secondary.iter().any(|label| label.span != error.primary.span));
        }
    }
}
