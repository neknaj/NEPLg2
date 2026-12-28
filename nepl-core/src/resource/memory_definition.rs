use alloc::collections::BTreeSet;

use crate::ast::Effect;
use crate::hir::{FuncRef, HirBody, HirExpr, HirExprKind, HirFunction, HirLine, HirModule};
use crate::intrinsic_kinds::{FieldAccessorKind, ScalarIntrinsicKind};
use crate::hir::selected_definitions::{ungroup, SelectedDefinitions};
use crate::resource_primitives::{
    type_is_owner_token, type_is_raw_pointer, CompilerMemoryFieldSpec, MemoryHelperPrimitive as Op,
};
use crate::types::{TypeCtx, TypeId};

use super::lower_raw_address_place::reference_target_type;
use super::place_utils::enum_payload_type;
use super::result_variant::ResultVariant;
use super::scalar_definition::ScalarDefinitions;
use super::scalar_primitive::I32ArithmeticPrimitive;
use super::variant_name::variant_names_match;

/// 型付きの構築と射影を先に認定し、それを組み合わせた公開関数を照合する。
/// 通常の関数の名前、ファイル名、宣言順は演算の根拠に含めない。
pub(super) struct MemoryDefinitions<'a>(SelectedDefinitions<'a, Op>);

impl<'a> MemoryDefinitions<'a> {
    pub(super) fn new(
        module: &'a HirModule,
        functions: &SelectedDefinitions<'a>,
        types: &TypeCtx,
        scalars: &ScalarDefinitions<'_>,
    ) -> Self {
        let mut wrappers = alloc::vec::Vec::new();
        let mut definitions = Self(functions.classify(|function| {
            let HirBody::Block(block) = &function.body else { return None };
            if function.effect != Effect::Pure || function.raw_memory_op.is_some()
                || function.params.iter().any(|p| p.mutable)
            {
                return None;
            }
            let op = signature(types, function.params.iter().map(|p| p.ty), function.result)?;
            let (last, bindings) = block.lines.split_last()?;
            if last.drop_result {
                return None;
            }
            if matches!(op, Op::MemPtrAdd | Op::RegionPtr | Op::RegionPtrAt) {
                wrappers.push((function, op, bindings, &last.expr));
                return None;
            }
            (bindings.is_empty() && primitive(op, function, &last.expr, module)).then_some(op)
        }));
        for (function, op, bindings, result) in wrappers {
            let body = Wrapper { function, bindings, types, scalars, definitions: &definitions };
            if body.proves(op, result) {
                definitions.0.insert(function, op);
            }
        }
        definitions
    }

    pub(super) fn operation(
        &self,
        callee: &FuncRef,
        args: &[HirExpr],
        result: TypeId,
        types: &TypeCtx,
    ) -> Option<Op> {
        let (_, op) = self.0.lookup(callee)?;
        (signature(types, args.iter().map(|arg| arg.ty), result)? == op).then_some(op)
    }
}

/// intrinsic の識別子は HirExprKind::Intrinsic である場合だけ解釈する。
pub(super) fn intrinsic_memory_helper(name: &str) -> Option<Op> {
    match ScalarIntrinsicKind::from_intrinsic_name(name)? {
        ScalarIntrinsicKind::StrAddr => Some(Op::StrAddr),
        ScalarIntrinsicKind::StrFromAddrUnchecked => Some(Op::StrFromAddrUnchecked),
        _ => None,
    }
}

fn signature(types: &TypeCtx, mut args: impl Iterator<Item = TypeId>, result: TypeId) -> Option<Op> {
    let first = types.resolve_id(args.next()?);
    let second = args.next().map(|ty| types.resolve_id(ty));
    if args.next().is_some() || second.is_some_and(|ty| ty != types.i32()) {
        return None;
    }
    let result = types.resolve_id(result);
    if first == types.i32() {
        return match second {
            None if type_is_raw_pointer(types, result) => Some(Op::MemPtrWrap),
            Some(_) if type_is_owner_token(types, result) => Some(Op::RegionNew),
            _ => None,
        };
    }
    if type_is_raw_pointer(types, first) {
        return match second {
            None if result == types.i32() => Some(Op::MemPtrAddr),
            Some(_) if type_is_raw_pointer(types, result) => Some(Op::MemPtrAdd),
            _ => None,
        };
    }
    let base = reference_target_type(types, first)?;
    if !type_is_owner_token(types, base) {
        return (second.is_none() && type_is_raw_pointer(types, base) && result == types.i32())
            .then_some(Op::MemPtrAddr);
    }
    match second {
        None if type_is_raw_pointer(types, result) => Some(Op::RegionPtr),
        None if reference_target_type(types, result).is_some_and(|ty| types.resolve_id(ty) == types.i32()) => {
            Some(Op::RegionTokenRawRef)
        }
        Some(_) if enum_payload_type(types, result, ResultVariant::Ok.name())
            .is_some_and(|ty| type_is_raw_pointer(types, ty)) => Some(Op::RegionPtrAt),
        _ => None,
    }
}

fn parameter(function: &HirFunction, expr: &HirExpr, index: usize) -> bool {
    matches!(&expr.kind, HirExprKind::Var(name) if function.params.get(index).is_some_and(|p| *name == p.name))
}

fn primitive(op: Op, function: &HirFunction, expr: &HirExpr, module: &HirModule) -> bool {
    match (&expr.kind, op) {
        (HirExprKind::StructConstruct { fields, .. }, Op::MemPtrWrap | Op::RegionNew) => {
            fields.len() == function.params.len()
                && fields.iter().enumerate().all(|(i, field)| parameter(function, field, i))
        }
        (_, Op::MemPtrAddr | Op::RegionTokenRawRef) => {
            let (field, accessor) = match (&expr.kind, op) {
                (HirExprKind::Deref(inner), Op::MemPtrAddr) => (&**inner, FieldAccessorKind::GetRef),
                (_, Op::MemPtrAddr) => (expr, FieldAccessorKind::Get),
                _ => (expr, FieldAccessorKind::GetRef),
            };
            let HirExprKind::Intrinsic { name, args, .. } = &field.kind else { return false };
            let [owner, selector] = args.as_slice() else { return false };
            let HirExprKind::LiteralStr(index) = selector.kind else { return false };
            FieldAccessorKind::from_intrinsic_name(name) == Some(accessor)
                && parameter(function, owner, 0)
                && module.string_literals.get(index as usize)
                    .is_some_and(|s| s == CompilerMemoryFieldSpec::RawI32.name())
        }
        _ => false,
    }
}

/// 公開 API の返り値が指す位置を、不変の局所束縛から逆にたどる。
/// 検査に失敗する分岐では、成功値のポインタは存在しない。
struct Wrapper<'a, 'm> {
    function: &'a HirFunction,
    bindings: &'a [HirLine],
    types: &'a TypeCtx,
    scalars: &'a ScalarDefinitions<'m>,
    definitions: &'a MemoryDefinitions<'m>,
}

impl Wrapper<'_, '_> {
    fn proves(&self, op: Op, result: &HirExpr) -> bool {
        let mut locals = BTreeSet::new();
        for line in self.bindings {
            let HirExprKind::Let { name, mutable: false, .. } = &line.expr.kind else { return false };
            if self.function.params.iter().any(|p| p.name == *name) || !locals.insert(name) {
                return false;
            }
        }
        let pointer = if op == Op::RegionPtrAt {
            let HirExprKind::If { then_branch, else_branch, .. } = &result.kind else { return false };
            let Some((success, Some(payload))) = variant(then_branch) else { return false };
            let Some((failure, _)) = variant(else_branch) else { return false };
            if !variant_names_match(success, ResultVariant::Ok.name())
                || variant_names_match(failure, ResultVariant::Ok.name())
            {
                return false;
            }
            payload
        } else {
            result
        };
        let Some(address) = self.operand(pointer, Op::MemPtrWrap) else { return false };
        let base = if op == Op::RegionPtr {
            address
        } else {
            let HirExprKind::Call { callee, args } = &address.kind else { return false };
            let [base, offset] = args.as_slice() else { return false };
            if self.scalars.arithmetic(callee, args, address.ty, self.types) != Some(I32ArithmeticPrimitive::Add)
                || !parameter(self.function, offset, 1)
            {
                return false;
            }
            self.value(base)
        };
        let source = if op == Op::MemPtrAdd {
            self.operand(base, Op::MemPtrAddr)
        } else {
            let HirExprKind::Deref(inner) = &base.kind else { return false };
            self.operand(inner, Op::RegionTokenRawRef)
        };
        source.is_some_and(|input| parameter(self.function, input, 0))
    }

    fn operand<'a>(&'a self, expr: &'a HirExpr, op: Op) -> Option<&'a HirExpr> {
        let HirExprKind::Call { callee, args } = &expr.kind else { return None };
        let [arg] = args.as_slice() else { return None };
        (self.definitions.operation(callee, args, expr.ty, self.types)? == op)
            .then(|| self.value(arg))
    }

    fn value<'a>(&'a self, expr: &'a HirExpr) -> &'a HirExpr {
        let HirExprKind::Var(name) = &expr.kind else { return expr };
        self.bindings.iter().find_map(|line| match &line.expr.kind {
            HirExprKind::Let { name: found, value, .. } if found == name => Some(&**value),
            _ => None,
        }).unwrap_or(expr)
    }
}

fn variant(expr: &HirExpr) -> Option<(&str, Option<&HirExpr>)> {
    let expr = ungroup(expr)?;
    let HirExprKind::EnumConstruct { variant, payload, .. } = &expr.kind else { return None };
    Some((variant.as_str(), payload.as_deref()))
}
