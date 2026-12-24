//! WASM backend for NEPLG2.

extern crate alloc;
#[cfg(not(target_os = "none"))]
extern crate std;

use alloc::borrow::Cow;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use wasm_encoder::{
    CodeSection, ConstExpr, DataSection, ElementMode, ElementSection, ElementSegment, Elements,
    Encode, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection,
    Instruction, MemArg, MemorySection, MemoryType, Module, RefType, TableSection, TableType,
    TypeSection, ValType,
};

use crate::backend_scalar_type::BackendScalarType;
use crate::compiler::{BuildProfile, CompileTarget};
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::DiagnosticCode;
use crate::hir::*;
use crate::intrinsic_kinds::{ScalarIntrinsicBackendOp, ScalarIntrinsicKind};
use crate::layout::{
    enum_payload_offset_bytes, intrinsic_storage_type, is_aggregate_storage_type,
    storage_align_bytes, storage_size_bytes, tuple_field_layouts_by_result,
};
use crate::resource_primitives::{CollectionSlotBorrowPrimitive, CollectionSlotLifecyclePrimitive};
use crate::runtime_helpers::allocator_symbol;
use crate::scalar_primitives::I32ArithmeticPrimitive;
use crate::source_map::SourceMap;
use crate::span::Span;
use crate::typecheck::materialized_callable_symbol_for_link_symbol;
use crate::types::{TypeCtx, TypeId, TypeKind};

mod aggregate;
mod enum_helpers;
mod local_map;
mod string_data;

use aggregate::aggregate_field_layout;
use enum_helpers::{enum_match_type, enum_variant_tag};
use local_map::LocalMap;
use string_data::{lower_strings, StringDataLayout};

macro_rules! wasm_log {
    ($($arg:tt)*) => {{
        #[cfg(target_os = "none")]
        {
            let _ = core::format_args!($($arg)*);
        }
        #[cfg(not(target_os = "none"))]
        {
            std::eprintln!($($arg)*);
        }
    }};
}

#[derive(Debug)]
pub struct CodegenResult {
    pub bytes: Option<Vec<u8>>,
    pub diagnostics: Vec<Diagnostic>,
}

/// `.neplobj` direct-call fragment が wasm backend の function index 空間へ入れることを
/// 確認した結果。
///
/// この token は「body-missing diagnostic を消してよい」という最終許可ではない。raw body
/// bytes を `CodeSection` へ入れ、relocation を実際に書き換える実装が接続されるまでは、
/// compiler pipeline は従来どおり source fallback を要求する。ここでは次段階のために、
/// function name、signature、relocation target が現在の wasm assembly plan と矛盾しないことだけを
/// backend 側の authority として記録する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeplObjWasmDirectCallLinkPlanToken {
    pub materialized_symbol: String,
    pub direct_call_key_hash: u64,
    pub fragment_hash: u64,
    pub assigned_function_index: u32,
    pub resolved_relocations: Vec<NeplObjWasmResolvedDirectCallRelocation>,
    pub backend_feature_set_hash: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeplObjWasmResolvedDirectCallRelocation {
    pub byte_offset: u32,
    pub target_symbol: String,
    pub target_function_index: u32,
}

/// `.neplobj` direct-call fragment を wasm function index 空間へ登録できない理由。
///
/// ここで拒否された fragment は backend が消費した artifact ではないため、body-missing
/// diagnostic を抑制してはならない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeplObjWasmDirectCallLinkPlanReject {
    UnsupportedBackend {
        symbol: String,
    },
    BackendFeatureSetMismatch {
        symbol: String,
        expected: u64,
        actual: u64,
    },
    DuplicateFunctionSymbol {
        symbol: String,
    },
    RelocationTargetMissing {
        symbol: String,
        target_symbol: String,
    },
}

type LowerResult<T> = Result<T, Diagnostic>;

fn codegen_error(message: impl Into<String>, span: Span, code: DiagnosticCode) -> Diagnostic {
    Diagnostic::error_with_code(code, message, span)
}

pub fn generate_wasm(ctx: &TypeCtx, module: &HirModule) -> Result<CodegenResult, Vec<Diagnostic>> {
    generate_wasm_with_neplobj_direct_call_fragments(ctx, module, &[])
}

/// full/source compile で確認済みの HIR から direct-call `.neplobj` fragment を作る。
///
/// producer は public callable link symbol を持つ direct call だけを relocation として記録する。
/// indirect call、function value、`memo_call`、string literal、LLVM body は、table / data /
/// private-cache proof が別に必要なためここでは省略する。raw wasm body は direct call を含まない
/// leaf body だけを relocation なし fragment として扱う。省略は cache miss と同じ扱いであり、
/// compile 成功や診断を変えない。
pub fn export_neplobj_direct_call_fragments_for_wasm(
    ctx: &TypeCtx,
    module: &HirModule,
    source_map: &SourceMap,
    target: CompileTarget,
    profile: BuildProfile,
    stdlib_content_hash: Option<u64>,
    requests: &[crate::artifact::NeplObjDirectCallFragmentExportRequest],
) -> Vec<crate::artifact::NeplObjDirectCallFragmentArtifact> {
    if requests.is_empty() {
        return Vec::new();
    }
    let link_symbols_by_function_name =
        neplobj_wasm_link_symbols_by_function_name(module, source_map, requests);
    let resource = crate::resource::lower_hir_module(module, ctx);
    let resource_functions = resource
        .functions
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect::<BTreeMap<_, _>>();
    let strings = lower_strings(&module.string_literals);
    let sig_map = BTreeMap::new();
    let mut fragments = Vec::new();
    for request in requests {
        let Some(function) =
            find_unique_neplobj_export_function(module, source_map, &request.link_symbol)
        else {
            continue;
        };
        let Some(direct_call_targets) =
            neplobj_wasm_direct_call_relocation_targets(function, &link_symbols_by_function_name)
        else {
            continue;
        };
        if crate::wasm_shared::should_skip_wasm_codegen_for_generic(ctx, function) {
            continue;
        }
        let TypeKind::Function { type_params, .. } = ctx.get(function.func_ty) else {
            continue;
        };
        if !type_params.is_empty() {
            continue;
        }
        let Some((params, results)) = wasm_sig(ctx, function.result, &function.params) else {
            continue;
        };
        let Some(params) = neplobj_wasm_val_types_from_encoder(&params) else {
            continue;
        };
        let Some(results) = neplobj_wasm_val_types_from_encoder(&results) else {
            continue;
        };
        let Some(resource_function) = resource_functions.get(function.name.as_str()) else {
            continue;
        };
        let Some(selected_callable_body_hash) =
            crate::resource::resource_function_body_stable_hash(ctx, resource_function)
        else {
            continue;
        };
        let (name_map, index_to_symbol) =
            neplobj_wasm_placeholder_name_map_for_relocations(&direct_call_targets);
        let Ok(stream) =
            lower_user_instruction_stream(ctx, function, &name_map, &sig_map, &strings, None)
        else {
            continue;
        };
        let Some((function_body_bytes, direct_call_relocations)) =
            encode_neplobj_wasm_direct_call_body(stream, &index_to_symbol)
        else {
            continue;
        };
        let Ok(wasm_fragment) = crate::artifact::NeplObjWasmDirectCallFragment::new(
            params,
            results,
            function_body_bytes,
            direct_call_relocations,
        ) else {
            continue;
        };
        let key = crate::artifact::NeplObjDirectCallKey::new(
            target,
            profile,
            stdlib_content_hash,
            request.link_symbol.clone(),
            request.target_source_key_hash,
            selected_callable_body_hash,
            crate::artifact::nepl_obj_empty_generic_instantiation_hash(),
            request.dependency_public_surface_hash,
            request.source_capability_policy_hash,
        );
        fragments.push(crate::artifact::NeplObjDirectCallFragmentArtifact::new(
            key,
            crate::artifact::NeplObjDirectCallBackendFragment::Wasm(wasm_fragment),
        ));
    }
    fragments.sort_by_key(|fragment| fragment.stable_hash());
    fragments.dedup_by_key(|fragment| fragment.stable_hash());
    fragments
}

fn neplobj_wasm_link_symbols_by_function_name(
    module: &HirModule,
    source_map: &SourceMap,
    requests: &[crate::artifact::NeplObjDirectCallFragmentExportRequest],
) -> BTreeMap<String, Option<crate::typecheck::PublicCallableLinkSymbol>> {
    let mut symbols: BTreeMap<String, Option<crate::typecheck::PublicCallableLinkSymbol>> =
        BTreeMap::new();
    for request in requests {
        let Some(function) =
            find_unique_neplobj_export_function(module, source_map, &request.link_symbol)
        else {
            continue;
        };
        if let Some(existing) = symbols.get_mut(&function.name) {
            if existing.as_ref() != Some(&request.link_symbol) {
                *existing = None;
            }
        } else {
            symbols.insert(function.name.clone(), Some(request.link_symbol.clone()));
        }
    }
    symbols
}

fn find_unique_neplobj_export_function<'a>(
    module: &'a HirModule,
    source_map: &SourceMap,
    link_symbol: &crate::typecheck::PublicCallableLinkSymbol,
) -> Option<&'a HirFunction> {
    let mut found = None;
    for function in &module.functions {
        if function.origin_name != link_symbol.name {
            continue;
        }
        let Some(path) = source_map.path(function.span.file_id) else {
            continue;
        };
        if path.as_str() != link_symbol.source_path {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(function);
    }
    found
}

fn neplobj_wasm_val_types_from_encoder(
    values: &[ValType],
) -> Option<Vec<crate::artifact::NeplObjWasmValType>> {
    values
        .iter()
        .map(|value| match value {
            ValType::I32 => Some(crate::artifact::NeplObjWasmValType::I32),
            ValType::I64 => Some(crate::artifact::NeplObjWasmValType::I64),
            ValType::F32 => Some(crate::artifact::NeplObjWasmValType::F32),
            ValType::F64 => Some(crate::artifact::NeplObjWasmValType::F64),
            _ => None,
        })
        .collect()
}

fn neplobj_wasm_direct_call_relocation_targets(
    function: &HirFunction,
    link_symbols_by_function_name: &BTreeMap<
        String,
        Option<crate::typecheck::PublicCallableLinkSymbol>,
    >,
) -> Option<BTreeMap<String, crate::typecheck::PublicCallableLinkSymbol>> {
    match &function.body {
        HirBody::Block(block) => {
            let mut direct_call_targets = BTreeMap::new();
            if neplobj_wasm_collect_direct_call_targets_from_block(
                block,
                link_symbols_by_function_name,
                &mut direct_call_targets,
            ) {
                Some(direct_call_targets)
            } else {
                None
            }
        }
        HirBody::Wasm(wasm) => {
            if neplobj_wasm_raw_body_is_leaf(wasm) {
                Some(BTreeMap::new())
            } else {
                None
            }
        }
        HirBody::LlvmIr(_) => None,
    }
}

fn neplobj_wasm_raw_body_is_leaf(wasm: &crate::ast::WasmBlock) -> bool {
    wasm.lines.iter().all(|line| {
        let first = line.split_whitespace().next().unwrap_or("");
        first != "call" && first != "call_indirect"
    })
}

fn neplobj_wasm_collect_direct_call_targets_from_block(
    block: &HirBlock,
    link_symbols_by_function_name: &BTreeMap<
        String,
        Option<crate::typecheck::PublicCallableLinkSymbol>,
    >,
    direct_call_targets: &mut BTreeMap<String, crate::typecheck::PublicCallableLinkSymbol>,
) -> bool {
    block.lines.iter().all(|line| {
        neplobj_wasm_collect_direct_call_targets_from_expr(
            &line.expr,
            link_symbols_by_function_name,
            direct_call_targets,
        )
    })
}

fn neplobj_wasm_collect_direct_call_targets_from_expr(
    expr: &HirExpr,
    link_symbols_by_function_name: &BTreeMap<
        String,
        Option<crate::typecheck::PublicCallableLinkSymbol>,
    >,
    direct_call_targets: &mut BTreeMap<String, crate::typecheck::PublicCallableLinkSymbol>,
) -> bool {
    match &expr.kind {
        HirExprKind::LiteralI32(_)
        | HirExprKind::LiteralF32(_)
        | HirExprKind::LiteralBool(_)
        | HirExprKind::Unit
        | HirExprKind::Var(_)
        | HirExprKind::Drop { .. } => true,
        HirExprKind::LiteralStr(_)
        | HirExprKind::FnValue(_)
        | HirExprKind::MemoizedFunctionValue(_)
        | HirExprKind::CallIndirect { .. } => false,
        HirExprKind::Call { callee, args } => {
            if !args.iter().all(|arg| {
                neplobj_wasm_collect_direct_call_targets_from_expr(
                    arg,
                    link_symbols_by_function_name,
                    direct_call_targets,
                )
            }) {
                return false;
            }
            let FuncRef::User(name, _, _) = callee else {
                return false;
            };
            let Some(Some(link_symbol)) = link_symbols_by_function_name.get(name) else {
                return false;
            };
            direct_call_targets.insert(name.clone(), link_symbol.clone());
            true
        }
        HirExprKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            neplobj_wasm_collect_direct_call_targets_from_expr(
                cond,
                link_symbols_by_function_name,
                direct_call_targets,
            ) && neplobj_wasm_collect_direct_call_targets_from_expr(
                then_branch,
                link_symbols_by_function_name,
                direct_call_targets,
            ) && neplobj_wasm_collect_direct_call_targets_from_expr(
                else_branch,
                link_symbols_by_function_name,
                direct_call_targets,
            )
        }
        HirExprKind::While { cond, body } => {
            neplobj_wasm_collect_direct_call_targets_from_expr(
                cond,
                link_symbols_by_function_name,
                direct_call_targets,
            ) && neplobj_wasm_collect_direct_call_targets_from_expr(
                body,
                link_symbols_by_function_name,
                direct_call_targets,
            )
        }
        HirExprKind::Match { scrutinee, arms } => {
            neplobj_wasm_collect_direct_call_targets_from_expr(
                scrutinee,
                link_symbols_by_function_name,
                direct_call_targets,
            ) && arms.iter().all(|arm| {
                neplobj_wasm_collect_direct_call_targets_from_expr(
                    &arm.body,
                    link_symbols_by_function_name,
                    direct_call_targets,
                )
            })
        }
        HirExprKind::EnumConstruct { payload, .. } => payload
            .as_deref()
            .map(|payload| {
                neplobj_wasm_collect_direct_call_targets_from_expr(
                    payload,
                    link_symbols_by_function_name,
                    direct_call_targets,
                )
            })
            .unwrap_or(true),
        HirExprKind::StructConstruct { fields, .. } => fields.iter().all(|field| {
            neplobj_wasm_collect_direct_call_targets_from_expr(
                field,
                link_symbols_by_function_name,
                direct_call_targets,
            )
        }),
        HirExprKind::TupleConstruct { items } => items.iter().all(|item| {
            neplobj_wasm_collect_direct_call_targets_from_expr(
                item,
                link_symbols_by_function_name,
                direct_call_targets,
            )
        }),
        HirExprKind::Block(block) => neplobj_wasm_collect_direct_call_targets_from_block(
            block,
            link_symbols_by_function_name,
            direct_call_targets,
        ),
        HirExprKind::Let { value, .. }
        | HirExprKind::Set { value, .. }
        | HirExprKind::AddrOf(value)
        | HirExprKind::Deref(value) => neplobj_wasm_collect_direct_call_targets_from_expr(
            value,
            link_symbols_by_function_name,
            direct_call_targets,
        ),
        HirExprKind::Intrinsic { name, args, .. } => {
            if crate::effects::private_cache_op_from_name(name).is_some() {
                return false;
            }
            args.iter().all(|arg| {
                neplobj_wasm_collect_direct_call_targets_from_expr(
                    arg,
                    link_symbols_by_function_name,
                    direct_call_targets,
                )
            })
        }
    }
}

fn neplobj_wasm_placeholder_name_map_for_relocations(
    direct_call_targets: &BTreeMap<String, crate::typecheck::PublicCallableLinkSymbol>,
) -> (
    BTreeMap<String, u32>,
    BTreeMap<u32, crate::typecheck::PublicCallableLinkSymbol>,
) {
    let mut name_map = BTreeMap::new();
    let mut index_to_symbol = BTreeMap::new();
    for (index, (name, link_symbol)) in direct_call_targets.iter().enumerate() {
        let index = index as u32;
        name_map.insert(name.clone(), index);
        index_to_symbol.insert(index, link_symbol.clone());
    }
    (name_map, index_to_symbol)
}

/// `.neplobj` direct-call fragment を同じ wasm module の function body として組み込む codegen API。
///
/// この関数は direct-call MVP 用であり、function value、indirect call、`memo_call` の backend
/// 表現を許可しない。fragment は `plan_neplobj_direct_call_fragments_for_wasm` で function index
/// 空間へ登録できることを確認し、その token が解決した relocation だけを body bytes に patch する。
/// pipeline 側で body-missing diagnostic を消すのは、この API と同じ backend 境界を通る場合に限る。
pub fn generate_wasm_with_neplobj_direct_call_fragments(
    ctx: &TypeCtx,
    module: &HirModule,
    neplobj_direct_call_fragments: &[crate::artifact::NeplObjDirectCallFragmentArtifact],
) -> Result<CodegenResult, Vec<Diagnostic>> {
    if crate::log::is_verbose() {
        let names = module
            .functions
            .iter()
            .filter(|f| f.name.starts_with("new__"))
            .map(|f| f.name.clone())
            .collect::<Vec<_>>();
        wasm_log!("wasm codegen functions(new*): {:?}", names);
    }
    let strings = lower_strings(&module.string_literals);

    // Build imports / function list (builtins first)
    let mut imports: Vec<ImportLower> = Vec::new();
    let mut functions: Vec<FuncLower> = Vec::new();

    // Extern imports
    for ext in &module.externs {
        let Some(sig) = wasm_sig_ids(ctx, ext.result, &ext.params) else {
            return Err(vec![codegen_error(
                format!(
                    "unsupported extern signature reached wasm codegen for '{}'",
                    ext.local_name
                ),
                ext.span,
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::ExternSignatureUnsupported,
                )),
            )]);
        };
        imports.push(ImportLower::function(
            ext.module.clone(),
            ext.name.clone(),
            ext.local_name.clone(),
            sig.0,
            sig.1,
        ));
    }

    // User functions
    for f in &module.functions {
        if crate::log::is_verbose() && f.name.contains("partition") {
            wasm_log!(
                "wasm codegen candidate partition-like: {} skip={} func_ty={}",
                f.name,
                crate::wasm_shared::should_skip_wasm_codegen_for_generic(ctx, f),
                ctx.type_to_string(f.func_ty)
            );
        }
        if crate::wasm_shared::should_skip_wasm_codegen_for_generic(ctx, f) {
            continue;
        }
        let Some(sig) = wasm_sig(ctx, f.result, &f.params) else {
            return Err(vec![codegen_error(
                format!(
                    "unsupported function signature reached wasm codegen for '{}'",
                    f.name
                ),
                f.span,
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::FunctionSignatureUnsupported,
                )),
            )]);
        };
        functions.push(FuncLower::user(f, sig));
    }

    let neplobj_link_tokens = if neplobj_direct_call_fragments.is_empty() {
        Vec::new()
    } else {
        plan_neplobj_direct_call_fragments_for_wasm(ctx, module, neplobj_direct_call_fragments)
            .map_err(|reject| vec![neplobj_link_plan_reject_diagnostic(reject)])?
    };

    // Map names to indices
    let mut name_to_index = BTreeMap::new();
    let mut next_index: u32 = 0;
    for imp in &imports {
        name_to_index.insert(imp.name.clone(), next_index);
        next_index += 1;
    }
    for (idx, f) in functions.iter().enumerate() {
        name_to_index.insert(f.name.clone(), next_index + idx as u32);
    }
    for token in &neplobj_link_tokens {
        name_to_index.insert(
            token.materialized_symbol.clone(),
            token.assigned_function_index,
        );
    }
    let total_function_slots =
        next_index + functions.len() as u32 + neplobj_link_tokens.len() as u32;

    // Type section dedup
    let mut type_section = TypeSection::new();
    let mut sig_map: BTreeMap<(Vec<ValType>, Vec<ValType>), u32> = BTreeMap::new();
    for f in &functions {
        let key = (f.params.clone(), f.results.clone());
        sig_map.entry(key).or_insert_with(|| {
            let idx = type_section.len();
            type_section
                .ty()
                .function(f.params.clone(), f.results.clone());
            idx
        });
    }
    for imp in &imports {
        let key = (imp.params.clone(), imp.results.clone());
        sig_map.entry(key).or_insert_with(|| {
            let idx = type_section.len();
            type_section
                .ty()
                .function(imp.params.clone(), imp.results.clone());
            idx
        });
    }
    for fragment in neplobj_direct_call_fragments {
        let crate::artifact::NeplObjDirectCallBackendFragment::Wasm(wasm_fragment) =
            fragment.backend();
        let key = (
            neplobj_wasm_val_types_to_encoder(wasm_fragment.params()),
            neplobj_wasm_val_types_to_encoder(wasm_fragment.results()),
        );
        sig_map.entry(key).or_insert_with(|| {
            let idx = type_section.len();
            type_section.ty().function(
                neplobj_wasm_val_types_to_encoder(wasm_fragment.params()),
                neplobj_wasm_val_types_to_encoder(wasm_fragment.results()),
            );
            idx
        });
    }
    for (params, results) in crate::wasm_shared::collect_wasm_signature_set(ctx, module) {
        let key = (params.clone(), results.clone());
        sig_map.entry(key).or_insert_with(|| {
            let idx = type_section.len();
            type_section.ty().function(params, results);
            idx
        });
    }

    let mut import_section = ImportSection::new();
    for imp in &imports {
        let key = (imp.params.clone(), imp.results.clone());
        let Some(type_idx) = sig_map.get(&key).copied() else {
            return Err(vec![codegen_error(
                format!("missing lowered wasm signature for import '{}'", imp.name),
                Span::dummy(),
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::LoweredSignatureMissing,
                )),
            )]);
        };
        import_section.import(&imp.module, &imp.field, EntityType::Function(type_idx));
    }

    let mut func_section = FunctionSection::new();
    for f in &functions {
        let key = (f.params.clone(), f.results.clone());
        let Some(type_idx) = sig_map.get(&key).copied() else {
            return Err(vec![codegen_error(
                format!("missing lowered wasm signature for function '{}'", f.name),
                Span::dummy(),
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::LoweredSignatureMissing,
                )),
            )]);
        };
        func_section.function(type_idx);
    }
    for fragment in neplobj_direct_call_fragments {
        let crate::artifact::NeplObjDirectCallBackendFragment::Wasm(wasm_fragment) =
            fragment.backend();
        let key = (
            neplobj_wasm_val_types_to_encoder(wasm_fragment.params()),
            neplobj_wasm_val_types_to_encoder(wasm_fragment.results()),
        );
        let Some(type_idx) = sig_map.get(&key).copied() else {
            return Err(vec![codegen_error(
                format!(
                    "missing lowered wasm signature for .neplobj fragment '{}'",
                    fragment.materialized_symbol()
                ),
                Span::dummy(),
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::LoweredSignatureMissing,
                )),
            )]);
        };
        func_section.function(type_idx);
    }

    let mut code_section = CodeSection::new();
    let allocator = allocator_symbol(ctx, module).and_then(|name| name_to_index.get(name).copied());
    for f in &functions {
        let alloc_index = allocator.filter(|index| name_to_index.get(&f.name) != Some(index));
        let body = lower_body(ctx, f, &name_to_index, &sig_map, &strings, alloc_index)
            .map_err(|d| vec![d])?;
        code_section.function(&body);
    }
    for (fragment, token) in neplobj_direct_call_fragments
        .iter()
        .zip(neplobj_link_tokens.iter())
    {
        let body = patch_neplobj_wasm_direct_call_body(fragment, token).map_err(|error| {
            vec![neplobj_direct_call_patch_error_diagnostic(
                fragment.materialized_symbol(),
                error,
            )]
        })?;
        code_section.raw(&body);
    }

    let mut memory_section = MemorySection::new();
    memory_section.memory(MemoryType {
        minimum: strings.min_pages() as u64,
        maximum: None,
        memory64: false,
        shared: false,
        page_size_log2: None,
    });

    let mut export_section = ExportSection::new();
    export_section.export("memory", ExportKind::Memory, 0);
    if let Some(entry) = &module.entry {
        if let Some(idx) = name_to_index.get(entry) {
            export_section.export("main", ExportKind::Func, *idx);
            if entry != "main" {
                export_section.export(entry, ExportKind::Func, *idx);
            }
            export_section.export("_start", ExportKind::Func, *idx);
        }
    }

    let mut data_section = DataSection::new();
    // Store initial heap pointer (aligned end of static data) at address 0.
    data_section.active(
        0,
        &ConstExpr::i32_const(0),
        strings.heap_base().to_le_bytes().to_vec(),
    );
    data_section.active(0, &ConstExpr::i32_const(4), 0u32.to_le_bytes().to_vec());
    for (offset, bytes) in strings.segments() {
        data_section.active(0, &ConstExpr::i32_const(*offset as i32), bytes.clone());
    }

    let need_table = !sig_map.is_empty();
    let mut table_section = TableSection::new();
    let mut element_section = ElementSection::new();
    if need_table {
        table_section.table(TableType {
            element_type: RefType::FUNCREF,
            table64: false,
            minimum: total_function_slots as u64,
            maximum: Some(total_function_slots as u64),
            shared: false,
        });
        let func_indices: Vec<u32> = (0..total_function_slots).collect();
        element_section.segment(ElementSegment {
            mode: ElementMode::Active {
                table: Some(0),
                offset: &ConstExpr::i32_const(0),
            },
            elements: Elements::Functions(Cow::Owned(func_indices)),
        });
    }

    let mut module_bytes = Module::new();
    module_bytes.section(&type_section);
    if !imports.is_empty() {
        module_bytes.section(&import_section);
    }
    module_bytes.section(&func_section);
    if need_table {
        module_bytes.section(&table_section);
    }
    module_bytes.section(&memory_section);
    module_bytes.section(&export_section);
    if need_table {
        module_bytes.section(&element_section);
    }
    module_bytes.section(&code_section);
    module_bytes.section(&data_section);

    Ok(CodegenResult {
        bytes: Some(module_bytes.finish()),
        diagnostics: Vec::new(),
    })
}

fn neplobj_link_plan_reject_diagnostic(reject: NeplObjWasmDirectCallLinkPlanReject) -> Diagnostic {
    let message = match reject {
        NeplObjWasmDirectCallLinkPlanReject::UnsupportedBackend { symbol } => {
            format!(
                ".neplobj direct-call fragment cannot be linked because the current wasm backend does not support the surrounding signature for '{}'",
                symbol
            )
        }
        NeplObjWasmDirectCallLinkPlanReject::BackendFeatureSetMismatch {
            symbol,
            expected,
            actual,
        } => {
            format!(
                ".neplobj direct-call fragment '{}' was built for backend feature set {:016x}, but the current backend expects {:016x}",
                symbol, actual, expected
            )
        }
        NeplObjWasmDirectCallLinkPlanReject::DuplicateFunctionSymbol { symbol } => {
            format!(
                ".neplobj direct-call fragment '{}' conflicts with an existing wasm function symbol",
                symbol
            )
        }
        NeplObjWasmDirectCallLinkPlanReject::RelocationTargetMissing {
            symbol,
            target_symbol,
        } => {
            format!(
                ".neplobj direct-call fragment '{}' references missing direct-call target '{}'",
                symbol, target_symbol
            )
        }
    };
    codegen_error(
        message,
        Span::dummy(),
        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
            crate::diagnostic_codes::WasmDiagnosticCode::NeplObjDirectCallLinkInvalid,
        )),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NeplObjWasmDirectCallPatchError {
    RelocationOffsetMissingCallOpcode { byte_offset: u32 },
    RelocationImmediateInvalid { byte_offset: u32 },
}

fn patch_neplobj_wasm_direct_call_body(
    fragment: &crate::artifact::NeplObjDirectCallFragmentArtifact,
    token: &NeplObjWasmDirectCallLinkPlanToken,
) -> Result<Vec<u8>, NeplObjWasmDirectCallPatchError> {
    let crate::artifact::NeplObjDirectCallBackendFragment::Wasm(wasm_fragment) = fragment.backend();
    let mut body = wasm_fragment.function_body_bytes().to_vec();
    for relocation in token.resolved_relocations.iter().rev() {
        patch_wasm_call_index_leb(
            &mut body,
            relocation.byte_offset,
            relocation.target_function_index,
        )?;
    }
    Ok(body)
}

fn patch_wasm_call_index_leb(
    body: &mut Vec<u8>,
    byte_offset: u32,
    target_function_index: u32,
) -> Result<(), NeplObjWasmDirectCallPatchError> {
    let offset = byte_offset as usize;
    if offset == 0 || body.get(offset.wrapping_sub(1)).copied() != Some(0x10) {
        return Err(
            NeplObjWasmDirectCallPatchError::RelocationOffsetMissingCallOpcode { byte_offset },
        );
    }
    let Some(width) = wasm_u32_leb_width_at(body, offset) else {
        return Err(NeplObjWasmDirectCallPatchError::RelocationImmediateInvalid { byte_offset });
    };
    let mut encoded = Vec::new();
    target_function_index.encode(&mut encoded);
    body.splice(offset..offset + width, encoded);
    Ok(())
}

fn wasm_u32_leb_width_at(body: &[u8], offset: usize) -> Option<usize> {
    for width in 0..5 {
        let byte = *body.get(offset + width)?;
        if width == 4 {
            if byte & 0x80 != 0 || byte & 0x70 != 0 {
                return None;
            }
            return Some(width + 1);
        }
        if byte & 0x80 == 0 {
            return Some(width + 1);
        }
    }
    None
}

fn neplobj_direct_call_patch_error_diagnostic(
    symbol: &str,
    error: NeplObjWasmDirectCallPatchError,
) -> Diagnostic {
    let message = match error {
        NeplObjWasmDirectCallPatchError::RelocationOffsetMissingCallOpcode { byte_offset } => {
            format!(
                ".neplobj direct-call fragment '{}' has relocation at byte {} that does not point to a call immediate",
                symbol, byte_offset
            )
        }
        NeplObjWasmDirectCallPatchError::RelocationImmediateInvalid { byte_offset } => {
            format!(
                ".neplobj direct-call fragment '{}' has an invalid call-index LEB128 immediate at byte {}",
                symbol, byte_offset
            )
        }
    };
    codegen_error(
        message,
        Span::dummy(),
        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
            crate::diagnostic_codes::WasmDiagnosticCode::NeplObjDirectCallLinkInvalid,
        )),
    )
}

/// `.neplobj` direct-call fragment を現在の wasm assembly plan に照合する。
///
/// `generate_wasm` は imports と HIR functions から `name_to_index` を作り、その map に基づいて
/// direct call を lowered instruction へ変換する。この関数は同じ index 割当規則に
/// `.neplobj` fragment を追加した場合に、symbol 衝突がなく、relocation target がすべて
/// 解決できることを確認する。raw body bytes の patch / insertion はまだ行わない。
pub fn plan_neplobj_direct_call_fragments_for_wasm(
    ctx: &TypeCtx,
    module: &HirModule,
    fragments: &[crate::artifact::NeplObjDirectCallFragmentArtifact],
) -> Result<Vec<NeplObjWasmDirectCallLinkPlanToken>, NeplObjWasmDirectCallLinkPlanReject> {
    let mut name_to_index = wasm_base_function_index_map(ctx, module)?;
    let mut planned = Vec::new();
    let mut next_index = name_to_index.len() as u32;
    for fragment in fragments {
        let symbol = String::from(fragment.materialized_symbol());
        if name_to_index.contains_key(&symbol) {
            return Err(NeplObjWasmDirectCallLinkPlanReject::DuplicateFunctionSymbol { symbol });
        }
        match fragment.backend() {
            crate::artifact::NeplObjDirectCallBackendFragment::Wasm(wasm_fragment) => {
                let expected = crate::artifact::nepl_obj_direct_call_backend_feature_set_hash();
                let actual = fragment.key().backend_feature_set_hash;
                if actual != expected {
                    return Err(
                        NeplObjWasmDirectCallLinkPlanReject::BackendFeatureSetMismatch {
                            symbol,
                            expected,
                            actual,
                        },
                    );
                }
                let _signature = (
                    neplobj_wasm_val_types_to_encoder(wasm_fragment.params()),
                    neplobj_wasm_val_types_to_encoder(wasm_fragment.results()),
                );
            }
        }
        name_to_index.insert(symbol.clone(), next_index);
        planned.push((fragment, symbol, next_index));
        next_index += 1;
    }

    let mut tokens = Vec::new();
    for (fragment, symbol, assigned_function_index) in planned {
        let wasm_fragment = match fragment.backend() {
            crate::artifact::NeplObjDirectCallBackendFragment::Wasm(wasm_fragment) => wasm_fragment,
        };
        let mut resolved_relocations = Vec::new();
        for relocation in wasm_fragment.direct_call_relocations() {
            let target_symbol = materialized_callable_symbol_for_link_symbol(&relocation.target);
            let Some(target_function_index) = name_to_index.get(&target_symbol).copied() else {
                return Err(
                    NeplObjWasmDirectCallLinkPlanReject::RelocationTargetMissing {
                        symbol,
                        target_symbol,
                    },
                );
            };
            resolved_relocations.push(NeplObjWasmResolvedDirectCallRelocation {
                byte_offset: relocation.byte_offset,
                target_symbol,
                target_function_index,
            });
        }
        tokens.push(NeplObjWasmDirectCallLinkPlanToken {
            materialized_symbol: symbol,
            direct_call_key_hash: fragment.key().stable_hash,
            fragment_hash: fragment.stable_hash(),
            assigned_function_index,
            resolved_relocations,
            backend_feature_set_hash: fragment.key().backend_feature_set_hash,
        });
    }
    Ok(tokens)
}

fn wasm_base_function_index_map(
    ctx: &TypeCtx,
    module: &HirModule,
) -> Result<BTreeMap<String, u32>, NeplObjWasmDirectCallLinkPlanReject> {
    let mut name_to_index = BTreeMap::new();
    let mut next_index = 0u32;
    for ext in &module.externs {
        if wasm_sig_ids(ctx, ext.result, &ext.params).is_none() {
            return Err(NeplObjWasmDirectCallLinkPlanReject::UnsupportedBackend {
                symbol: ext.local_name.clone(),
            });
        }
        if name_to_index.contains_key(&ext.local_name) {
            return Err(
                NeplObjWasmDirectCallLinkPlanReject::DuplicateFunctionSymbol {
                    symbol: ext.local_name.clone(),
                },
            );
        }
        name_to_index.insert(ext.local_name.clone(), next_index);
        next_index += 1;
    }
    for f in &module.functions {
        if crate::wasm_shared::should_skip_wasm_codegen_for_generic(ctx, f) {
            continue;
        }
        if wasm_sig(ctx, f.result, &f.params).is_none() {
            return Err(NeplObjWasmDirectCallLinkPlanReject::UnsupportedBackend {
                symbol: f.name.clone(),
            });
        }
        if name_to_index.contains_key(&f.name) {
            return Err(
                NeplObjWasmDirectCallLinkPlanReject::DuplicateFunctionSymbol {
                    symbol: f.name.clone(),
                },
            );
        }
        name_to_index.insert(f.name.clone(), next_index);
        next_index += 1;
    }
    Ok(name_to_index)
}

fn neplobj_wasm_val_types_to_encoder(
    values: &[crate::artifact::NeplObjWasmValType],
) -> Vec<ValType> {
    values
        .iter()
        .map(|value| match value {
            crate::artifact::NeplObjWasmValType::I32 => ValType::I32,
            crate::artifact::NeplObjWasmValType::I64 => ValType::I64,
            crate::artifact::NeplObjWasmValType::F32 => ValType::F32,
            crate::artifact::NeplObjWasmValType::F64 => ValType::F64,
        })
        .collect()
}

// ---------------------------------------------------------------------
// Function lowering
// ---------------------------------------------------------------------

#[derive(Debug, Clone)]
struct FuncLower<'a> {
    name: String,
    params: Vec<ValType>,
    results: Vec<ValType>,
    body: FuncBodyLower<'a>,
}

#[derive(Debug, Clone)]
struct ImportLower {
    module: String,
    field: String,
    name: String,
    params: Vec<ValType>,
    results: Vec<ValType>,
}

#[derive(Debug, Clone)]
enum FuncBodyLower<'a> {
    User(&'a HirFunction),
}

impl<'a> FuncLower<'a> {
    fn user(func: &'a HirFunction, sig: (Vec<ValType>, Vec<ValType>)) -> Self {
        Self {
            name: func.name.clone(),
            params: sig.0,
            results: sig.1,
            body: FuncBodyLower::User(func),
        }
    }
}

impl ImportLower {
    fn function(
        module: String,
        field: String,
        local_name: String,
        params: Vec<ValType>,
        results: Vec<ValType>,
    ) -> Self {
        Self {
            module,
            field,
            name: local_name,
            params,
            results,
        }
    }
}

pub(crate) fn wasm_sig(
    ctx: &TypeCtx,
    result: TypeId,
    params: &[HirParam],
) -> Option<(Vec<ValType>, Vec<ValType>)> {
    crate::wasm_shared::wasm_sig(ctx, result, params)
}

pub(crate) fn wasm_sig_ids(
    ctx: &TypeCtx,
    result: TypeId,
    params: &[TypeId],
) -> Option<(Vec<ValType>, Vec<ValType>)> {
    crate::wasm_shared::wasm_sig_ids(ctx, result, params)
}

fn valtype(kind: &TypeKind) -> Option<ValType> {
    match kind {
        TypeKind::Unit => None,
        TypeKind::I32 | TypeKind::U8 | TypeKind::Bool | TypeKind::Char | TypeKind::Str => {
            Some(ValType::I32)
        }
        TypeKind::F32 => Some(ValType::F32),
        TypeKind::Enum { .. } | TypeKind::Struct { .. } | TypeKind::Tuple { .. } => {
            Some(ValType::I32)
        }
        TypeKind::Reference(_, _) | TypeKind::Box(_) => Some(ValType::I32),
        TypeKind::Function { .. } => Some(ValType::I32),
        TypeKind::Var(_) => Some(ValType::I32),
        TypeKind::Named(_) => match BackendScalarType::from_type_kind(kind) {
            Some(scalar) if scalar.is_wasm_i64() => Some(ValType::I64),
            Some(scalar) if scalar.is_wasm_f64() => Some(ValType::F64),
            Some(_) | None => Some(ValType::I32),
        },
        TypeKind::Apply { .. } => {
            // std::eprintln!("valtype: Apply is Some(I32)");
            Some(ValType::I32)
        }
        _ => None,
    }
}

/// ランタイムを含まないモジュールは、静的データの直後から順に領域を確保する。
/// 戻り値とヒープの末尾はいずれも Wasm32 のアドレスに収まる必要がある。
fn emit_inline_alloc(locals: &mut LocalMap, insts: &mut Vec<Instruction<'static>>, size: u32) {
    use Instruction::*;
    let base = locals.alloc_temp(ValType::I32);
    let end = locals.alloc_temp(ValType::I32);
    let pages = locals.alloc_temp(ValType::I32);
    let aligned_size = (size + 3) & !3;
    let heap = MemArg {
        offset: 0,
        align: 2,
        memory_index: 0,
    };
    insts.extend([
        I32Const(0),
        I32Load(heap),
        LocalTee(base),
        I32Const(aligned_size as i32),
        I32Add,
        LocalTee(end),
        LocalGet(base),
        I32LtU,
        If(wasm_encoder::BlockType::Empty),
        Unreachable,
        End,
        // 必要なページ数は、最後のバイトを含むページの番号に 1 を加えた値である。
        LocalGet(end),
        I32Const(1),
        I32Sub,
        I32Const(16),
        I32ShrU,
        I32Const(1),
        I32Add,
        LocalTee(pages),
        MemorySize(0),
        I32GtU,
        If(wasm_encoder::BlockType::Empty),
        LocalGet(pages),
        MemorySize(0),
        I32Sub,
        MemoryGrow(0),
        I32Const(-1),
        I32Eq,
        If(wasm_encoder::BlockType::Empty),
        Unreachable,
        End,
        End,
        I32Const(0),
        LocalGet(end),
        I32Store(heap),
        LocalGet(base),
    ]);
}

fn emit_alloc_call(locals: &mut LocalMap, insts: &mut Vec<Instruction<'static>>, size: i32) {
    use Instruction::*;
    if size < 0 {
        insts.push(Unreachable);
        return;
    }
    // 大きさが 0 の集成型にも、確保失敗と区別できるアドレスを与える。
    let size = size.max(1);
    let Some(idx) = locals.alloc_helper_idx() else {
        locals.used_inline_allocator = true;
        emit_inline_alloc(locals, insts, size as u32);
        return;
    };
    let ptr = locals.alloc_temp(ValType::I32);
    // 終端の計算には i64 を使い、アドレスの桁あふれによる範囲検査の通過を防ぐ。
    insts.extend([
        I32Const(size),
        Call(idx),
        LocalTee(ptr),
        I32Eqz,
        LocalGet(ptr),
        I64ExtendI32U,
        I64Const(i64::from(size)),
        I64Add,
        MemorySize(0),
        I64ExtendI32U,
        I64Const(16),
        I64Shl,
        I64GtU,
        I32Or,
        If(wasm_encoder::BlockType::Empty),
        Unreachable,
        End,
        LocalGet(ptr),
    ]);
}

fn emit_scalar_store(
    ty_kind: &TypeKind,
    vt: ValType,
    span: Span,
    insts: &mut Vec<Instruction<'static>>,
) -> LowerResult<()> {
    match vt {
        ValType::I32 => {
            if matches!(ty_kind, TypeKind::U8) {
                insts.push(Instruction::I32Store8(MemArg {
                    offset: 0,
                    align: 0,
                    memory_index: 0,
                }));
            } else {
                insts.push(Instruction::I32Store(MemArg {
                    offset: 0,
                    align: 2,
                    memory_index: 0,
                }));
            }
        }
        ValType::F32 => insts.push(Instruction::F32Store(MemArg {
            offset: 0,
            align: 2,
            memory_index: 0,
        })),
        ValType::I64 => insts.push(Instruction::I64Store(MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        })),
        ValType::F64 => insts.push(Instruction::F64Store(MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        })),
        _ => {
            return Err(codegen_error(
                "unsupported scalar address valtype reached wasm codegen",
                span,
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::FieldValueTypeUnsupported,
                )),
            ));
        }
    }
    Ok(())
}

fn find_function_value_index(name_map: &BTreeMap<String, u32>, base: &str) -> Option<u32> {
    if let Some(idx) = name_map.get(base) {
        return Some(*idx);
    }
    let mut prefix = String::from(base);
    prefix.push_str("__");
    let mut found: Option<u32> = None;
    for (name, idx) in name_map {
        if name.starts_with(&prefix) {
            if found.is_some() {
                return None;
            }
            found = Some(*idx);
        }
    }
    found
}

fn lower_body<'a>(
    ctx: &TypeCtx,
    func: &FuncLower<'a>,
    name_map: &BTreeMap<String, u32>,
    sig_map: &BTreeMap<(Vec<ValType>, Vec<ValType>), u32>,
    strings: &StringDataLayout,
    alloc_index: Option<u32>,
) -> LowerResult<Function> {
    match func.body {
        FuncBodyLower::User(f) => lower_user(ctx, f, name_map, sig_map, strings, alloc_index),
    }
}

// ---------------------------------------------------------------------
// User function lowering
// ---------------------------------------------------------------------

struct LoweredUserWasmInstructionStream {
    used_inline_allocator: bool,
    local_decls: Vec<(u32, ValType)>,
    instructions: Vec<Instruction<'static>>,
}

fn lower_user(
    ctx: &TypeCtx,
    func: &HirFunction,
    name_map: &BTreeMap<String, u32>,
    sig_map: &BTreeMap<(Vec<ValType>, Vec<ValType>), u32>,
    strings: &StringDataLayout,
    alloc_index: Option<u32>,
) -> LowerResult<Function> {
    let stream = lower_user_instruction_stream(ctx, func, name_map, sig_map, strings, alloc_index)?;
    Ok(encode_wasm_function_body(stream))
}

fn lower_user_instruction_stream(
    ctx: &TypeCtx,
    func: &HirFunction,
    name_map: &BTreeMap<String, u32>,
    sig_map: &BTreeMap<(Vec<ValType>, Vec<ValType>), u32>,
    strings: &StringDataLayout,
    alloc_index: Option<u32>,
) -> LowerResult<LoweredUserWasmInstructionStream> {
    let mut locals = LocalMap::new();
    for p in &func.params {
        locals.register_param(p.name.clone(), valtype(&ctx.get(ctx.resolve_id(p.ty))));
    }
    locals.set_alloc_helper_idx(alloc_index);

    let mut insts: Vec<Instruction<'static>> = Vec::new();

    match &func.body {
        HirBody::Block(block) => {
            let produced = gen_block(
                ctx,
                block,
                name_map,
                sig_map,
                strings,
                &mut locals,
                &mut insts,
            )?;
            let expected = valtype(&ctx.get(func.result));
            if expected.is_some() && produced.flatten().is_none() {
                return Err(codegen_error(
                    format!(
                        "function '{}' reached wasm codegen without a return value",
                        func.name
                    ),
                    func.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                        crate::diagnostic_codes::WasmDiagnosticCode::ReturnValueMissing,
                    )),
                ));
            }
        }
        HirBody::Wasm(wb) => {
            for line in &wb.lines {
                match parse_wasm_line(line, &locals) {
                    Ok(mut v) => insts.append(&mut v),
                    Err(msg) => {
                        return Err(codegen_error(
                            format!(
                                "wasm raw line parse failed in function '{}': {}",
                                func.name, msg
                            ),
                            wb.span,
                            DiagnosticCode::Backend(
                                crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                                    crate::diagnostic_codes::WasmDiagnosticCode::RawLineParseError,
                                ),
                            ),
                        ));
                    }
                }
            }
        }
        HirBody::LlvmIr(_) => {
            return Err(codegen_error(
                format!(
                    "llvm ir body reached wasm codegen in function '{}'",
                    func.name
                ),
                func.span,
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::LlvmIrBodyUnsupported,
                )),
            ));
        }
    }

    Ok(LoweredUserWasmInstructionStream {
        used_inline_allocator: locals.used_inline_allocator,
        local_decls: locals.local_decls(),
        instructions: insts,
    })
}

fn encode_wasm_function_body(stream: LoweredUserWasmInstructionStream) -> Function {
    let mut wasm_func = Function::new(stream.local_decls);
    for inst in stream.instructions {
        wasm_func.instruction(&inst);
    }
    wasm_func.instruction(&Instruction::End);
    wasm_func
}

fn encode_neplobj_wasm_direct_call_body(
    stream: LoweredUserWasmInstructionStream,
    index_to_symbol: &BTreeMap<u32, crate::typecheck::PublicCallableLinkSymbol>,
) -> Option<(
    Vec<u8>,
    Vec<crate::artifact::NeplObjWasmDirectCallRelocation>,
)> {
    // 確保関数の再配置情報を持たない断片は、リンク先の確保方式と一致する保証がない。
    if stream.used_inline_allocator {
        return None;
    }
    let mut wasm_func = Function::new(stream.local_decls);
    let mut direct_call_relocations = Vec::new();
    for inst in stream.instructions {
        if let Instruction::Call(index) = &inst {
            let target = index_to_symbol.get(index)?;
            let byte_offset = wasm_func.byte_len().checked_add(1)?;
            if byte_offset > u32::MAX as usize {
                return None;
            }
            direct_call_relocations.push(crate::artifact::NeplObjWasmDirectCallRelocation {
                byte_offset: byte_offset as u32,
                target: target.clone(),
            });
        }
        wasm_func.instruction(&inst);
    }
    wasm_func.instruction(&Instruction::End);
    Some((wasm_func.into_raw_body(), direct_call_relocations))
}

fn gen_block(
    ctx: &TypeCtx,
    block: &HirBlock,
    name_map: &BTreeMap<String, u32>,
    sig_map: &BTreeMap<(Vec<ValType>, Vec<ValType>), u32>,
    strings: &StringDataLayout,
    locals: &mut LocalMap,
    insts: &mut Vec<Instruction<'static>>,
) -> LowerResult<Option<Option<ValType>>> {
    // gen_block semantics:
    // - Each `HirLine` may set `drop_result` to indicate that the
    //   value produced by that line should be dropped (emit `drop`).
    // - `drop_result` only means "drop the value produced by this line".
    // - The block's return candidate (`last_val`) is NOT destroyed by a
    //   `drop_result` line — only non-drop lines update the return candidate.
    //
    // Rationale: `drop_result` is a statement-level side effect; the
    // block return value should be managed as a separate concern so that
    // epilogue drops (or drop-inserted housekeeping) cannot accidentally
    // erase the function's return value. In future the HIR should be
    // evolved to explicitly separate `result_expr` from drop lines.
    locals.begin_scope();
    predeclare_block_locals(ctx, block, locals);
    let mut last_val: Option<ValType> = None;
    for line in &block.lines {
        let val = gen_expr(ctx, &line.expr, name_map, sig_map, strings, locals, insts)?;
        if line.drop_result {
            if val.is_some() {
                insts.push(Instruction::Drop);
            }
            // Do not clear `last_val` here. A drop on a line should
            // not erase the block's previously-known return value;
            // only non-drop lines update the `last_val` to the
            // expression's produced value.
        } else {
            last_val = val;
        }
    }
    locals.end_scope();
    Ok(Some(last_val))
}

fn predeclare_block_locals(ctx: &TypeCtx, block: &HirBlock, locals: &mut LocalMap) {
    for line in &block.lines {
        if let HirExprKind::Let { name, value, .. } = &line.expr.kind {
            let _ = locals.ensure_local(name.clone(), valtype(&ctx.get(value.ty)));
        }
    }
}

fn can_lower_simple_expr_iteratively(expr: &HirExpr) -> bool {
    let mut stack = Vec::new();
    stack.push(expr);
    while let Some(expr) = stack.pop() {
        match &expr.kind {
            HirExprKind::Call { args, .. } => {
                for arg in args.iter().rev() {
                    stack.push(arg);
                }
            }
            HirExprKind::LiteralI32(_)
            | HirExprKind::LiteralF32(_)
            | HirExprKind::LiteralBool(_)
            | HirExprKind::LiteralStr(_)
            | HirExprKind::Unit
            | HirExprKind::Var(_)
            | HirExprKind::FnValue(_)
            | HirExprKind::MemoizedFunctionValue(_)
            | HirExprKind::Drop { .. } => {}
            HirExprKind::CallIndirect { .. }
            | HirExprKind::If { .. }
            | HirExprKind::While { .. }
            | HirExprKind::Block(_)
            | HirExprKind::Intrinsic { .. }
            | HirExprKind::EnumConstruct { .. }
            | HirExprKind::StructConstruct { .. }
            | HirExprKind::TupleConstruct { .. }
            | HirExprKind::Match { .. }
            | HirExprKind::Let { .. }
            | HirExprKind::Set { .. }
            | HirExprKind::AddrOf(_)
            | HirExprKind::Deref(_) => return false,
        }
    }
    true
}

fn missing_direct_call_name(ctx: &TypeCtx, callee: &FuncRef) -> String {
    match callee {
        FuncRef::Builtin(n) | FuncRef::User(n, _, _) => n.clone(),
        FuncRef::Trait {
            application,
            method,
            self_ty,
        } => {
            let mut s = application.display_name(ctx);
            s.push_str("::");
            s.push_str(method.as_str());
            s.push_str(" [self=");
            s.push_str(&ctx.type_to_string(*self_ty));
            s.push(']');
            s
        }
    }
}

fn emit_direct_call(
    ctx: &TypeCtx,
    callee: &FuncRef,
    span: Span,
    name_map: &BTreeMap<String, u32>,
    insts: &mut Vec<Instruction<'static>>,
) -> LowerResult<()> {
    if let Some(idx) = match callee {
        FuncRef::Builtin(n) | FuncRef::User(n, _, _) => name_map.get(n),
        FuncRef::Trait { .. } => None,
    } {
        insts.push(Instruction::Call(*idx));
        Ok(())
    } else {
        Err(codegen_error(
            format!(
                "unknown function '{}' reached wasm codegen",
                missing_direct_call_name(ctx, callee)
            ),
            span,
            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                crate::diagnostic_codes::WasmDiagnosticCode::FunctionUnknown,
            )),
        ))
    }
}

fn emit_linear_addr_from_local(ptr_local: u32, offset: i32, insts: &mut Vec<Instruction<'static>>) {
    insts.push(Instruction::LocalGet(ptr_local));
    if offset != 0 {
        insts.push(Instruction::I32Const(offset));
        insts.push(Instruction::I32Add);
    }
}

fn emit_zero_linear_bytes(ptr_local: u32, size: i32, insts: &mut Vec<Instruction<'static>>) {
    if size > 0 {
        emit_linear_addr_from_local(ptr_local, 0, insts);
        insts.push(Instruction::I32Const(0));
        insts.push(Instruction::I32Const(size));
        insts.push(Instruction::MemoryFill(0));
    }
}

fn emit_copy_linear_bytes(
    dst_local: u32,
    dst_offset: i32,
    src_local: u32,
    src_offset: i32,
    size: i32,
    insts: &mut Vec<Instruction<'static>>,
) {
    if size > 0 {
        emit_linear_addr_from_local(dst_local, dst_offset, insts);
        emit_linear_addr_from_local(src_local, src_offset, insts);
        insts.push(Instruction::I32Const(size));
        insts.push(Instruction::MemoryCopy {
            dst_mem: 0,
            src_mem: 0,
        });
    }
}

enum SimpleExprFrame<'a> {
    Expr(&'a HirExpr),
    FinishCall { callee: &'a FuncRef, span: Span },
}

fn gen_simple_expr_iteratively(
    ctx: &TypeCtx,
    expr: &HirExpr,
    name_map: &BTreeMap<String, u32>,
    strings: &StringDataLayout,
    locals: &mut LocalMap,
    insts: &mut Vec<Instruction<'static>>,
) -> LowerResult<Option<ValType>> {
    let mut stack = Vec::new();
    stack.push(SimpleExprFrame::Expr(expr));
    while let Some(frame) = stack.pop() {
        match frame {
            SimpleExprFrame::Expr(expr) => {
                match &expr.kind {
                    HirExprKind::LiteralI32(v) => {
                        insts.push(Instruction::I32Const(*v));
                    }
                    HirExprKind::LiteralF32(v) => {
                        insts.push(Instruction::F32Const((*v).into()));
                    }
                    HirExprKind::LiteralBool(b) => {
                        insts.push(Instruction::I32Const(if *b { 1 } else { 0 }));
                    }
                    HirExprKind::LiteralStr(id) => {
                        if let Some(off) = strings.offset(*id) {
                            insts.push(Instruction::I32Const(off as i32));
                        } else {
                            return Err(codegen_error(
                            "string literal not found during codegen",
                            expr.span,
                            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::StringLiteralNotFound, )),
                        ));
                        }
                    }
                    HirExprKind::Unit | HirExprKind::Drop { .. } => {}
                    HirExprKind::Var(name) => {
                        if let Some(idx) = locals.lookup(name) {
                            if valtype(&ctx.get(expr.ty)).is_some() {
                                insts.push(Instruction::LocalGet(idx));
                            }
                        } else if let Some(fidx) = find_function_value_index(name_map, name) {
                            insts.push(Instruction::I32Const(fidx as i32));
                        } else {
                            return Err(codegen_error(
                            format!("unknown variable '{}' reached wasm codegen", name),
                            expr.span,
                            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(crate::diagnostic_codes::WasmDiagnosticCode::VariableUnknown)),
                        ));
                        }
                    }
                    HirExprKind::FnValue(name) | HirExprKind::MemoizedFunctionValue(name) => {
                        if let Some(fidx) = find_function_value_index(name_map, name.symbol()) {
                            insts.push(Instruction::I32Const(fidx as i32));
                        } else {
                            return Err(codegen_error(
                            format!("unknown function value '{}' reached wasm codegen", name),
                            expr.span,
                            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::FunctionValueUnknown, )),
                        ));
                        }
                    }
                    HirExprKind::Call { callee, args } => {
                        stack.push(SimpleExprFrame::FinishCall {
                            callee,
                            span: expr.span,
                        });
                        for arg in args.iter().rev() {
                            stack.push(SimpleExprFrame::Expr(arg));
                        }
                    }
                    HirExprKind::CallIndirect { .. }
                    | HirExprKind::If { .. }
                    | HirExprKind::While { .. }
                    | HirExprKind::Block(_)
                    | HirExprKind::Intrinsic { .. }
                    | HirExprKind::EnumConstruct { .. }
                    | HirExprKind::StructConstruct { .. }
                    | HirExprKind::TupleConstruct { .. }
                    | HirExprKind::Match { .. }
                    | HirExprKind::Let { .. }
                    | HirExprKind::Set { .. }
                    | HirExprKind::AddrOf(_)
                    | HirExprKind::Deref(_) => {
                        unreachable!("iterative wasm lowering precheck failed")
                    }
                }
            }
            SimpleExprFrame::FinishCall { callee, span } => {
                emit_direct_call(ctx, callee, span, name_map, insts)?;
            }
        }
    }
    Ok(valtype(&ctx.get(expr.ty)))
}

fn block_wrapped_if(expr: &HirExpr) -> Option<&HirExpr> {
    let HirExprKind::Block(block) = &expr.kind else {
        return None;
    };
    let [line] = block.lines.as_slice() else {
        return None;
    };
    if line.drop_result {
        return None;
    }
    match &line.expr.kind {
        HirExprKind::If { .. } => Some(&line.expr),
        _ => None,
    }
}

// Lower else-if decision trees without consuming one Rust/WASM call frame per arm.
fn gen_if_else_chain(
    ctx: &TypeCtx,
    expr: &HirExpr,
    name_map: &BTreeMap<String, u32>,
    sig_map: &BTreeMap<(Vec<ValType>, Vec<ValType>), u32>,
    strings: &StringDataLayout,
    locals: &mut LocalMap,
    insts: &mut Vec<Instruction<'static>>,
) -> LowerResult<Option<ValType>> {
    let result_ty = valtype(&ctx.get(expr.ty));
    let mut current = expr;
    let mut pending_ends = 0usize;
    loop {
        while let Some(inner) = block_wrapped_if(current) {
            current = inner;
        }

        let HirExprKind::If {
            cond,
            then_branch,
            else_branch,
        } = &current.kind
        else {
            gen_expr(ctx, current, name_map, sig_map, strings, locals, insts)?;
            break;
        };

        gen_expr(ctx, cond, name_map, sig_map, strings, locals, insts)?;
        match result_ty {
            Some(vt) => insts.push(Instruction::If(wasm_encoder::BlockType::Result(vt))),
            None => insts.push(Instruction::If(wasm_encoder::BlockType::Empty)),
        }
        pending_ends += 1;
        gen_expr(ctx, then_branch, name_map, sig_map, strings, locals, insts)?;
        insts.push(Instruction::Else);
        current = else_branch;
    }
    for _ in 0..pending_ends {
        insts.push(Instruction::End);
    }
    Ok(result_ty)
}

fn gen_scalar_intrinsic(
    ctx: &TypeCtx,
    kind: ScalarIntrinsicKind,
    args: &[HirExpr],
    span: Span,
    name_map: &BTreeMap<String, u32>,
    sig_map: &BTreeMap<(Vec<ValType>, Vec<ValType>), u32>,
    strings: &StringDataLayout,
    locals: &mut LocalMap,
    insts: &mut Vec<Instruction<'static>>,
) -> LowerResult<Option<ValType>> {
    let expected = kind.argument_count();
    if args.len() != expected {
        return Err(codegen_error(
            format!(
                "intrinsic {} expects {} arguments",
                kind.intrinsic_name(),
                expected
            ),
            span,
            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicArityMismatch,
            )),
        ));
    }

    gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?;
    Ok(match kind.backend_op() {
        ScalarIntrinsicBackendOp::I32ToF32 => {
            insts.push(Instruction::F32ConvertI32S);
            Some(ValType::F32)
        }
        ScalarIntrinsicBackendOp::I32ToU8 => {
            insts.push(Instruction::I32Const(255));
            insts.push(Instruction::I32And);
            Some(ValType::I32)
        }
        ScalarIntrinsicBackendOp::U8ToI32 => Some(ValType::I32),
        ScalarIntrinsicBackendOp::F32ToI32 => {
            insts.push(Instruction::I32TruncF32S);
            Some(ValType::I32)
        }
        ScalarIntrinsicBackendOp::I32Identity => Some(ValType::I32),
        ScalarIntrinsicBackendOp::I64Identity => Some(ValType::I64),
        ScalarIntrinsicBackendOp::ReinterpretI32AsF32 => {
            insts.push(Instruction::F32ReinterpretI32);
            Some(ValType::F32)
        }
        ScalarIntrinsicBackendOp::ReinterpretF32AsI32 => {
            insts.push(Instruction::I32ReinterpretF32);
            Some(ValType::I32)
        }
    })
}

fn gen_i32_arithmetic_intrinsic(
    ctx: &TypeCtx,
    kind: I32ArithmeticPrimitive,
    args: &[HirExpr],
    span: Span,
    name_map: &BTreeMap<String, u32>,
    sig_map: &BTreeMap<(Vec<ValType>, Vec<ValType>), u32>,
    strings: &StringDataLayout,
    locals: &mut LocalMap,
    insts: &mut Vec<Instruction<'static>>,
) -> LowerResult<Option<ValType>> {
    let Some(expected) = kind.codegen_argument_count() else {
        return Err(codegen_error(
            "unsupported i32 arithmetic codegen intrinsic",
            span,
            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicUnknown,
            )),
        ));
    };
    if args.len() != expected {
        return Err(codegen_error(
            format!(
                "intrinsic {} expects {} arguments",
                kind.codegen_intrinsic_name().unwrap_or("i32_arithmetic"),
                expected
            ),
            span,
            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicArityMismatch,
            )),
        ));
    }

    gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?;
    gen_expr(ctx, &args[1], name_map, sig_map, strings, locals, insts)?;
    match kind {
        I32ArithmeticPrimitive::Add => insts.push(Instruction::I32Add),
        I32ArithmeticPrimitive::Sub | I32ArithmeticPrimitive::Mul => {
            return Err(codegen_error(
                "unsupported i32 arithmetic codegen intrinsic",
                span,
                DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicUnknown,
                )),
            ));
        }
    }
    Ok(Some(ValType::I32))
}

fn gen_expr(
    ctx: &TypeCtx,
    expr: &HirExpr,
    name_map: &BTreeMap<String, u32>,
    sig_map: &BTreeMap<(Vec<ValType>, Vec<ValType>), u32>,
    strings: &StringDataLayout,
    locals: &mut LocalMap,
    insts: &mut Vec<Instruction<'static>>,
) -> LowerResult<Option<ValType>> {
    if can_lower_simple_expr_iteratively(expr) {
        return gen_simple_expr_iteratively(ctx, expr, name_map, strings, locals, insts);
    }

    Ok(match &expr.kind {
        HirExprKind::LiteralI32(v) => {
            insts.push(Instruction::I32Const(*v));
            Some(ValType::I32)
        }
        HirExprKind::LiteralF32(v) => {
            insts.push(Instruction::F32Const((*v).into()));
            Some(ValType::F32)
        }
        HirExprKind::LiteralBool(b) => {
            insts.push(Instruction::I32Const(if *b { 1 } else { 0 }));
            Some(ValType::I32)
        }
        HirExprKind::LiteralStr(id) => {
            if let Some(off) = strings.offset(*id) {
                insts.push(Instruction::I32Const(off as i32));
                Some(ValType::I32)
            } else {
                return Err(codegen_error(
                    "string literal not found during codegen",
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                        crate::diagnostic_codes::WasmDiagnosticCode::StringLiteralNotFound,
                    )),
                ));
            }
        }
        HirExprKind::Unit => None,
        HirExprKind::Var(name) => {
            if let Some(idx) = locals.lookup(name) {
                if valtype(&ctx.get(expr.ty)).is_some() {
                    insts.push(Instruction::LocalGet(idx));
                }
                valtype(&ctx.get(expr.ty))
            } else if let Some(fidx) = find_function_value_index(name_map, name) {
                // Function symbols are first-class values in HIR.
                // Lower them to table/function index constants.
                insts.push(Instruction::I32Const(fidx as i32));
                Some(ValType::I32)
            } else {
                return Err(codegen_error(
                    format!("unknown variable '{}' reached wasm codegen", name),
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                        crate::diagnostic_codes::WasmDiagnosticCode::VariableUnknown,
                    )),
                ));
            }
        }
        HirExprKind::FnValue(name) | HirExprKind::MemoizedFunctionValue(name) => {
            if let Some(fidx) = find_function_value_index(name_map, name.symbol()) {
                insts.push(Instruction::I32Const(fidx as i32));
                Some(ValType::I32)
            } else {
                return Err(codegen_error(
                    format!("unknown function value '{}' reached wasm codegen", name),
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                        crate::diagnostic_codes::WasmDiagnosticCode::FunctionValueUnknown,
                    )),
                ));
            }
        }
        HirExprKind::Call { callee, args } => {
            for arg in args {
                gen_expr(ctx, arg, name_map, sig_map, strings, locals, insts)?;
            }
            emit_direct_call(ctx, callee, expr.span, name_map, insts)?;
            valtype(&ctx.get(expr.ty))
        }
        HirExprKind::CallIndirect {
            callee,
            params,
            result,
            args,
            ..
        } => {
            for arg in args {
                gen_expr(ctx, arg, name_map, sig_map, strings, locals, insts)?;
            }
            gen_expr(ctx, callee, name_map, sig_map, strings, locals, insts)?;
            if let Some(sig) = wasm_sig_ids(ctx, *result, params) {
                if let Some(type_idx) = sig_map.get(&sig) {
                    insts.push(Instruction::CallIndirect {
                        type_index: *type_idx,
                        table_index: 0,
                    });
                } else {
                    return Err(codegen_error(
                        "missing wasm signature for indirect call",
                        expr.span,
                        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::IndirectSignatureMissing, )),
                    ));
                }
            } else {
                return Err(codegen_error(
                    "unsupported indirect call signature for wasm",
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                        crate::diagnostic_codes::WasmDiagnosticCode::IndirectSignatureUnsupported,
                    )),
                ));
            }
            valtype(&ctx.get(expr.ty))
        }
        HirExprKind::If { .. } => {
            gen_if_else_chain(ctx, expr, name_map, sig_map, strings, locals, insts)?
        }
        HirExprKind::While { cond, body } => {
            // while cond body:
            // block  ;; break target depth=1
            //   loop ;; continue target depth=0
            //     cond
            //     i32.eqz
            //     br_if 1  ;; break
            //     body
            //     br 0     ;; continue
            //   end
            // end
            insts.push(Instruction::Block(wasm_encoder::BlockType::Empty));
            insts.push(Instruction::Loop(wasm_encoder::BlockType::Empty));
            gen_expr(ctx, cond, name_map, sig_map, strings, locals, insts)?;
            insts.push(Instruction::I32Eqz);
            insts.push(Instruction::BrIf(1));
            gen_expr(ctx, body, name_map, sig_map, strings, locals, insts)?;
            insts.push(Instruction::Br(0));
            insts.push(Instruction::End);
            insts.push(Instruction::End);
            None
        }
        HirExprKind::Block(b) => {
            gen_block(ctx, b, name_map, sig_map, strings, locals, insts)?.flatten()
        }
        HirExprKind::Intrinsic {
            name,
            type_args,
            args,
        } => {
            if name == "size_of" {
                let ty = type_args[0];
                let size = storage_size_bytes(ctx, ty) as i32;
                insts.push(Instruction::I32Const(size));
                Some(ValType::I32)
            } else if name == "align_of" {
                let ty = type_args[0];
                let align = storage_align_bytes(ctx, ty) as i32;
                insts.push(Instruction::I32Const(align));
                Some(ValType::I32)
            } else if name == "load" {
                let ty = intrinsic_storage_type(ctx, type_args[0], expr.ty);
                let ty_kind = ctx.get(ty);
                if is_aggregate_storage_type(ctx, ty) {
                    let size = storage_size_bytes(ctx, ty) as i32;
                    gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?;
                    let src_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::LocalSet(src_local));
                    emit_alloc_call(locals, insts, size);
                    let dst_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::LocalSet(dst_local));
                    for off in 0..size {
                        insts.push(Instruction::LocalGet(dst_local));
                        if off != 0 {
                            insts.push(Instruction::I32Const(off));
                            insts.push(Instruction::I32Add);
                        }
                        insts.push(Instruction::LocalGet(src_local));
                        if off != 0 {
                            insts.push(Instruction::I32Const(off));
                            insts.push(Instruction::I32Add);
                        }
                        insts.push(Instruction::I32Load8U(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                        insts.push(Instruction::I32Store8(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                    }
                    insts.push(Instruction::LocalGet(dst_local));
                    return Ok(Some(ValType::I32));
                }
                let vt = valtype(&ty_kind);
                // address
                gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?;
                match vt {
                    Some(ValType::I32) => {
                        if matches!(ty_kind, TypeKind::U8) {
                            insts.push(Instruction::I32Load8U(MemArg {
                                offset: 0,
                                align: 0,
                                memory_index: 0,
                            }));
                        } else {
                            insts.push(Instruction::I32Load(MemArg {
                                offset: 0,
                                align: 2,
                                memory_index: 0,
                            }));
                        }
                        Some(ValType::I32)
                    }
                    Some(ValType::F32) => {
                        insts.push(Instruction::F32Load(MemArg {
                            offset: 0,
                            align: 2,
                            memory_index: 0,
                        }));
                        Some(ValType::F32)
                    }
                    Some(ValType::I64) => {
                        insts.push(Instruction::I64Load(MemArg {
                            offset: 0,
                            align: 3,
                            memory_index: 0,
                        }));
                        Some(ValType::I64)
                    }
                    Some(ValType::F64) => {
                        insts.push(Instruction::F64Load(MemArg {
                            offset: 0,
                            align: 3,
                            memory_index: 0,
                        }));
                        Some(ValType::F64)
                    }
                    None => {
                        insts.push(Instruction::Drop);
                        None
                    }
                    _ => None,
                }
            } else if name == "store" {
                let ty = intrinsic_storage_type(ctx, type_args[0], args[1].ty);
                let ty_kind = ctx.get(ty);
                if is_aggregate_storage_type(ctx, ty) {
                    gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?;
                    let dst_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::LocalSet(dst_local));
                    gen_expr(ctx, &args[1], name_map, sig_map, strings, locals, insts)?;
                    let src_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::LocalSet(src_local));
                    let size = storage_size_bytes(ctx, ty) as i32;
                    for off in 0..size {
                        insts.push(Instruction::LocalGet(dst_local));
                        if off != 0 {
                            insts.push(Instruction::I32Const(off));
                            insts.push(Instruction::I32Add);
                        }
                        insts.push(Instruction::LocalGet(src_local));
                        if off != 0 {
                            insts.push(Instruction::I32Const(off));
                            insts.push(Instruction::I32Add);
                        }
                        insts.push(Instruction::I32Load8U(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                        insts.push(Instruction::I32Store8(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                    }
                    return Ok(None);
                }
                let vt = valtype(&ty_kind);

                // address
                gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?;
                // value
                gen_expr(ctx, &args[1], name_map, sig_map, strings, locals, insts)?;

                match vt {
                    Some(ValType::I32) => {
                        if matches!(ty_kind, TypeKind::U8) {
                            insts.push(Instruction::I32Store8(MemArg {
                                offset: 0,
                                align: 0,
                                memory_index: 0,
                            }));
                        } else {
                            insts.push(Instruction::I32Store(MemArg {
                                offset: 0,
                                align: 2,
                                memory_index: 0,
                            }));
                        }
                        None
                    }
                    Some(ValType::F32) => {
                        insts.push(Instruction::F32Store(MemArg {
                            offset: 0,
                            align: 2,
                            memory_index: 0,
                        }));
                        None
                    }
                    Some(ValType::I64) => {
                        insts.push(Instruction::I64Store(MemArg {
                            offset: 0,
                            align: 3,
                            memory_index: 0,
                        }));
                        None
                    }
                    Some(ValType::F64) => {
                        insts.push(Instruction::F64Store(MemArg {
                            offset: 0,
                            align: 3,
                            memory_index: 0,
                        }));
                        None
                    }
                    None => {
                        insts.push(Instruction::Drop);
                        insts.push(Instruction::Drop);
                        None
                    }
                    _ => None,
                }
            } else if name == "get_field" {
                if args.len() != 2 {
                    return Err(codegen_error(
                        "intrinsic get_field requires two args",
                        expr.span,
                        DiagnosticCode::Backend(
                            crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                                crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicArityMismatch,
                            ),
                        ),
                    ));
                }
                gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?;
                let base_local = locals.alloc_temp(ValType::I32);
                insts.push(Instruction::LocalSet(base_local));
                if let Some((_field_ty, offset)) =
                    aggregate_field_layout(ctx, args[0].ty, &args[1], strings)
                {
                    let field_ty = expr.ty;
                    if is_aggregate_storage_type(ctx, field_ty) {
                        let size = storage_size_bytes(ctx, field_ty) as i32;
                        emit_alloc_call(locals, insts, size);
                        let dst_local = locals.alloc_temp(ValType::I32);
                        insts.push(Instruction::LocalSet(dst_local));
                        for off in 0..size {
                            insts.push(Instruction::LocalGet(dst_local));
                            if off != 0 {
                                insts.push(Instruction::I32Const(off));
                                insts.push(Instruction::I32Add);
                            }
                            insts.push(Instruction::LocalGet(base_local));
                            insts.push(Instruction::I32Const(offset as i32 + off));
                            insts.push(Instruction::I32Add);
                            insts.push(Instruction::I32Load8U(MemArg {
                                offset: 0,
                                align: 0,
                                memory_index: 0,
                            }));
                            insts.push(Instruction::I32Store8(MemArg {
                                offset: 0,
                                align: 0,
                                memory_index: 0,
                            }));
                        }
                        insts.push(Instruction::LocalGet(dst_local));
                        return Ok(Some(ValType::I32));
                    }
                    let field_kind = ctx.get(field_ty);
                    insts.push(Instruction::LocalGet(base_local));
                    if offset != 0 {
                        insts.push(Instruction::I32Const(offset as i32));
                        insts.push(Instruction::I32Add);
                    }
                    return Ok(match valtype(&field_kind) {
                        Some(ValType::I32) => {
                            if matches!(field_kind, TypeKind::U8) {
                                insts.push(Instruction::I32Load8U(MemArg {
                                    offset: 0,
                                    align: 0,
                                    memory_index: 0,
                                }));
                            } else {
                                insts.push(Instruction::I32Load(MemArg {
                                    offset: 0,
                                    align: 2,
                                    memory_index: 0,
                                }));
                            }
                            Some(ValType::I32)
                        }
                        Some(ValType::F32) => {
                            insts.push(Instruction::F32Load(MemArg {
                                offset: 0,
                                align: 2,
                                memory_index: 0,
                            }));
                            Some(ValType::F32)
                        }
                        Some(ValType::I64) => {
                            insts.push(Instruction::I64Load(MemArg {
                                offset: 0,
                                align: 3,
                                memory_index: 0,
                            }));
                            Some(ValType::I64)
                        }
                        Some(ValType::F64) => {
                            insts.push(Instruction::F64Load(MemArg {
                                offset: 0,
                                align: 3,
                                memory_index: 0,
                            }));
                            Some(ValType::F64)
                        }
                        None => {
                            insts.push(Instruction::Drop);
                            None
                        }
                        _ => None,
                    });
                }
                let candidate_layouts = tuple_field_layouts_by_result(ctx, args[0].ty, expr.ty);
                if candidate_layouts.is_empty() {
                    return Err(codegen_error(
                        "unsupported get_field selector reached wasm codegen",
                        expr.span,
                        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::FieldSelectorUnsupported, )),
                    ));
                }
                gen_expr(ctx, &args[1], name_map, sig_map, strings, locals, insts)?;
                let idx_local = locals.alloc_temp(ValType::I32);
                insts.push(Instruction::LocalSet(idx_local));
                if is_aggregate_storage_type(ctx, expr.ty) {
                    let size = storage_size_bytes(ctx, expr.ty) as i32;
                    emit_alloc_call(locals, insts, size);
                    let dst_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::LocalSet(dst_local));
                    for layout in candidate_layouts {
                        let position = layout.index;
                        let offset = layout.field.offset;
                        insts.push(Instruction::LocalGet(idx_local));
                        insts.push(Instruction::I32Const(position as i32));
                        insts.push(Instruction::I32Eq);
                        insts.push(Instruction::If(wasm_encoder::BlockType::Empty));
                        for off in 0..size {
                            insts.push(Instruction::LocalGet(dst_local));
                            if off != 0 {
                                insts.push(Instruction::I32Const(off));
                                insts.push(Instruction::I32Add);
                            }
                            insts.push(Instruction::LocalGet(base_local));
                            insts.push(Instruction::I32Const(offset as i32 + off));
                            insts.push(Instruction::I32Add);
                            insts.push(Instruction::I32Load8U(MemArg {
                                offset: 0,
                                align: 0,
                                memory_index: 0,
                            }));
                            insts.push(Instruction::I32Store8(MemArg {
                                offset: 0,
                                align: 0,
                                memory_index: 0,
                            }));
                        }
                        insts.push(Instruction::End);
                    }
                    insts.push(Instruction::LocalGet(dst_local));
                    Some(ValType::I32)
                } else {
                    let out_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::I32Const(0));
                    insts.push(Instruction::LocalSet(out_local));
                    for layout in candidate_layouts {
                        let position = layout.index;
                        let field_ty = layout.field.ty;
                        let offset = layout.field.offset;
                        let field_kind = ctx.get(field_ty);
                        insts.push(Instruction::LocalGet(idx_local));
                        insts.push(Instruction::I32Const(position as i32));
                        insts.push(Instruction::I32Eq);
                        insts.push(Instruction::If(wasm_encoder::BlockType::Empty));
                        insts.push(Instruction::LocalGet(base_local));
                        if offset != 0 {
                            insts.push(Instruction::I32Const(offset as i32));
                            insts.push(Instruction::I32Add);
                        }
                        match valtype(&field_kind) {
                            Some(ValType::I32) => {
                                if matches!(field_kind, TypeKind::U8) {
                                    insts.push(Instruction::I32Load8U(MemArg {
                                        offset: 0,
                                        align: 0,
                                        memory_index: 0,
                                    }));
                                } else {
                                    insts.push(Instruction::I32Load(MemArg {
                                        offset: 0,
                                        align: 2,
                                        memory_index: 0,
                                    }));
                                }
                                insts.push(Instruction::LocalSet(out_local));
                            }
                            _ => {
                                return Err(codegen_error(
                                    "unsupported runtime get_field valtype reached wasm codegen",
                                    expr.span,
                                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::FieldValueTypeUnsupported, )),
                                ));
                            }
                        }
                        insts.push(Instruction::End);
                    }
                    insts.push(Instruction::LocalGet(out_local));
                    Some(ValType::I32)
                }
            } else if name == "get_field_ref" {
                if args.len() != 2 {
                    return Err(codegen_error(
                        "intrinsic get_field_ref requires two args",
                        expr.span,
                        DiagnosticCode::Backend(
                            crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                                crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicArityMismatch,
                            ),
                        ),
                    ));
                }
                let base_ty = match ctx.get(ctx.resolve_id(args[0].ty)) {
                    TypeKind::Reference(inner, _) => inner,
                    _ => args[0].ty,
                };
                let Some((_field_ty, offset)) =
                    aggregate_field_layout(ctx, base_ty, &args[1], strings)
                else {
                    return Err(codegen_error(
                        "unsupported get_field_ref selector reached wasm codegen",
                        expr.span,
                        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::FieldSelectorUnsupported, )),
                    ));
                };
                gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?;
                if offset != 0 {
                    insts.push(Instruction::I32Const(offset as i32));
                    insts.push(Instruction::I32Add);
                }
                Some(ValType::I32)
            } else if name == "set_field" {
                if args.len() != 3 {
                    return Err(codegen_error(
                        "intrinsic set_field requires three args",
                        expr.span,
                        DiagnosticCode::Backend(
                            crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                                crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicArityMismatch,
                            ),
                        ),
                    ));
                }
                let Some((_field_ty, offset)) =
                    aggregate_field_layout(ctx, args[0].ty, &args[1], strings)
                else {
                    return Err(codegen_error(
                        "unsupported set_field selector reached wasm codegen",
                        expr.span,
                        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::FieldSelectorUnsupported, )),
                    ));
                };
                let field_ty = args[2].ty;
                gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?;
                let base_local = locals.alloc_temp(ValType::I32);
                insts.push(Instruction::LocalSet(base_local));
                if is_aggregate_storage_type(ctx, field_ty) {
                    gen_expr(ctx, &args[2], name_map, sig_map, strings, locals, insts)?;
                    let src_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::LocalSet(src_local));
                    let size = storage_size_bytes(ctx, field_ty) as i32;
                    for off in 0..size {
                        insts.push(Instruction::LocalGet(base_local));
                        insts.push(Instruction::I32Const(offset as i32 + off));
                        insts.push(Instruction::I32Add);
                        insts.push(Instruction::LocalGet(src_local));
                        if off != 0 {
                            insts.push(Instruction::I32Const(off));
                            insts.push(Instruction::I32Add);
                        }
                        insts.push(Instruction::I32Load8U(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                        insts.push(Instruction::I32Store8(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                    }
                    None
                } else {
                    let field_kind = ctx.get(field_ty);
                    insts.push(Instruction::LocalGet(base_local));
                    if offset != 0 {
                        insts.push(Instruction::I32Const(offset as i32));
                        insts.push(Instruction::I32Add);
                    }
                    gen_expr(ctx, &args[2], name_map, sig_map, strings, locals, insts)?;
                    match valtype(&field_kind) {
                        Some(ValType::I32) => {
                            if matches!(field_kind, TypeKind::U8) {
                                insts.push(Instruction::I32Store8(MemArg {
                                    offset: 0,
                                    align: 0,
                                    memory_index: 0,
                                }));
                            } else {
                                insts.push(Instruction::I32Store(MemArg {
                                    offset: 0,
                                    align: 2,
                                    memory_index: 0,
                                }));
                            }
                            None
                        }
                        Some(ValType::F32) => {
                            insts.push(Instruction::F32Store(MemArg {
                                offset: 0,
                                align: 2,
                                memory_index: 0,
                            }));
                            None
                        }
                        Some(ValType::I64) => {
                            insts.push(Instruction::I64Store(MemArg {
                                offset: 0,
                                align: 3,
                                memory_index: 0,
                            }));
                            None
                        }
                        Some(ValType::F64) => {
                            insts.push(Instruction::F64Store(MemArg {
                                offset: 0,
                                align: 3,
                                memory_index: 0,
                            }));
                            None
                        }
                        None => {
                            insts.push(Instruction::Drop);
                            insts.push(Instruction::Drop);
                            None
                        }
                        _ => None,
                    }
                }
            } else if name == "callsite_span" {
                let size = 12;
                emit_alloc_call(locals, insts, size);
                let ptr_local = locals.alloc_temp(ValType::I32);
                insts.push(Instruction::LocalTee(ptr_local));

                // file_id
                insts.push(Instruction::LocalGet(ptr_local));
                insts.push(Instruction::I32Const(expr.span.file_id.0 as i32));
                insts.push(Instruction::I32Store(MemArg {
                    offset: 0,
                    align: 2,
                    memory_index: 0,
                }));
                // start
                insts.push(Instruction::LocalGet(ptr_local));
                insts.push(Instruction::I32Const(4));
                insts.push(Instruction::I32Add);
                insts.push(Instruction::I32Const(expr.span.start as i32));
                insts.push(Instruction::I32Store(MemArg {
                    offset: 0,
                    align: 2,
                    memory_index: 0,
                }));
                // end
                insts.push(Instruction::LocalGet(ptr_local));
                insts.push(Instruction::I32Const(8));
                insts.push(Instruction::I32Add);
                insts.push(Instruction::I32Const(expr.span.end as i32));
                insts.push(Instruction::I32Store(MemArg {
                    offset: 0,
                    align: 2,
                    memory_index: 0,
                }));

                insts.push(Instruction::LocalGet(ptr_local));
                Some(ValType::I32)
            } else if let Some(kind) = ScalarIntrinsicKind::from_intrinsic_name(name) {
                gen_scalar_intrinsic(
                    ctx, kind, args, expr.span, name_map, sig_map, strings, locals, insts,
                )?
            } else if let Some(kind) = I32ArithmeticPrimitive::from_codegen_intrinsic_name(name) {
                gen_i32_arithmetic_intrinsic(
                    ctx, kind, args, expr.span, name_map, sig_map, strings, locals, insts,
                )?
            } else if CollectionSlotBorrowPrimitive::from_intrinsic_name(name).is_some() {
                if args.len() != 2 {
                    return Err(codegen_error(
                        format!("invalid collection slot borrow intrinsic '{}'", name),
                        expr.span,
                        DiagnosticCode::Backend(
                            crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                                crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicUnknown,
                            ),
                        ),
                    ));
                }
                let Some(ValType::I32) =
                    gen_expr(ctx, &args[0], name_map, sig_map, strings, locals, insts)?
                else {
                    return Err(codegen_error(
                        "collection slot borrow target must lower to an address",
                        expr.span,
                        DiagnosticCode::Backend(
                            crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                                crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicUnknown,
                            ),
                        ),
                    ));
                };
                insts.push(Instruction::I32Load(MemArg {
                    offset: 0,
                    align: 2,
                    memory_index: 0,
                }));
                let Some(ValType::I32) =
                    gen_expr(ctx, &args[1], name_map, sig_map, strings, locals, insts)?
                else {
                    return Err(codegen_error(
                        "collection slot borrow offset must lower to i32",
                        expr.span,
                        DiagnosticCode::Backend(
                            crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                                crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicUnknown,
                            ),
                        ),
                    ));
                };
                insts.push(Instruction::I32Add);
                Some(ValType::I32)
            } else if CollectionSlotLifecyclePrimitive::from_intrinsic_name(name).is_some() {
                for arg in args {
                    if gen_expr(ctx, arg, name_map, sig_map, strings, locals, insts)?.is_some() {
                        insts.push(Instruction::Drop);
                    }
                }
                None
            } else if name == "unreachable" {
                insts.push(Instruction::Unreachable);
                // Wasm's unreachable stack satisfies the result type imposed
                // by the enclosing expression without a synthetic constant.
                valtype(&ctx.get(ctx.resolve_id(expr.ty)))
            } else {
                return Err(codegen_error(
                    format!("unknown intrinsic '{}' reached wasm codegen", name),
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                        crate::diagnostic_codes::WasmDiagnosticCode::IntrinsicUnknown,
                    )),
                ));
            }
        }
        HirExprKind::EnumConstruct {
            name: _,
            variant,
            payload,
            type_args: _,
        } => {
            let payload_offset = enum_payload_offset_bytes() as i32;
            let payload_storage_size = payload
                .as_ref()
                .map(|p| payload_offset + storage_size_bytes(ctx, p.ty) as i32)
                .unwrap_or(payload_offset);
            let total_size = (storage_size_bytes(ctx, expr.ty) as i32).max(payload_storage_size);
            emit_alloc_call(locals, insts, total_size);
            let ptr_local = locals.alloc_temp(ValType::I32);
            insts.push(Instruction::LocalSet(ptr_local));
            emit_zero_linear_bytes(ptr_local, total_size, insts);
            emit_linear_addr_from_local(ptr_local, 0, insts);
            insts.push(Instruction::I32Const(
                enum_variant_tag(ctx, expr.ty, variant) as i32,
            ));
            insts.push(Instruction::I32Store(MemArg {
                offset: 0,
                align: 2,
                memory_index: 0,
            }));
            if let Some(p) = payload {
                if is_aggregate_storage_type(ctx, p.ty) {
                    gen_expr(ctx, p, name_map, sig_map, strings, locals, insts)?;
                    let src_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::LocalSet(src_local));
                    let payload_size = storage_size_bytes(ctx, p.ty) as i32;
                    emit_copy_linear_bytes(
                        ptr_local,
                        payload_offset,
                        src_local,
                        0,
                        payload_size,
                        insts,
                    );
                } else {
                    match valtype(&ctx.get(p.ty)) {
                        Some(vt) => {
                            emit_linear_addr_from_local(ptr_local, payload_offset, insts);
                            gen_expr(ctx, p, name_map, sig_map, strings, locals, insts)?;
                            match vt {
                                ValType::I32 => insts.push(Instruction::I32Store(MemArg {
                                    offset: 0,
                                    align: 2,
                                    memory_index: 0,
                                })),
                                ValType::F32 => insts.push(Instruction::F32Store(MemArg {
                                    offset: 0,
                                    align: 2,
                                    memory_index: 0,
                                })),
                                ValType::I64 => insts.push(Instruction::I64Store(MemArg {
                                    offset: 0,
                                    align: 3,
                                    memory_index: 0,
                                })),
                                ValType::F64 => insts.push(Instruction::F64Store(MemArg {
                                    offset: 0,
                                    align: 3,
                                    memory_index: 0,
                                })),
                                _ => {
                                    return Err(codegen_error(
                                        "unsupported enum payload valtype reached wasm codegen",
                                        expr.span,
                                        DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::EnumPayloadTypeUnsupported, )),
                                    ));
                                }
                            }
                        }
                        None => {
                            // Preserve side effects even when payload has no runtime representation (e.g. unit).
                            gen_expr(ctx, p, name_map, sig_map, strings, locals, insts)?;
                        }
                    }
                }
            }
            // leave pointer to constructed enum on the stack as the expression value
            insts.push(Instruction::LocalGet(ptr_local));
            Some(ValType::I32)
        }
        HirExprKind::StructConstruct {
            name: _,
            fields,
            type_args: _,
        } => {
            let mut offsets: Vec<u32> = Vec::with_capacity(fields.len());
            let mut size: u32 = 0;
            for f in fields.iter() {
                offsets.push(size);
                size += storage_size_bytes(ctx, f.ty) as u32;
            }
            emit_alloc_call(locals, insts, size as i32);
            let ptr_local = locals.alloc_temp(ValType::I32);
            insts.push(Instruction::LocalTee(ptr_local));
            for (i, f) in fields.iter().enumerate() {
                let offset = offsets[i];
                let field_ty = f.ty;
                let vk = ctx.get(field_ty);
                if is_aggregate_storage_type(ctx, field_ty) {
                    gen_expr(ctx, f, name_map, sig_map, strings, locals, insts)?;
                    let src_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::LocalSet(src_local));
                    let field_size = storage_size_bytes(ctx, field_ty) as i32;
                    for off in 0..field_size {
                        insts.push(Instruction::LocalGet(ptr_local));
                        insts.push(Instruction::I32Const(offset as i32 + off));
                        insts.push(Instruction::I32Add);
                        insts.push(Instruction::LocalGet(src_local));
                        if off != 0 {
                            insts.push(Instruction::I32Const(off));
                            insts.push(Instruction::I32Add);
                        }
                        insts.push(Instruction::I32Load8U(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                        insts.push(Instruction::I32Store8(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                    }
                    continue;
                }
                match valtype(&vk) {
                    Some(vt) => {
                        let temp = locals.alloc_temp(vt);
                        gen_expr(ctx, f, name_map, sig_map, strings, locals, insts)?;
                        insts.push(Instruction::LocalSet(temp));
                        insts.push(Instruction::LocalGet(ptr_local));
                        insts.push(Instruction::I32Const(offset as i32));
                        insts.push(Instruction::I32Add);
                        match vt {
                            ValType::I32 => {
                                insts.push(Instruction::LocalGet(temp));
                                insts.push(Instruction::I32Store(MemArg {
                                    offset: 0,
                                    align: 2,
                                    memory_index: 0,
                                }))
                            }
                            ValType::F32 => {
                                insts.push(Instruction::LocalGet(temp));
                                insts.push(Instruction::F32Store(MemArg {
                                    offset: 0,
                                    align: 2,
                                    memory_index: 0,
                                }))
                            }
                            ValType::I64 => {
                                insts.push(Instruction::LocalGet(temp));
                                insts.push(Instruction::I64Store(MemArg {
                                    offset: 0,
                                    align: 3,
                                    memory_index: 0,
                                }))
                            }
                            ValType::F64 => {
                                insts.push(Instruction::LocalGet(temp));
                                insts.push(Instruction::F64Store(MemArg {
                                    offset: 0,
                                    align: 3,
                                    memory_index: 0,
                                }))
                            }
                            _ => {
                                return Err(codegen_error(
                                    "unsupported struct field valtype reached wasm codegen",
                                    expr.span,
                                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::StructFieldTypeUnsupported, )),
                                ));
                            }
                        }
                    }
                    None => {
                        // unit field は storage を持たないため、副作用だけ評価する。
                        gen_expr(ctx, f, name_map, sig_map, strings, locals, insts)?;
                    }
                }
            }
            Some(ValType::I32)
        }
        HirExprKind::TupleConstruct { items } => {
            let mut offsets: Vec<u32> = Vec::with_capacity(items.len());
            let mut size: u32 = 0;
            for item in items.iter() {
                offsets.push(size);
                size += storage_size_bytes(ctx, item.ty) as u32;
            }
            emit_alloc_call(locals, insts, size as i32);
            let ptr_local = locals.alloc_temp(ValType::I32);
            insts.push(Instruction::LocalTee(ptr_local));
            for (i, item) in items.iter().enumerate() {
                let offset = offsets[i];
                let item_ty = item.ty;
                let vk = ctx.get(item_ty);
                if is_aggregate_storage_type(ctx, item_ty) {
                    gen_expr(ctx, item, name_map, sig_map, strings, locals, insts)?;
                    let src_local = locals.alloc_temp(ValType::I32);
                    insts.push(Instruction::LocalSet(src_local));
                    let item_size = storage_size_bytes(ctx, item_ty) as i32;
                    for off in 0..item_size {
                        insts.push(Instruction::LocalGet(ptr_local));
                        insts.push(Instruction::I32Const(offset as i32 + off));
                        insts.push(Instruction::I32Add);
                        insts.push(Instruction::LocalGet(src_local));
                        if off != 0 {
                            insts.push(Instruction::I32Const(off));
                            insts.push(Instruction::I32Add);
                        }
                        insts.push(Instruction::I32Load8U(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                        insts.push(Instruction::I32Store8(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                    }
                    continue;
                }
                match valtype(&vk) {
                    Some(vt) => {
                        let temp = locals.alloc_temp(vt);
                        gen_expr(ctx, item, name_map, sig_map, strings, locals, insts)?;
                        insts.push(Instruction::LocalSet(temp));
                        insts.push(Instruction::LocalGet(ptr_local));
                        insts.push(Instruction::I32Const(offset as i32));
                        insts.push(Instruction::I32Add);
                        match vt {
                            ValType::I32 => {
                                insts.push(Instruction::LocalGet(temp));
                                insts.push(Instruction::I32Store(MemArg {
                                    offset: 0,
                                    align: 2,
                                    memory_index: 0,
                                }))
                            }
                            ValType::F32 => {
                                insts.push(Instruction::LocalGet(temp));
                                insts.push(Instruction::F32Store(MemArg {
                                    offset: 0,
                                    align: 2,
                                    memory_index: 0,
                                }))
                            }
                            ValType::I64 => {
                                insts.push(Instruction::LocalGet(temp));
                                insts.push(Instruction::I64Store(MemArg {
                                    offset: 0,
                                    align: 3,
                                    memory_index: 0,
                                }))
                            }
                            ValType::F64 => {
                                insts.push(Instruction::LocalGet(temp));
                                insts.push(Instruction::F64Store(MemArg {
                                    offset: 0,
                                    align: 3,
                                    memory_index: 0,
                                }))
                            }
                            _ => {
                                return Err(codegen_error(
                                    "unsupported tuple element valtype reached wasm codegen",
                                    expr.span,
                                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::TupleElementTypeUnsupported, )),
                                ));
                            }
                        }
                    }
                    None => {
                        // Unit takes 0 bytes in the tuple layout; just evaluate for side effects.
                        gen_expr(ctx, item, name_map, sig_map, strings, locals, insts)?;
                    }
                }
            }
            Some(ValType::I32)
        }
        HirExprKind::Match { scrutinee, arms } => {
            let enum_match_ty = enum_match_type(ctx, scrutinee.ty);
            let is_enum_match = enum_match_ty.is_some()
                && arms.iter().all(|arm| {
                    matches!(
                        arm.pattern,
                        HirMatchPattern::Variant(_) | HirMatchPattern::Wildcard
                    )
                });
            gen_expr(ctx, scrutinee, name_map, sig_map, strings, locals, insts)?;
            let scrut_local = locals.alloc_temp(ValType::I32);
            insts.push(Instruction::LocalSet(scrut_local));
            let result_ty = valtype(&ctx.get(expr.ty));
            insts.push(Instruction::Block(match result_ty {
                Some(vt) => wasm_encoder::BlockType::Result(vt),
                None => wasm_encoder::BlockType::Empty,
            }));
            if arms.is_empty() {
                insts.push(Instruction::Unreachable);
                insts.push(Instruction::End);
                return Ok(result_ty);
            }

            if is_enum_match {
                let tag_local = locals.alloc_temp(ValType::I32);
                insts.push(Instruction::LocalGet(scrut_local));
                insts.push(Instruction::I32Load(MemArg {
                    offset: 0,
                    align: 2,
                    memory_index: 0,
                }));
                insts.push(Instruction::LocalSet(tag_local));

                let mut pending_ifs = 0usize;
                let mut saw_wildcard = false;
                for arm in arms {
                    let variant = if let HirMatchPattern::Variant(v) = &arm.pattern {
                        let tag = enum_variant_tag(ctx, enum_match_ty.unwrap(), v.as_str());
                        insts.push(Instruction::LocalGet(tag_local));
                        insts.push(Instruction::I32Const(tag as i32));
                        insts.push(Instruction::I32Eq);
                        insts.push(Instruction::If(match result_ty {
                            Some(vt) => wasm_encoder::BlockType::Result(vt),
                            None => wasm_encoder::BlockType::Empty,
                        }));
                        pending_ifs += 1;
                        Some(v.as_str())
                    } else {
                        saw_wildcard = true;
                        None
                    };
                    locals.begin_scope();
                    if variant.is_some() {
                        if let (Some(bind), Some(payload_ty)) = (&arm.bind_local, arm.bind_ty) {
                            let lidx =
                                locals.ensure_local(bind.clone(), valtype(&ctx.get(payload_ty)));
                            let payload_offset = enum_payload_offset_bytes() as i32;
                            if matches!(arm.bind_mode, Some(HirMatchBindMode::Borrowed { .. })) {
                                emit_linear_addr_from_local(scrut_local, payload_offset, insts);
                                insts.push(Instruction::LocalSet(lidx));
                            } else if is_aggregate_storage_type(ctx, payload_ty) {
                                let payload_size = storage_size_bytes(ctx, payload_ty) as i32;
                                emit_alloc_call(locals, insts, payload_size);
                                let dst_local = locals.alloc_temp(ValType::I32);
                                insts.push(Instruction::LocalSet(dst_local));
                                emit_copy_linear_bytes(
                                    dst_local,
                                    0,
                                    scrut_local,
                                    payload_offset,
                                    payload_size,
                                    insts,
                                );
                                insts.push(Instruction::LocalGet(dst_local));
                                insts.push(Instruction::LocalSet(lidx));
                            } else if let Some(vt) = valtype(&ctx.get(payload_ty)) {
                                emit_linear_addr_from_local(scrut_local, payload_offset, insts);
                                match vt {
                                    ValType::I32 => insts.push(Instruction::I32Load(MemArg {
                                        offset: 0,
                                        align: 2,
                                        memory_index: 0,
                                    })),
                                    ValType::F32 => insts.push(Instruction::F32Load(MemArg {
                                        offset: 0,
                                        align: 2,
                                        memory_index: 0,
                                    })),
                                    ValType::I64 => insts.push(Instruction::I64Load(MemArg {
                                        offset: 0,
                                        align: 3,
                                        memory_index: 0,
                                    })),
                                    ValType::F64 => insts.push(Instruction::F64Load(MemArg {
                                        offset: 0,
                                        align: 3,
                                        memory_index: 0,
                                    })),
                                    _ => {
                                        return Err(codegen_error(
                                            "unsupported enum payload valtype in match reached wasm codegen",
                                            expr.span,
                                            DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm( crate::diagnostic_codes::WasmDiagnosticCode::EnumPayloadTypeUnsupported, )),
                                        ));
                                    }
                                }
                                insts.push(Instruction::LocalSet(lidx));
                            }
                        }
                    }
                    gen_expr(ctx, &arm.body, name_map, sig_map, strings, locals, insts)?;
                    locals.end_scope();
                    if !matches!(&arm.pattern, HirMatchPattern::Wildcard) {
                        insts.push(Instruction::Else);
                    }
                }

                if !saw_wildcard {
                    insts.push(Instruction::Unreachable);
                }
                for _ in 0..pending_ifs {
                    insts.push(Instruction::End);
                }
            } else {
                let mut pending_ifs = 0usize;
                let mut saw_wildcard = false;
                for arm in arms {
                    match &arm.pattern {
                        HirMatchPattern::IntLiteral(v) => {
                            insts.push(Instruction::LocalGet(scrut_local));
                            insts.push(Instruction::I32Const(*v));
                            insts.push(Instruction::I32Eq);
                            insts.push(Instruction::If(match result_ty {
                                Some(vt) => wasm_encoder::BlockType::Result(vt),
                                None => wasm_encoder::BlockType::Empty,
                            }));
                            pending_ifs += 1;
                        }
                        HirMatchPattern::BoolLiteral(v) => {
                            insts.push(Instruction::LocalGet(scrut_local));
                            insts.push(Instruction::I32Const(if *v { 1 } else { 0 }));
                            insts.push(Instruction::I32Eq);
                            insts.push(Instruction::If(match result_ty {
                                Some(vt) => wasm_encoder::BlockType::Result(vt),
                                None => wasm_encoder::BlockType::Empty,
                            }));
                            pending_ifs += 1;
                        }
                        HirMatchPattern::Wildcard => {
                            saw_wildcard = true;
                        }
                        HirMatchPattern::Variant(_) => unreachable!(),
                    }
                    locals.begin_scope();
                    gen_expr(ctx, &arm.body, name_map, sig_map, strings, locals, insts)?;
                    locals.end_scope();
                    if !matches!(&arm.pattern, HirMatchPattern::Wildcard) {
                        insts.push(Instruction::Else);
                    }
                }
                if !saw_wildcard {
                    insts.push(Instruction::Unreachable);
                }
                for _ in 0..pending_ifs {
                    insts.push(Instruction::End);
                }
            }
            insts.push(Instruction::End);
            result_ty
        }
        HirExprKind::Let { name, value, .. } => {
            let idx = locals.ensure_local(name.clone(), valtype(&ctx.get(value.ty)));
            gen_expr(ctx, value, name_map, sig_map, strings, locals, insts)?;
            if valtype(&ctx.get(value.ty)).is_some() {
                insts.push(Instruction::LocalSet(idx));
            }
            None
        }
        HirExprKind::Set { name, value } => {
            if let Some(idx) = locals.lookup(name) {
                gen_expr(ctx, value, name_map, sig_map, strings, locals, insts)?;
                if valtype(&ctx.get(value.ty)).is_some() {
                    insts.push(Instruction::LocalSet(idx));
                }
            } else {
                return Err(codegen_error(
                    format!("unknown variable '{}' in set reached wasm codegen", name),
                    expr.span,
                    DiagnosticCode::Backend(crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                        crate::diagnostic_codes::WasmDiagnosticCode::VariableUnknown,
                    )),
                ));
            }
            None
        }
        HirExprKind::Drop { .. } => {
            // For now, Drop is a no-op at the wasm level.
            None
        }
        HirExprKind::AddrOf(inner) => {
            let inner_ty = ctx.resolve_id(inner.ty);
            if is_aggregate_storage_type(ctx, inner_ty) {
                gen_expr(ctx, inner, name_map, sig_map, strings, locals, insts)?;
                return Ok(Some(ValType::I32));
            }

            let produced = gen_expr(ctx, inner, name_map, sig_map, strings, locals, insts)?;
            let Some(vt) = valtype(&ctx.get(inner_ty)) else {
                if produced.is_some() {
                    insts.push(Instruction::Drop);
                }
                insts.push(Instruction::I32Const(0));
                return Ok(Some(ValType::I32));
            };

            let value_local = locals.alloc_temp(vt);
            insts.push(Instruction::LocalSet(value_local));
            emit_alloc_call(locals, insts, storage_size_bytes(ctx, inner_ty) as i32);
            let ptr_local = locals.alloc_temp(ValType::I32);
            insts.push(Instruction::LocalSet(ptr_local));
            insts.push(Instruction::LocalGet(ptr_local));
            insts.push(Instruction::LocalGet(value_local));
            emit_scalar_store(&ctx.get(inner_ty), vt, expr.span, insts)?;
            insts.push(Instruction::LocalGet(ptr_local));
            Some(ValType::I32)
        }
        HirExprKind::Deref(inner) => {
            let ty = ctx.resolve_id(expr.ty);
            if is_aggregate_storage_type(ctx, ty) {
                let size = storage_size_bytes(ctx, ty) as i32;
                gen_expr(ctx, inner, name_map, sig_map, strings, locals, insts)?;
                let src_local = locals.alloc_temp(ValType::I32);
                insts.push(Instruction::LocalSet(src_local));
                emit_alloc_call(locals, insts, size);
                let dst_local = locals.alloc_temp(ValType::I32);
                insts.push(Instruction::LocalSet(dst_local));
                for off in 0..size {
                    insts.push(Instruction::LocalGet(dst_local));
                    if off != 0 {
                        insts.push(Instruction::I32Const(off));
                        insts.push(Instruction::I32Add);
                    }
                    insts.push(Instruction::LocalGet(src_local));
                    if off != 0 {
                        insts.push(Instruction::I32Const(off));
                        insts.push(Instruction::I32Add);
                    }
                    insts.push(Instruction::I32Load8U(MemArg {
                        offset: 0,
                        align: 0,
                        memory_index: 0,
                    }));
                    insts.push(Instruction::I32Store8(MemArg {
                        offset: 0,
                        align: 0,
                        memory_index: 0,
                    }));
                }
                insts.push(Instruction::LocalGet(dst_local));
                return Ok(Some(ValType::I32));
            }
            let ty_kind = ctx.get(ty);
            let vt = valtype(&ty_kind);
            let addr_vt = gen_expr(ctx, inner, name_map, sig_map, strings, locals, insts)?;
            match vt {
                Some(ValType::I32) => {
                    if matches!(ty_kind, TypeKind::U8) {
                        insts.push(Instruction::I32Load8U(MemArg {
                            offset: 0,
                            align: 0,
                            memory_index: 0,
                        }));
                    } else {
                        insts.push(Instruction::I32Load(MemArg {
                            offset: 0,
                            align: 2,
                            memory_index: 0,
                        }));
                    }
                    Some(ValType::I32)
                }
                Some(ValType::F32) => {
                    insts.push(Instruction::F32Load(MemArg {
                        offset: 0,
                        align: 2,
                        memory_index: 0,
                    }));
                    Some(ValType::F32)
                }
                Some(ValType::I64) => {
                    insts.push(Instruction::I64Load(MemArg {
                        offset: 0,
                        align: 3,
                        memory_index: 0,
                    }));
                    Some(ValType::I64)
                }
                Some(ValType::F64) => {
                    insts.push(Instruction::F64Load(MemArg {
                        offset: 0,
                        align: 3,
                        memory_index: 0,
                    }));
                    Some(ValType::F64)
                }
                None => {
                    if addr_vt.is_some() {
                        insts.push(Instruction::Drop);
                    }
                    None
                }
                _ => None,
            }
        }
    })
}

// ---------------------------------------------------------------------
// Minimal wasm text parser for #wasm blocks
// ---------------------------------------------------------------------

fn parse_wasm_line(line: &str, locals: &LocalMap) -> Result<Vec<Instruction<'static>>, String> {
    crate::wasm_shared::parse_wasm_line_with_lookup(line, |name| locals.lookup(name))
}

#[cfg(test)]
mod tests {
    use alloc::boxed::Box;
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;

    use super::{
        emit_copy_linear_bytes, emit_zero_linear_bytes,
        export_neplobj_direct_call_fragments_for_wasm,
        generate_wasm_with_neplobj_direct_call_fragments,
        plan_neplobj_direct_call_fragments_for_wasm, NeplObjWasmDirectCallLinkPlanReject,
    };
    use crate::artifact::{
        nepl_obj_empty_generic_instantiation_hash, NeplObjDirectCallBackendFragment,
        NeplObjDirectCallFragmentArtifact, NeplObjDirectCallFragmentExportRequest,
        NeplObjDirectCallKey, NeplObjWasmDirectCallFragment, NeplObjWasmDirectCallRelocation,
        NeplObjWasmValType,
    };
    use crate::ast::{Effect, WasmBlock};
    use crate::compiler::{BuildProfile, CompileTarget};
    use crate::function_identity::FunctionValueIdentity;
    use crate::hir::{
        FuncRef, HirBlock, HirBody, HirExpr, HirExprKind, HirExtern, HirFunction, HirLine,
        HirModule, HirParam,
    };
    use crate::source_map::SourceMap;
    use crate::span::Span;
    use crate::typecheck::{
        materialized_callable_symbol_for_link_symbol, PublicCallableLinkSymbol,
    };
    use crate::types::{TypeCtx, TypeId};
    use wasm_encoder::Instruction;
    use wasm_encoder::{
        CodeSection, Function, FunctionSection, MemorySection, MemoryType, Module, TypeSection,
    };

    fn link_symbol(name: &str, signature_hash: u64) -> PublicCallableLinkSymbol {
        PublicCallableLinkSymbol {
            source_path: String::from("/stdlib/core/math.nepl"),
            name: String::from(name),
            signature_hash,
        }
    }

    fn direct_call_key(symbol: PublicCallableLinkSymbol) -> NeplObjDirectCallKey {
        NeplObjDirectCallKey::new(
            CompileTarget::Wasm,
            BuildProfile::Debug,
            Some(0x5a),
            symbol,
            0x20,
            0x30,
            nepl_obj_empty_generic_instantiation_hash(),
            0x40,
            0x50,
        )
    }

    fn direct_call_export_request(
        symbol: PublicCallableLinkSymbol,
    ) -> NeplObjDirectCallFragmentExportRequest {
        NeplObjDirectCallFragmentExportRequest {
            link_symbol: symbol,
            target_source_key_hash: 0x20,
            dependency_public_surface_hash: 0x40,
            source_capability_policy_hash: 0x50,
        }
    }

    fn direct_call_fragment(
        name: &str,
        signature_hash: u64,
        relocations: Vec<NeplObjWasmDirectCallRelocation>,
    ) -> NeplObjDirectCallFragmentArtifact {
        let function_body_bytes = if relocations.is_empty() {
            Vec::from([0x00, 0x41, 0x00, 0x0b])
        } else {
            Vec::from([0x00, 0x10, 0x00, 0x0b])
        };
        direct_call_fragment_with_body(name, signature_hash, function_body_bytes, relocations)
    }

    fn direct_call_fragment_with_body(
        name: &str,
        signature_hash: u64,
        function_body_bytes: Vec<u8>,
        relocations: Vec<NeplObjWasmDirectCallRelocation>,
    ) -> NeplObjDirectCallFragmentArtifact {
        NeplObjDirectCallFragmentArtifact::new(
            direct_call_key(link_symbol(name, signature_hash)),
            NeplObjDirectCallBackendFragment::Wasm(
                NeplObjWasmDirectCallFragment::new(
                    Vec::new(),
                    Vec::from([NeplObjWasmValType::I32]),
                    function_body_bytes,
                    relocations,
                )
                .expect("test fixture uses a valid wasm direct-call fragment"),
            ),
        )
    }

    fn source_map_for_math_module() -> (SourceMap, crate::span::FileId) {
        let mut source_map = SourceMap::new();
        let file = source_map.add("/stdlib/core/math.nepl", String::new());
        (source_map, file)
    }

    fn dep_i32_module_with_expr(
        types: &mut TypeCtx,
        name: &str,
        span: Span,
        expr_kind: HirExprKind,
    ) -> (HirModule, TypeId) {
        let i32_ty = types.i32();
        let fn_ty = types.function(Vec::new(), Vec::new(), i32_ty, Effect::Pure);
        (
            HirModule {
                functions: Vec::from([HirFunction {
                    doc: None,
                    name: String::from(name),
                    origin_name: String::from(name),
                    func_ty: fn_ty,
                    params: Vec::new(),
                    result: i32_ty,
                    effect: Effect::Pure,
                    body: HirBody::Block(HirBlock {
                        lines: Vec::from([HirLine {
                            expr: HirExpr {
                                ty: i32_ty,
                                kind: expr_kind,
                                span,
                            },
                            drop_result: false,
                        }]),
                        ty: i32_ty,
                        span,
                    }),
                    span,
                }]),
                entry: None,
                externs: Vec::new(),
                string_literals: Vec::new(),
                traits: Vec::new(),
                impls: Vec::new(),
            },
            i32_ty,
        )
    }

    fn dep_i32_module_with_caller_and_target(
        types: &mut TypeCtx,
        span: Span,
        target_value: i32,
    ) -> (HirModule, TypeId) {
        let i32_ty = types.i32();
        let fn_ty = types.function(Vec::new(), Vec::new(), i32_ty, Effect::Pure);
        (
            HirModule {
                functions: Vec::from([
                    HirFunction {
                        doc: None,
                        name: String::from("dep_caller"),
                        origin_name: String::from("dep_caller"),
                        func_ty: fn_ty,
                        params: Vec::new(),
                        result: i32_ty,
                        effect: Effect::Pure,
                        body: HirBody::Block(HirBlock {
                            lines: Vec::from([HirLine {
                                expr: HirExpr {
                                    ty: i32_ty,
                                    kind: HirExprKind::Call {
                                        callee: FuncRef::User(
                                            String::from("dep_target"),
                                            Vec::new(),
                                            None,
                                        ),
                                        args: Vec::new(),
                                    },
                                    span,
                                },
                                drop_result: false,
                            }]),
                            ty: i32_ty,
                            span,
                        }),
                        span,
                    },
                    HirFunction {
                        doc: None,
                        name: String::from("dep_target"),
                        origin_name: String::from("dep_target"),
                        func_ty: fn_ty,
                        params: Vec::new(),
                        result: i32_ty,
                        effect: Effect::Pure,
                        body: HirBody::Block(HirBlock {
                            lines: Vec::from([HirLine {
                                expr: HirExpr {
                                    ty: i32_ty,
                                    kind: HirExprKind::LiteralI32(target_value),
                                    span,
                                },
                                drop_result: false,
                            }]),
                            ty: i32_ty,
                            span,
                        }),
                        span,
                    },
                ]),
                entry: None,
                externs: Vec::new(),
                string_literals: Vec::new(),
                traits: Vec::new(),
                impls: Vec::new(),
            },
            i32_ty,
        )
    }

    fn dep_i32_module_with_raw_wasm(
        types: &mut TypeCtx,
        name: &str,
        span: Span,
        lines: Vec<&str>,
    ) -> (HirModule, TypeId) {
        let i32_ty = types.i32();
        let fn_ty = types.function(Vec::new(), Vec::new(), i32_ty, Effect::Pure);
        (
            HirModule {
                functions: Vec::from([HirFunction {
                    doc: None,
                    name: String::from(name),
                    origin_name: String::from(name),
                    func_ty: fn_ty,
                    params: Vec::new(),
                    result: i32_ty,
                    effect: Effect::Pure,
                    body: HirBody::Wasm(WasmBlock {
                        lines: lines.into_iter().map(String::from).collect(),
                        span,
                    }),
                    span,
                }]),
                entry: None,
                externs: Vec::new(),
                string_literals: Vec::new(),
                traits: Vec::new(),
                impls: Vec::new(),
            },
            i32_ty,
        )
    }

    fn empty_i32_module(types: &mut TypeCtx) -> (HirModule, TypeId) {
        let i32_ty = types.i32();
        let fn_ty = types.function(Vec::new(), Vec::new(), i32_ty, Effect::Pure);
        (
            HirModule {
                functions: Vec::from([HirFunction {
                    doc: None,
                    name: String::from("main"),
                    origin_name: String::from("main"),
                    func_ty: fn_ty,
                    params: Vec::new(),
                    result: i32_ty,
                    effect: Effect::Pure,
                    body: HirBody::Block(HirBlock {
                        lines: Vec::from([HirLine {
                            expr: crate::hir::HirExpr {
                                ty: i32_ty,
                                kind: crate::hir::HirExprKind::LiteralI32(0),
                                span: Span::dummy(),
                            },
                            drop_result: false,
                        }]),
                        ty: i32_ty,
                        span: Span::dummy(),
                    }),
                    span: Span::dummy(),
                }]),
                entry: Some(String::from("main")),
                externs: Vec::new(),
                string_literals: Vec::new(),
                traits: Vec::new(),
                impls: Vec::new(),
            },
            i32_ty,
        )
    }

    fn module_calling_materialized_i32(
        types: &mut TypeCtx,
        callee_symbol: String,
    ) -> (HirModule, TypeId) {
        let i32_ty = types.i32();
        let fn_ty = types.function(Vec::new(), Vec::new(), i32_ty, Effect::Pure);
        (
            HirModule {
                functions: Vec::from([HirFunction {
                    doc: None,
                    name: String::from("main"),
                    origin_name: String::from("main"),
                    func_ty: fn_ty,
                    params: Vec::new(),
                    result: i32_ty,
                    effect: Effect::Pure,
                    body: HirBody::Block(HirBlock {
                        lines: Vec::from([HirLine {
                            expr: HirExpr {
                                ty: i32_ty,
                                kind: HirExprKind::Call {
                                    callee: FuncRef::User(callee_symbol, Vec::new(), None),
                                    args: Vec::new(),
                                },
                                span: Span::dummy(),
                            },
                            drop_result: false,
                        }]),
                        ty: i32_ty,
                        span: Span::dummy(),
                    }),
                    span: Span::dummy(),
                }]),
                entry: Some(String::from("main")),
                externs: Vec::new(),
                string_literals: Vec::new(),
                traits: Vec::new(),
                impls: Vec::new(),
            },
            i32_ty,
        )
    }

    fn append_dummy_i32_functions(types: &mut TypeCtx, module: &mut HirModule, count: usize) {
        let i32_ty = types.i32();
        for index in 0..count {
            let fn_ty = types.function(Vec::new(), Vec::new(), i32_ty, Effect::Pure);
            module.functions.push(HirFunction {
                doc: None,
                name: format!("dummy_{index}"),
                origin_name: format!("dummy_{index}"),
                func_ty: fn_ty,
                params: Vec::new(),
                result: i32_ty,
                effect: Effect::Pure,
                body: HirBody::Block(HirBlock {
                    lines: Vec::from([HirLine {
                        expr: HirExpr {
                            ty: i32_ty,
                            kind: HirExprKind::LiteralI32(0),
                            span: Span::dummy(),
                        },
                        drop_result: false,
                    }]),
                    ty: i32_ty,
                    span: Span::dummy(),
                }),
                span: Span::dummy(),
            });
        }
    }

    fn call_exported_main_i32(wasm: &[u8]) -> i32 {
        let engine = wasmi::Engine::default();
        let module = wasmi::Module::new(&engine, wasm).expect("generated wasm should validate");
        let linker = wasmi::Linker::new(&engine);
        let mut store = wasmi::Store::new(&engine, ());
        let instance = linker
            .instantiate(&mut store, &module)
            .expect("module should instantiate")
            .start(&mut store)
            .expect("module start should complete");
        let main = instance
            .get_typed_func::<(), i32>(&store, "main")
            .expect("main export should have unit -> i32 signature");
        main.call(&mut store, ())
            .expect("main call should execute successfully")
    }

    /// source fallback で完全な HIR と Resource IR を通った leaf function だけを
    #[test]
    fn neplobj_requires_a_relocation_for_implicit_allocation() {
        let mut types = TypeCtx::new();
        let (source_map, file) = source_map_for_math_module();
        let span = Span::new(file, 0, 0);
        let (mut module, i32_ty) = dep_i32_module_with_expr(
            &mut types,
            "dep_value",
            span,
            HirExprKind::LiteralI32(1),
        );
        let HirBody::Block(body) = &mut module.functions[0].body else {
            unreachable!()
        };
        let value = body.lines[0].expr.clone();
        body.lines.insert(0, HirLine {
            expr: HirExpr {
                ty: types.tuple(Vec::from([i32_ty, i32_ty])),
                kind: HirExprKind::TupleConstruct {
                    items: Vec::from([value.clone(), value]),
                },
                span,
            },
            drop_result: true,
        });
        let fragments = export_neplobj_direct_call_fragments_for_wasm(
            &types,
            &module,
            &source_map,
            CompileTarget::Wasm,
            BuildProfile::Debug,
            Some(0x5a),
            &[direct_call_export_request(link_symbol("dep_value", 0x21))],
        );
        assert!(fragments.is_empty());
    }

    /// direct-call `.neplobj` fragment として export する。key の selected body hash は
    /// Resource IR authority から作り、backend body は relocatable call を持たない形に限定する。
    #[test]
    fn neplobj_wasm_export_produces_leaf_direct_call_fragment() {
        let mut types = TypeCtx::new();
        let (source_map, file) = source_map_for_math_module();
        let span = Span::new(file, 0, 0);
        let (module, _) =
            dep_i32_module_with_expr(&mut types, "dep_value", span, HirExprKind::LiteralI32(7));
        let symbol = link_symbol("dep_value", 0x21);
        let request = direct_call_export_request(symbol.clone());

        let fragments = export_neplobj_direct_call_fragments_for_wasm(
            &types,
            &module,
            &source_map,
            CompileTarget::Wasm,
            BuildProfile::Debug,
            Some(0x5a),
            &[request],
        );

        assert_eq!(fragments.len(), 1);
        assert_eq!(fragments[0].key().link_symbol, symbol);
        assert_eq!(fragments[0].key().target_source_key_hash, 0x20);
        assert_eq!(fragments[0].key().dependency_public_surface_hash, 0x40);
        assert_eq!(fragments[0].key().source_capability_policy_hash, 0x50);
        let NeplObjDirectCallBackendFragment::Wasm(wasm_fragment) = fragments[0].backend();
        assert!(wasm_fragment.params().is_empty());
        assert_eq!(wasm_fragment.results(), &[NeplObjWasmValType::I32]);
        assert!(wasm_fragment.direct_call_relocations().is_empty());
        assert!(
            !wasm_fragment.function_body_bytes().is_empty(),
            "producer must return the wasm function body bytes generated from the checked HIR"
        );
    }

    /// raw `#wasm` body は、direct call を含まない leaf body に限って `.neplobj`
    /// fragment として保存できる。
    ///
    /// stdlib の小さな arithmetic wrapper は raw wasm body を使うことが多い。caller
    /// fragment がその wrapper を relocation target に持つ場合、target fragment を保存できないと
    /// link 時に dangling relocation になるため、raw leaf body を relocation なし payload にする。
    #[test]
    fn neplobj_wasm_export_produces_raw_wasm_leaf_fragment() {
        let mut types = TypeCtx::new();
        let (source_map, file) = source_map_for_math_module();
        let span = Span::new(file, 0, 0);
        let (module, _) =
            dep_i32_module_with_raw_wasm(&mut types, "raw_value", span, Vec::from(["i32.const 7"]));
        let symbol = link_symbol("raw_value", 0x21);

        let fragments = export_neplobj_direct_call_fragments_for_wasm(
            &types,
            &module,
            &source_map,
            CompileTarget::Wasm,
            BuildProfile::Debug,
            Some(0x5a),
            &[direct_call_export_request(symbol.clone())],
        );

        assert_eq!(fragments.len(), 1);
        assert_eq!(fragments[0].key().link_symbol, symbol);
        let NeplObjDirectCallBackendFragment::Wasm(wasm_fragment) = fragments[0].backend();
        assert!(wasm_fragment.direct_call_relocations().is_empty());
        assert!(!wasm_fragment.function_body_bytes().is_empty());
    }

    /// direct call だけを含む checked HIR は、call immediate を後段 linker が解決できる
    /// relocation として保持した `.neplobj` fragment にできる。offset は `Function` body
    /// encoding の段階で記録するため、payload bytes の opcode scan に依存しない。
    #[test]
    fn neplobj_wasm_export_produces_direct_call_relocation_fragment() {
        let mut types = TypeCtx::new();
        let (source_map, file) = source_map_for_math_module();
        let span = Span::new(file, 0, 0);
        let (dependency_module, _) = dep_i32_module_with_caller_and_target(&mut types, span, 9);
        let caller_symbol = link_symbol("dep_caller", 0x21);
        let target_symbol = link_symbol("dep_target", 0x22);

        let fragments = export_neplobj_direct_call_fragments_for_wasm(
            &types,
            &dependency_module,
            &source_map,
            CompileTarget::Wasm,
            BuildProfile::Debug,
            Some(0x5a),
            &[
                direct_call_export_request(caller_symbol.clone()),
                direct_call_export_request(target_symbol.clone()),
            ],
        );

        assert_eq!(fragments.len(), 2);
        let caller_fragment = fragments
            .iter()
            .find(|fragment| fragment.key().link_symbol == caller_symbol)
            .expect("caller fragment should be exported");
        let NeplObjDirectCallBackendFragment::Wasm(wasm_fragment) = caller_fragment.backend();
        assert_eq!(wasm_fragment.direct_call_relocations().len(), 1);
        assert_eq!(
            wasm_fragment.direct_call_relocations()[0],
            NeplObjWasmDirectCallRelocation {
                byte_offset: 2,
                target: target_symbol,
            }
        );

        let caller_materialized_symbol =
            materialized_callable_symbol_for_link_symbol(&caller_symbol);
        let (root_module, _) =
            module_calling_materialized_i32(&mut types, caller_materialized_symbol);
        let codegen =
            generate_wasm_with_neplobj_direct_call_fragments(&types, &root_module, &fragments)
                .expect("producer-created direct-call fragments should link");
        let wasm = codegen.bytes.expect("wasm bytes should be generated");
        assert_eq!(call_exported_main_i32(&wasm), 9);
    }

    /// producer は source path と origin 名が一意に一致する function だけを export する。
    /// 依頼された link symbol と異なる source file から body を借りると、別 module の
    /// dependency surface や capability policy を誤って key に入れるため fail-closed にする。
    #[test]
    fn neplobj_wasm_export_rejects_wrong_source_path() {
        let mut types = TypeCtx::new();
        let (source_map, file) = source_map_for_math_module();
        let span = Span::new(file, 0, 0);
        let (module, _) =
            dep_i32_module_with_expr(&mut types, "dep_value", span, HirExprKind::LiteralI32(7));
        let mut symbol = link_symbol("dep_value", 0x21);
        symbol.source_path = String::from("/stdlib/core/other.nepl");

        let fragments = export_neplobj_direct_call_fragments_for_wasm(
            &types,
            &module,
            &source_map,
            CompileTarget::Wasm,
            BuildProfile::Debug,
            Some(0x5a),
            &[direct_call_export_request(symbol)],
        );

        assert!(fragments.is_empty());
    }

    /// direct-call relocation は public link symbol を持つ対象だけへ張る。private helper や
    /// request に含まれない callable へ placeholder を作ると、artifact key の authority を
    /// 持たない body を link することになるため producer は fail-closed にする。
    #[test]
    fn neplobj_wasm_export_rejects_direct_call_to_unrequested_target() {
        let mut types = TypeCtx::new();
        let (source_map, file) = source_map_for_math_module();
        let span = Span::new(file, 0, 0);
        let (module, _) = dep_i32_module_with_caller_and_target(&mut types, span, 9);

        let fragments = export_neplobj_direct_call_fragments_for_wasm(
            &types,
            &module,
            &source_map,
            CompileTarget::Wasm,
            BuildProfile::Debug,
            Some(0x5a),
            &[direct_call_export_request(link_symbol("dep_caller", 0x21))],
        );

        assert!(fragments.is_empty());
    }

    /// `memo_call` と function value / indirect call は direct-call body fragment ではない。
    /// これらは function identity や private-cache proof を別に持つ必要があるため、同じ
    /// callable 名から作られた HIR でも direct-call producer は export しない。
    #[test]
    fn neplobj_wasm_export_rejects_non_direct_call_leaf_boundaries() {
        let mut types = TypeCtx::new();
        let (source_map, file) = source_map_for_math_module();
        let span = Span::new(file, 0, 0);
        let i32_ty = types.i32();
        let fn_ty = types.function(Vec::new(), Vec::new(), i32_ty, Effect::Pure);
        let identity = FunctionValueIdentity::new(
            String::from("dep_value"),
            None,
            fn_ty,
            Effect::Pure,
            Vec::new(),
        );
        let cases = Vec::from([
            HirExprKind::FnValue(identity.clone()),
            HirExprKind::MemoizedFunctionValue(identity.clone()),
            HirExprKind::CallIndirect {
                callee: Box::new(HirExpr {
                    ty: fn_ty,
                    kind: HirExprKind::FnValue(identity.clone()),
                    span,
                }),
                params: Vec::new(),
                result: i32_ty,
                effect: Effect::Pure,
                args: Vec::new(),
            },
            HirExprKind::Call {
                callee: FuncRef::User(String::from("other"), Vec::new(), None),
                args: Vec::new(),
            },
            HirExprKind::Call {
                callee: FuncRef::User(String::from("dep_value"), Vec::new(), None),
                args: Vec::from([HirExpr {
                    ty: fn_ty,
                    kind: HirExprKind::FnValue(identity.clone()),
                    span,
                }]),
            },
            HirExprKind::LiteralStr(0),
            HirExprKind::Intrinsic {
                name: String::from("private_cache_lookup"),
                type_args: Vec::new(),
                args: Vec::new(),
            },
        ]);
        for expr_kind in cases {
            let (module, _) = dep_i32_module_with_expr(&mut types, "dep_value", span, expr_kind);
            let fragments = export_neplobj_direct_call_fragments_for_wasm(
                &types,
                &module,
                &source_map,
                CompileTarget::Wasm,
                BuildProfile::Debug,
                Some(0x5a),
                &[direct_call_export_request(link_symbol("dep_value", 0x21))],
            );
            assert!(
                fragments.is_empty(),
                "direct-call producer must not export function-value, memo, indirect, call, string, or private-cache bodies"
            );
        }
    }

    /// fragment payload が wasm function index 空間へ登録できる場合だけ token を作る。
    /// relocation target は、同じ plan 内で後から追加される fragment も含めて解決する。
    #[test]
    fn neplobj_wasm_link_plan_resolves_fragment_relocations() {
        let mut types = TypeCtx::new();
        let (module, _) = empty_i32_module(&mut types);
        let target = link_symbol("dep_target", 0x22);
        let target_symbol = materialized_callable_symbol_for_link_symbol(&target);
        let caller = direct_call_fragment(
            "dep_caller",
            0x21,
            Vec::from([NeplObjWasmDirectCallRelocation {
                byte_offset: 2,
                target,
            }]),
        );
        let callee = direct_call_fragment("dep_target", 0x22, Vec::new());

        let tokens =
            plan_neplobj_direct_call_fragments_for_wasm(&types, &module, &[caller, callee])
                .expect("fragments should fit the current wasm assembly plan");

        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens[0].assigned_function_index, 1);
        assert_eq!(tokens[1].assigned_function_index, 2);
        assert_eq!(tokens[0].resolved_relocations.len(), 1);
        assert_eq!(
            tokens[0].resolved_relocations[0].target_symbol,
            target_symbol
        );
        assert_eq!(tokens[0].resolved_relocations[0].target_function_index, 2);
    }

    /// HIR / import が既に持つ function symbol と fragment symbol が衝突する場合、その payload は
    /// backend が消費できる artifact ではない。diagnostic 抑制へ進まず fail-closed に拒否する。
    #[test]
    fn neplobj_wasm_link_plan_rejects_duplicate_function_symbol() {
        let mut types = TypeCtx::new();
        let (mut module, i32_ty) = empty_i32_module(&mut types);
        let duplicate_symbol = link_symbol("dep_value", 0x21);
        module.functions[0].name = materialized_callable_symbol_for_link_symbol(&duplicate_symbol);
        let fragment = direct_call_fragment("dep_value", 0x21, Vec::new());

        let result = plan_neplobj_direct_call_fragments_for_wasm(&types, &module, &[fragment]);

        assert_eq!(
            result,
            Err(
                NeplObjWasmDirectCallLinkPlanReject::DuplicateFunctionSymbol {
                    symbol: module.functions[0].name.clone(),
                }
            )
        );
        assert_eq!(module.functions[0].result, i32_ty);
    }

    /// relocation target を現在の function index 空間で解決できない fragment は、body bytes を
    /// code section へ入れる前に拒否する。古い index を含む object をそのまま使わないための境界である。
    #[test]
    fn neplobj_wasm_link_plan_rejects_missing_relocation_target() {
        let mut types = TypeCtx::new();
        let (module, _) = empty_i32_module(&mut types);
        let missing = link_symbol("missing_dep", 0x99);
        let missing_symbol = materialized_callable_symbol_for_link_symbol(&missing);
        let fragment = direct_call_fragment(
            "dep_caller",
            0x21,
            Vec::from([NeplObjWasmDirectCallRelocation {
                byte_offset: 2,
                target: missing,
            }]),
        );
        let caller_symbol = String::from(fragment.materialized_symbol());

        let result = plan_neplobj_direct_call_fragments_for_wasm(&types, &module, &[fragment]);

        assert_eq!(
            result,
            Err(
                NeplObjWasmDirectCallLinkPlanReject::RelocationTargetMissing {
                    symbol: caller_symbol,
                    target_symbol: missing_symbol,
                }
            )
        );
    }

    /// 実際の `generate_wasm` が拒否する signature を、`.neplobj` link-plan だけが許可してはならない。
    /// extern の signature も同じ index 空間の一部なので、fragment を登録する前に fail-closed に止める。
    #[test]
    fn neplobj_wasm_link_plan_rejects_unsupported_extern_signature() {
        let mut types = TypeCtx::new();
        let (mut module, _) = empty_i32_module(&mut types);
        let never_ty = types.never();
        module.externs.push(HirExtern {
            module: String::from("env"),
            name: String::from("bad"),
            local_name: String::from("bad_extern"),
            params: Vec::from([never_ty]),
            result: types.unit(),
            effect: Effect::Impure,
            span: Span::dummy(),
        });
        let fragment = direct_call_fragment("dep_value", 0x21, Vec::new());

        let result = plan_neplobj_direct_call_fragments_for_wasm(&types, &module, &[fragment]);

        assert_eq!(
            result,
            Err(NeplObjWasmDirectCallLinkPlanReject::UnsupportedBackend {
                symbol: String::from("bad_extern"),
            })
        );
    }

    /// HIR function の signature 検査も、`generate_wasm` と link-plan token で同じ境界にする。
    /// token だけ成功すると後続の body insertion が実 module と異なる index map を前提にしてしまう。
    #[test]
    fn neplobj_wasm_link_plan_rejects_unsupported_function_signature() {
        let mut types = TypeCtx::new();
        let (mut module, _) = empty_i32_module(&mut types);
        let never_ty = types.never();
        let i32_ty = types.i32();
        module.functions[0].params = Vec::from([HirParam {
            name: String::from("never_value"),
            ty: never_ty,
            mutable: false,
        }]);
        module.functions[0].func_ty =
            types.function(Vec::new(), Vec::from([never_ty]), i32_ty, Effect::Pure);
        let fragment = direct_call_fragment("dep_value", 0x21, Vec::new());

        let result = plan_neplobj_direct_call_fragments_for_wasm(&types, &module, &[fragment]);

        assert_eq!(
            result,
            Err(NeplObjWasmDirectCallLinkPlanReject::UnsupportedBackend {
                symbol: String::from("main"),
            })
        );
    }

    /// link-plan token と body insertion を同じ backend 境界で通せる場合だけ、
    /// materialized direct call は実 wasm function として呼び出せる。
    #[test]
    fn neplobj_wasm_codegen_inserts_direct_call_fragment_body() {
        let mut types = TypeCtx::new();
        let caller_link_symbol = link_symbol("dep_value", 0x21);
        let caller_symbol = materialized_callable_symbol_for_link_symbol(&caller_link_symbol);
        let (module, _) = module_calling_materialized_i32(&mut types, caller_symbol);
        let fragment = direct_call_fragment_with_body(
            "dep_value",
            0x21,
            Vec::from([0x00, 0x41, 0x07, 0x0b]),
            Vec::new(),
        );

        let codegen =
            generate_wasm_with_neplobj_direct_call_fragments(&types, &module, &[fragment])
                .expect("direct-call fragment should be inserted into wasm codegen");
        let wasm = codegen.bytes.expect("wasm bytes should be generated");

        assert_eq!(call_exported_main_i32(&wasm), 7);
    }

    /// direct-call relocation は final module の function index で patch する。
    /// ここでは index が 127 を超える配置にし、LEB128 immediate の長さが変わる場合も検証する。
    #[test]
    fn neplobj_wasm_codegen_patches_fragment_direct_call_relocation() {
        let mut types = TypeCtx::new();
        let caller_link_symbol = link_symbol("dep_caller", 0x21);
        let caller_symbol = materialized_callable_symbol_for_link_symbol(&caller_link_symbol);
        let target_link_symbol = link_symbol("dep_target", 0x22);
        let (mut module, _) = module_calling_materialized_i32(&mut types, caller_symbol);
        append_dummy_i32_functions(&mut types, &mut module, 130);
        let caller = direct_call_fragment_with_body(
            "dep_caller",
            0x21,
            Vec::from([0x00, 0x10, 0x00, 0x0b]),
            Vec::from([NeplObjWasmDirectCallRelocation {
                byte_offset: 2,
                target: target_link_symbol,
            }]),
        );
        let target = direct_call_fragment_with_body(
            "dep_target",
            0x22,
            Vec::from([0x00, 0x41, 0x09, 0x0b]),
            Vec::new(),
        );

        let codegen =
            generate_wasm_with_neplobj_direct_call_fragments(&types, &module, &[caller, target])
                .expect("fragment relocation should be patched during wasm codegen");
        let wasm = codegen.bytes.expect("wasm bytes should be generated");

        assert_eq!(call_exported_main_i32(&wasm), 9);
    }

    /// relocation offset が call immediate の開始位置でなければ fragment を拒否する。
    /// producer は lowering 時に offset を作るが、永続 cache payload は壊れる可能性があるため、
    /// consumer 側も opcode 境界を検査して fail-closed にする。
    #[test]
    fn neplobj_wasm_codegen_rejects_relocation_offset_without_call_opcode() {
        let mut types = TypeCtx::new();
        let caller_link_symbol = link_symbol("dep_caller", 0x21);
        let caller_symbol = materialized_callable_symbol_for_link_symbol(&caller_link_symbol);
        let target_link_symbol = link_symbol("dep_target", 0x22);
        let (module, _) = module_calling_materialized_i32(&mut types, caller_symbol);
        let caller = direct_call_fragment_with_body(
            "dep_caller",
            0x21,
            Vec::from([0x00, 0x41, 0x09, 0x0b]),
            Vec::from([NeplObjWasmDirectCallRelocation {
                byte_offset: 2,
                target: target_link_symbol,
            }]),
        );
        let target = direct_call_fragment_with_body(
            "dep_target",
            0x22,
            Vec::from([0x00, 0x41, 0x09, 0x0b]),
            Vec::new(),
        );

        let result =
            generate_wasm_with_neplobj_direct_call_fragments(&types, &module, &[caller, target]);
        let Err(diagnostics) = result else {
            panic!("relocation offset without call opcode must be rejected");
        };

        assert!(diagnostics.iter().any(|diagnostic| diagnostic.code
            == crate::diagnostic_codes::DiagnosticCode::Backend(
                crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::NeplObjDirectCallLinkInvalid,
                ),
            )));
    }

    /// relocation offset が call immediate を指していても、既存 immediate 自体が壊れている
    /// fragment は拒否する。cache payload は backend feature set だけでなく body encoding も
    /// 現在の patcher が理解できる形でなければならない。
    #[test]
    fn neplobj_wasm_codegen_rejects_invalid_relocation_immediate() {
        let mut types = TypeCtx::new();
        let caller_link_symbol = link_symbol("dep_caller", 0x21);
        let caller_symbol = materialized_callable_symbol_for_link_symbol(&caller_link_symbol);
        let target_link_symbol = link_symbol("dep_target", 0x22);
        let (module, _) = module_calling_materialized_i32(&mut types, caller_symbol);
        let caller = direct_call_fragment_with_body(
            "dep_caller",
            0x21,
            Vec::from([0x00, 0x10, 0x80, 0x80, 0x80, 0x80, 0x80, 0x0b]),
            Vec::from([NeplObjWasmDirectCallRelocation {
                byte_offset: 2,
                target: target_link_symbol,
            }]),
        );
        let target = direct_call_fragment_with_body(
            "dep_target",
            0x22,
            Vec::from([0x00, 0x41, 0x09, 0x0b]),
            Vec::new(),
        );

        let result =
            generate_wasm_with_neplobj_direct_call_fragments(&types, &module, &[caller, target]);
        let Err(diagnostics) = result else {
            panic!("invalid relocation immediate must be rejected");
        };

        assert!(diagnostics.iter().any(|diagnostic| diagnostic.code
            == crate::diagnostic_codes::DiagnosticCode::Backend(
                crate::diagnostic_codes::BackendDiagnosticCode::Wasm(
                    crate::diagnostic_codes::WasmDiagnosticCode::NeplObjDirectCallLinkInvalid,
                ),
            )));
    }
    /// aggregate の初期化は payload サイズに比例する命令列を生成しない。
    #[test]
    fn aggregate_zero_uses_constant_size_bulk_memory_sequence() {
        let mut instructions = Vec::new();
        emit_zero_linear_bytes(3, 1_000_000, &mut instructions);

        assert_eq!(instructions.len(), 4);
        assert!(matches!(instructions[0], Instruction::LocalGet(3)));
        assert!(matches!(instructions[1], Instruction::I32Const(0)));
        assert!(matches!(instructions[2], Instruction::I32Const(1_000_000)));
        assert!(matches!(instructions[3], Instruction::MemoryFill(0)));
    }

    /// aggregate の move copy は overlap を含めて memory.copy の意味論を使う。
    #[test]
    fn aggregate_copy_uses_constant_size_bulk_memory_sequence() {
        let mut instructions = Vec::new();
        emit_copy_linear_bytes(1, 4, 2, 8, 1_000_000, &mut instructions);

        assert_eq!(instructions.len(), 8);
        assert!(matches!(instructions[0], Instruction::LocalGet(1)));
        assert!(matches!(instructions[3], Instruction::LocalGet(2)));
        assert!(matches!(instructions[6], Instruction::I32Const(1_000_000)));
        assert!(matches!(
            instructions[7],
            Instruction::MemoryCopy {
                dst_mem: 0,
                src_mem: 0
            }
        ));
    }

    /// zero-byte aggregate は address 評価も memory operation も生成しない。
    #[test]
    fn zero_size_aggregate_memory_operations_emit_nothing() {
        let mut instructions = Vec::new();
        emit_zero_linear_bytes(1, 0, &mut instructions);
        emit_copy_linear_bytes(1, 0, 2, 0, 0, &mut instructions);

        assert!(instructions.is_empty());
    }

    /// backend が生成する bulk-memory sequence は既定 target feature で妥当な Wasm になる。
    #[test]
    fn aggregate_bulk_memory_sequence_validates() {
        let mut module = Module::new();
        let mut types = TypeSection::new();
        types.ty().function([], []);
        module.section(&types);
        let mut functions = FunctionSection::new();
        functions.function(0);
        module.section(&functions);
        let mut memory = MemorySection::new();
        memory.memory(MemoryType {
            minimum: 1,
            maximum: None,
            memory64: false,
            shared: false,
            page_size_log2: None,
        });
        module.section(&memory);
        let mut body = Function::new([]);
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::I32Const(16));
        body.instruction(&Instruction::MemoryFill(0));
        body.instruction(&Instruction::I32Const(16));
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::I32Const(16));
        body.instruction(&Instruction::MemoryCopy {
            dst_mem: 0,
            src_mem: 0,
        });
        body.instruction(&Instruction::End);
        let mut code = CodeSection::new();
        code.function(&body);
        module.section(&code);

        wasmparser::Validator::new()
            .validate_all(&module.finish())
            .expect("aggregate bulk-memory sequence must validate");
    }
}
