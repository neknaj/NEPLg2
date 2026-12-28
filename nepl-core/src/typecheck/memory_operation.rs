//! 標準ライブラリの定義本体と型が同じメモリ操作を示すことを確認する。
//! 同じ綴りを持つ整数アドレスの操作と MemPtr の操作は第 1 引数で区別する。

use alloc::format;

use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::EffectDiagnosticCode;
use crate::effects::{raw_memory_op_from_name, MemoryOverload, RawMemoryOp};
use crate::hir::selected_definitions::SelectedDefinitions;
use crate::hir::{HirBody, HirExprKind, HirExtern, HirFunction};
use crate::resource_primitives::type_is_raw_pointer;
use crate::types::{TypeCtx, TypeId, TypeKind};

/// Option と Result は型引数を含めて照合する。
fn returns(types: &TypeCtx, result: TypeId, name: &str, expected: &[TypeId]) -> bool {
    let TypeKind::Apply { base, args } = types.get_ref(types.resolve_named_type_id(result)) else {
        return false;
    };
    matches!(types.get_ref(types.resolve_named_type_id(*base)), TypeKind::Enum { name: actual, .. } if actual == name)
        && args.len() == expected.len()
        && args
            .iter()
            .zip(expected)
            .all(|(&a, &b)| types.same_type(a, b))
}

pub(super) fn operation(
    types: &TypeCtx,
    name: &str,
    params: &[TypeId],
    result: TypeId,
) -> Option<RawMemoryOp> {
    let Some(kind) = MemoryOverload::from_name(name) else {
        let operation = raw_memory_op_from_name(name)?;
        if matches!(operation, RawMemoryOp::BulkCopy | RawMemoryOp::BulkMove) {
            let [dst, src, count] = params else { return None };
            if !types.same_type(*count, types.i32()) || !types.same_type(*dst, *src) {
                return None;
            }
            let raw = types.same_type(*dst, types.i32()) && types.same_type(result, types.unit());
            let typed = type_is_raw_pointer(types, *dst) && type_is_raw_pointer(types, *src)
                && returns(types, result, "Result", &[types.unit(), types.str()]);
            if !raw && !typed {
                return None;
            }
        }
        return Some(operation);
    };
    let (address, rest) = params.split_first()?;
    let (byte, word) = kind.operations();
    if types.same_type(*address, types.i32()) {
        // core/mem/raw の load と store は任意の要素型を受け取る。
        return match (kind, rest) {
            (MemoryOverload::Load, []) => Some(word),
            (MemoryOverload::Store, [_]) if types.same_type(result, types.unit()) => Some(word),
            _ => None,
        };
    }
    if !type_is_raw_pointer(types, *address) {
        return None;
    }
    match (kind, rest) {
        (MemoryOverload::Load, []) if returns(types, result, "Option", &[types.i32()]) => {}
        (MemoryOverload::Store, [_]) | (MemoryOverload::Fill, [_, _])
            if rest.iter().all(|&ty| types.same_type(ty, types.i32()))
                && returns(types, result, "Result", &[types.unit(), types.str()]) => {}
        _ => return None,
    }
    let TypeKind::Apply { args, .. } = types.get_ref(types.resolve_named_type_id(*address)) else {
        return None;
    };
    match args.as_slice() {
        [ty] if types.same_type(*ty, types.u8()) => Some(byte),
        [ty] if types.same_type(*ty, types.i32()) => Some(word),
        _ => None,
    }
}

/// 整数アドレスの直接操作だけを対象にする。通常の関数による委譲や
/// LLVM の線形メモリ管理は複数の命令から成り、個別の命令には対応しない。
pub(super) fn selected_body_diagnostic(
    types: &TypeCtx,
    function: &HirFunction,
) -> Option<Diagnostic> {
    let operation = raw_helper(types, function)?;
    let action = match operation {
        RawMemoryOp::Load | RawMemoryOp::LoadU8 => "read from memory",
        RawMemoryOp::Store | RawMemoryOp::StoreU8 => "write to memory",
        RawMemoryOp::BulkCopy => "copy a range of bytes",
        RawMemoryOp::BulkMove => "move a range of bytes",
        _ => return None,
    };
    let (target, span) = match &function.body {
        HirBody::Wasm(body) => ("Wasm", body.span),
        HirBody::LlvmIr(body) => ("LLVM", body.span),
        HirBody::Block(_) => return None,
    };
    if crate::source_capability::selected_raw_body_supports_operation(&function.body, operation) {
        return None;
    }
    Some(super::diagnostics::effect_error(
        EffectDiagnosticCode::RawBodyTargetMismatch,
        format!(
            "the memory operations in the {target} body do not match `{}`",
            function.origin_name
        ),
        span,
    )
    .with_secondary_label(function.span, Some(format!(
        "calls to this function must {action}"
    )))
    .with_help(format!(
        "check the selected {target} body for missing or conflicting memory instructions"
    )))
}

/// 低水準の演算には、整数アドレスを受け取り、定義位置で演算が確認された本体を使う。
/// 一括書き込みは、標準ライブラリが低水準の書き込みを反復する通常の関数である。
fn raw_helper(types: &TypeCtx, function: &HirFunction) -> Option<RawMemoryOp> {
    let operation = function.raw_memory_op?;
    let shape = match operation {
        RawMemoryOp::Load | RawMemoryOp::LoadU8 => (1, types.i32()),
        RawMemoryOp::Store | RawMemoryOp::StoreU8 => (2, types.unit()),
        RawMemoryOp::Fill | RawMemoryOp::FillBytes
        | RawMemoryOp::BulkCopy | RawMemoryOp::BulkMove => (3, types.unit()),
        _ => return None,
    };
    if matches!(function.body, HirBody::Block(_))
        && !matches!(operation, RawMemoryOp::Fill | RawMemoryOp::FillBytes)
    {
        return None;
    }
    (function.params.len() == shape.0
        && function.params.iter().all(|p| types.same_type(p.ty, types.i32()))
        && types.same_type(function.result, shape.1))
        .then_some(operation)
}

/// 型付きの読み書きと一括処理は、選択した低水準の定義が同じ演算を持つ場合に限る。
/// 外部関数、関数値、同名の通常関数、型の異なる定義からは根拠を取得しない。
pub(super) fn confirm_typed_bodies(
    types: &TypeCtx,
    functions: &mut [HirFunction],
    externs: &[HirExtern],
) {
    let typed_operation = |function: &HirFunction| {
        let operation = function.raw_memory_op?;
        if MemoryOverload::from_operation(operation).is_none()
            && !matches!(operation, RawMemoryOp::BulkCopy | RawMemoryOp::BulkMove)
        {
            return None;
        }
        type_is_raw_pointer(types, function.params.first()?.ty).then_some(operation)
    };
    if !functions.iter().any(|f| typed_operation(f).is_some()) {
        return;
    }
    let helpers = SelectedDefinitions::candidates(functions, externs, |f| raw_helper(types, f))
        .into_owned();
    for function in functions {
        let Some(operation) = typed_operation(function) else { continue };
        let mut found = false;
        let mut conflicting = false;
        super::hir_visit::visit(function, |expr| {
            if let HirExprKind::Call { callee, .. } = &expr.kind {
                if let Some(actual) = helpers.lookup(callee) {
                    found |= actual == operation;
                    conflicting |= actual != operation;
                }
            }
        });
        if !found || conflicting {
            function.raw_memory_op = None;
        }
    }
}
