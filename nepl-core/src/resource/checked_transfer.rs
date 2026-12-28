//! 型付き転送の初期化範囲を、選択した本体の書き込みと戻り値から確定する。
//! release 要件だけでは、転送バイト数も、成功時に実行した操作も分からない。

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::ast::Effect;
use crate::layout::storage_size_bytes;
use crate::resource_primitives::type_is_raw_pointer;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::model::{
    AggregateKind, EffectOp, Place, RawMemoryOp, ResourceCallTarget, ResourceConditionFact,
    ResourceExprKind, ResourceFunction, ResourceModule, ResourceOp, ResourceScalar, ResourceTerminator,
};
use super::place_utils::enum_payload_type;
use super::result_variant::ResultVariant;
use super::scalar_primitive::I32ArithmeticPrimitive;
use super::type_var::type_contains_unbound_var;
use super::variant_name::variant_names_match;

mod boundary;
pub(super) use boundary::CheckedTransfer;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome<'a> {
    Error,
    Transfer(RawMemoryOp),
    Forward(&'a str, Option<RawMemoryOp>),
}

impl<'a> Outcome<'a> {
    fn merge(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::Error, result) | (result, Self::Error) => Some(result),
            (left, right) if left == right => Some(left),
            _ => None,
        }
    }
}

/// 引数と戻り値を変えずに渡す関数には、呼び出し先で確認した保証だけを伝える。
/// 呼び出し順に依存せず、根拠のない循環には保証を与えない。
pub(super) fn collect<'a>(
    module: &'a ResourceModule,
    types: &TypeCtx,
) -> BTreeMap<&'a str, RawMemoryOp> {
    let mut direct = Vec::new();
    let mut callers = BTreeMap::<&str, Vec<_>>::new();
    for function in &module.functions {
        match inspect(function, types) {
            Some(Outcome::Transfer(op)) => direct.push((function.name.as_str(), op)),
            Some(Outcome::Forward(callee, expected)) => {
                callers.entry(callee).or_default().push((function.name.as_str(), expected));
            }
            _ => {}
        }
    }
    let mut proven = BTreeMap::new();
    while let Some((name, op)) = direct.pop() {
        if proven.insert(name, op).is_some() {
            continue;
        }
        for (caller, expected) in callers.remove(name).unwrap_or_default() {
            if expected.is_none_or(|e| e == op) {
                direct.push((caller, op));
            }
        }
    }
    proven
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Dst,
    Src,
    Count,
    DstAddress,
    SrcAddress,
    Width,
    Bytes,
}

type Values<'a> = BTreeMap<&'a Place, Value>;

fn inspect<'a>(function: &'a ResourceFunction, types: &TypeCtx) -> Option<Outcome<'a>> {
    let [dst, src, count] = function.params.as_slice() else { return None };
    if function.effect != Effect::Pure
        || !type_is_raw_pointer(types, dst.ty)
        || !types.same_type(dst.ty, src.ty)
        || !types.same_type(count.ty, types.i32())
        || dst.mutable
        || src.mutable
        || count.mutable
        || !types.same_type(
            enum_payload_type(types, function.result, ResultVariant::Ok.name())?,
            types.unit(),
        )
    {
        return None;
    }
    let TypeKind::Apply { args, .. } = types.get_ref(types.resolve_id(dst.ty)) else { return None };
    let [element] = args.as_slice() else { return None };
    let [block] = function.blocks.as_slice() else { return None };
    let ResourceTerminator::Return { value: Some(result), .. } = &block.terminator else {
        return None;
    };
    let width = if type_contains_unbound_var(types, *element) {
        None
    } else {
        Some(i32::try_from(storage_size_bytes(types, *element)).ok()?)
    };
    let values = BTreeMap::from([
        (&dst.place, Value::Dst),
        (&src.place, Value::Src),
        (&count.place, Value::Count),
    ]);
    let transfer = Transfer { types, element: *element, width };
    transfer.path(&block.ops, result, values, 0)
}

struct Transfer<'a> {
    types: &'a TypeCtx,
    element: TypeId,
    width: Option<i32>,
}

/// 呼び出し側が初期化済みの範囲を追加するのは、要素数、要素幅ともに正のときだけである。
fn positive_path(condition: &ResourceConditionFact, values: &Values<'_>) -> Option<bool> {
    use ResourceConditionFact::*;
    let (place, branch) = match condition {
        Constant(value) => return Some(*value),
        EqZero { place } | Negative { place } | NonPositive { place } => (place, false),
        NeZero { place } | NonNegative { place } | Positive { place } => (place, true),
        _ => return None,
    };
    matches!(values.get(place), Some(Value::Count | Value::Width)).then_some(branch)
}

/// 正の要素数と幅では到達しない分岐でも、転送先に書き込む可能性を排除する。
fn no_access(ops: &[ResourceOp]) -> bool {
    ops.iter().all(|op| matches!(
        op,
        ResourceOp::Expr { .. }
            | ResourceOp::EndScope { .. }
            | ResourceOp::Construct { .. }
            | ResourceOp::Read { .. }
    ))
}

impl Transfer<'_> {
    fn path<'a>(
        &self,
        ops: &'a [ResourceOp],
        result: &Place,
        mut values: Values<'a>,
        depth: usize,
    ) -> Option<Outcome<'a>> {
        use Value::*;
        if depth > 64 {
            return None;
        }
        let mut transfer = None;
        let mut pending = None;
        let mut outcome = None;
        for op in ops {
            match op {
                ResourceOp::EndScope { .. }
                | ResourceOp::RawAddressView { .. }
                | ResourceOp::RawAddressAlias { .. }
                | ResourceOp::CallEffect { .. } => {}
                ResourceOp::Expr { kind, output, .. } => {
                    let is_width = match kind {
                        ResourceExprKind::LayoutSizeOf(ty) => self.types.same_type(*ty, self.element),
                        ResourceExprKind::LiteralI32(n) => self.width == Some(*n),
                        _ => false,
                    };
                    if is_width {
                        values.insert(output, Width);
                    }
                }
                _ if outcome.is_some() => return None,
                ResourceOp::Read { source, output, .. }
                | ResourceOp::DeclareLocal {
                    place: output, initializer: Some(source), mutable: false, ..
                } => {
                    if let Some(value) = values.get(source).copied() {
                        values.insert(output, value);
                    }
                }
                ResourceOp::Call { target, output, effect, args, .. } => {
                    let operation = match effect {
                        EffectOp::UnsafeMemory {
                            operation: op @ (RawMemoryOp::BulkCopy | RawMemoryOp::BulkMove),
                        } => Some(*op),
                        _ if effect.is_proof_pure() => None,
                        _ => return None,
                    };
                    match args.as_slice() {
                        [dst, src, count] if output == result
                            && values.get(dst) == Some(&Dst)
                            && values.get(src) == Some(&Src)
                            && values.get(count) == Some(&Count)
                            && transfer.is_none() =>
                        {
                            let ResourceCallTarget::User { name, .. } = target else { return None };
                            outcome = Some(Outcome::Forward(name, operation));
                        }
                        // 低水準の呼び出しは同じ出力の RawMemory が演算と引数を記録する。
                        [dst, src, len] if operation.is_some()
                            && [dst, src, len].iter().all(|a| self.types.same_type(a.ty, self.types.i32()))
                            && self.types.same_type(output.ty, self.types.unit())
                            && pending.is_none() =>
                        {
                            pending = Some((output, operation?, args));
                        }
                        _ if operation.is_some() => return None,
                        [pointer] if matches!(
                            target,
                            ResourceCallTarget::User { non_owning_address_view: true, .. }
                        )
                            && self.types.same_type(output.ty, self.types.i32()) =>
                        {
                            let address = match values.get(pointer)? {
                                Dst => DstAddress,
                                Src => SrcAddress,
                                _ => return None,
                            };
                            values.insert(output, address);
                        }
                        [left, right]
                            if target.scalar() == Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Mul)) =>
                        {
                            if matches!((values.get(left), values.get(right)),
                                (Some(Count), Some(Width)) | (Some(Width), Some(Count)))
                            {
                                values.insert(output, Bytes);
                            }
                        }
                        // 分岐条件や上限値の計算結果は、転送量の根拠には採用しない。
                        _ if target.scalar().is_some()
                            || self.types.same_type(output.ty, self.types.i32())
                                && args.iter().all(|arg| self.types.same_type(arg.ty, self.types.i32())) => {}
                        _ => return None,
                    }
                }
                ResourceOp::RawMemory { operation, args, output, .. } => {
                    if pending.take() != Some((output, *operation, args)) {
                        return None;
                    }
                    let [dst, src, len] = args.as_slice() else { return None };
                    if !matches!(operation, RawMemoryOp::BulkCopy | RawMemoryOp::BulkMove)
                        || transfer.is_some()
                        || values.get(dst) != Some(&DstAddress)
                        || values.get(src) != Some(&SrcAddress)
                        || !(values.get(len) == Some(&Bytes)
                            || self.width == Some(1) && values.get(len) == Some(&Count))
                    {
                        return None;
                    }
                    transfer = Some(*operation);
                }
                ResourceOp::Construct {
                    kind: AggregateKind::Enum { variant, .. }, output, ..
                } if output == result => {
                    outcome = Some(if variant_names_match(variant, ResultVariant::Ok.name()) {
                        Outcome::Transfer(transfer?)
                    } else if transfer.is_none() {
                        Outcome::Error
                    } else {
                        return None;
                    });
                }
                ResourceOp::Branch {
                    output, condition_fact, then_ops, then_value, else_ops, else_value, ..
                } if output == result && transfer.is_none() => {
                    let branch = condition_fact.as_ref().and_then(|fact| positive_path(fact, &values));
                    let values = core::mem::take(&mut values);
                    outcome = Some(match branch {
                        Some(true) if no_access(else_ops) => {
                            self.path(then_ops, then_value, values, depth + 1)?
                        }
                        Some(false) if no_access(then_ops) => {
                            self.path(else_ops, else_value, values, depth + 1)?
                        }
                        Some(_) => return None,
                        None => {
                            let yes = self.path(then_ops, then_value, values.clone(), depth + 1)?;
                            let no = self.path(else_ops, else_value, values, depth + 1)?;
                            yes.merge(no)?
                        }
                    });
                }
                _ => return None,
            }
        }
        if pending.is_some() { return None; }
        outcome
    }
}
