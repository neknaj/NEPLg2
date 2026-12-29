//! 関数値が初期化式、引数、フィールドを通る場合の呼び出し先を追跡する。
//! 変更可能な束縛や未確定の選択があれば、間接呼び出しの参照先は未確定とする。

use alloc::collections::BTreeMap;
use alloc::string::String;

use crate::hir::{HirExpr, HirExprKind, HirFunction};
use crate::intrinsic_kinds::FieldAccessorKind;
use crate::types::{TypeCtx, TypeId, TypeKind};

/// 呼び出し先が確定しているフィールドだけを保持する。要素番号は宣言順であり、
/// 型引数によって変化するバイト位置には依存しない。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum KnownValue {
    Function(String),
    Fields(BTreeMap<usize, KnownValue>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Bindings(BTreeMap<String, KnownValue>);

pub(super) struct Lookup<'a> {
    pub types: &'a TypeCtx,
    pub strings: &'a [String],
}

impl Bindings {
    pub(super) fn remove(&mut self, name: &str) {
        self.0.remove(name);
    }

    pub(super) fn bind(&mut self, name: &str, value: Option<KnownValue>) {
        if let Some(value) = value {
            self.0.insert(String::from(name), value);
        } else {
            self.remove(name);
        }
    }

    pub(super) fn for_call(
        &self,
        function: &HirFunction,
        args: &[HirExpr],
        lookup: &Lookup<'_>,
    ) -> Self {
        let mut bindings = Self::default();
        for (param, arg) in function.params.iter().zip(args) {
            if !param.mutable {
                if let Some(value) = self.value(arg, lookup) {
                    bindings.bind(&param.name, Some(value));
                }
            }
        }
        bindings
    }

    pub(super) fn value(&self, expr: &HirExpr, lookup: &Lookup<'_>) -> Option<KnownValue> {
        use HirExprKind::*;
        match &expr.kind {
            FnValue(identity) | MemoizedFunctionValue(identity) => {
                Some(KnownValue::Function(identity.symbol.clone()))
            }
            Var(name) => self.0.get(name).cloned(),
            AddrOf(inner) if lookup.shared_target(expr.ty).is_some() => self.value(inner, lookup),
            Deref(inner) if lookup.shared_target(inner.ty).is_some() => self.value(inner, lookup),
            StructConstruct { fields, .. } | TupleConstruct { items: fields } => {
                let mut known = BTreeMap::new();
                for (index, field) in fields.iter().enumerate() {
                    // 再帰型では参照を経由して同じ型に戻り得る。格納された参照は
                    // 追跡せず、値として構築した部分の有限な木だけを環境に渡す。
                    if matches!(lookup.kind(field.ty), TypeKind::Reference(..)) {
                        continue;
                    }
                    if let Some(value) = self.value(field, lookup) {
                        known.insert(index, value);
                    }
                }
                (!known.is_empty()).then_some(KnownValue::Fields(known))
            }
            Intrinsic { name, args, .. } => {
                let [owner, selector] = args.as_slice() else {
                    return None;
                };
                let ty = match FieldAccessorKind::from_intrinsic_name(name)? {
                    FieldAccessorKind::Get => owner.ty,
                    FieldAccessorKind::GetRef => lookup.shared_target(owner.ty)?,
                    FieldAccessorKind::Put => return None,
                };
                let index = match &selector.kind {
                    LiteralI32(value) => usize::try_from(*value).ok()?,
                    LiteralStr(id) => crate::layout::aggregate_field_index(
                        lookup.types,
                        ty,
                        lookup.strings.get(*id as usize)?,
                    )?,
                    _ => return None,
                };
                let KnownValue::Fields(mut fields) = self.value(owner, lookup)? else {
                    return None;
                };
                fields.remove(&index)
            }
            _ => None,
        }
    }
}

impl Lookup<'_> {
    fn kind(&self, ty: TypeId) -> &TypeKind {
        self.types
            .get_ref(self.types.resolve_named_type_id(self.types.resolve_id(ty)))
    }

    fn shared_target(&self, ty: TypeId) -> Option<TypeId> {
        match self.kind(ty) {
            TypeKind::Reference(inner, false) => Some(*inner),
            _ => None,
        }
    }
}

/// 関数値が不変の引数に束縛され、呼び出し先としてのみ使われるなら、
/// 実際の呼び出し箇所で引数を揃えて到達可能性を判定できる。保存、返却、
/// 再束縛、未使用の場合は、実引数の分からない関数値としても本体を調べる。
pub(super) fn only_invoked(function: &HirFunction, index: usize) -> bool {
    use crate::hir::HirBody;
    use HirExprKind::*;
    let Some(param) = function.params.get(index) else {
        return false;
    };
    let HirBody::Block(block) = &function.body else {
        return false;
    };
    if param.mutable {
        return false;
    }
    let mut invoked = false;
    let mut pending = block
        .lines
        .iter()
        .map(|line| &line.expr)
        .collect::<alloc::vec::Vec<_>>();
    while let Some(expr) = pending.pop() {
        match &expr.kind {
            CallIndirect { callee, args, .. } => {
                if matches!(&callee.kind, Var(name) if name == &param.name) {
                    invoked = true;
                } else {
                    pending.push(callee);
                }
                pending.extend(args);
            }
            Var(name) | Drop { name } if name == &param.name => return false,
            Let { name, value, .. } | Set { name, value } => {
                if name == &param.name {
                    return false;
                }
                pending.push(value);
            }
            Call { args, .. } | Intrinsic { args, .. } => pending.extend(args),
            If {
                cond,
                then_branch,
                else_branch,
            } => {
                pending.push(cond);
                pending.push(then_branch);
                pending.push(else_branch);
            }
            While { cond, body } => {
                pending.push(cond);
                pending.push(body);
            }
            Match { scrutinee, arms } => {
                pending.push(scrutinee);
                for arm in arms {
                    if arm.bind_local.as_ref() == Some(&param.name) {
                        return false;
                    }
                    pending.push(&arm.body);
                }
            }
            EnumConstruct { payload, .. } => pending.extend(payload.as_deref()),
            StructConstruct { fields, .. } | TupleConstruct { items: fields } => {
                pending.extend(fields)
            }
            Block(body) => pending.extend(body.lines.iter().map(|line| &line.expr)),
            AddrOf(inner) | Deref(inner) => pending.push(inner),
            LiteralI32(_)
            | LiteralI64(_)
            | LiteralF32(_)
            | LiteralBool(_)
            | LiteralStr(_)
            | Unit
            | Var(_)
            | FnValue(_)
            | MemoizedFunctionValue(_)
            | Drop { .. } => {}
        }
    }
    invoked
}
