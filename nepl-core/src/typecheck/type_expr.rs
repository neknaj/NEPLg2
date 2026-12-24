use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::ast::TypeExpr;
use crate::types::{TypeCtx, TypeId, TypeKind};

/// A label is visible from its declaration (or its first use) to the end of
/// the enclosing scope. A scope inherits the identity of each outer variable.
#[derive(Clone, Default)]
pub(super) struct LabelEnv {
    bindings: Vec<(String, TypeId)>,
}

impl LabelEnv {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn get(&self, name: &str) -> Option<&TypeId> {
        self.bindings
            .iter()
            .rev()
            .find(|(label, _)| label == name)
            .map(|(_, ty)| ty)
    }

    pub(super) fn insert(&mut self, name: String, id: TypeId) {
        self.bindings.push((name, id));
    }

    pub(super) fn mark(&self) -> usize {
        self.bindings.len()
    }

    pub(super) fn restore(&mut self, mark: usize) {
        self.bindings.truncate(mark);
    }
}

#[derive(Debug)]
pub(super) struct StringTable {
    map: BTreeMap<String, u32>,
    items: Vec<String>,
}

impl StringTable {
    pub(super) fn new() -> Self {
        Self {
            map: BTreeMap::new(),
            items: Vec::new(),
        }
    }

    pub(super) fn intern(&mut self, s: String) -> u32 {
        if let Some(id) = self.map.get(&s) {
            *id
        } else {
            let id = self.items.len() as u32;
            self.items.push(s.clone());
            self.map.insert(s, id);
            id
        }
    }

    pub(super) fn get(&self, id: u32) -> Option<&String> {
        self.items.get(id as usize)
    }

    pub(super) fn into_vec(self) -> Vec<String> {
        self.items
    }
}

pub(super) fn type_from_expr(ctx: &mut TypeCtx, labels: &mut LabelEnv, t: &TypeExpr) -> TypeId {
    type_from_annotation(ctx, labels, t, &mut |_, _| {})
}

pub(super) fn type_from_annotation(
    ctx: &mut TypeCtx,
    labels: &mut LabelEnv,
    t: &TypeExpr,
    label_used: &mut impl FnMut(TypeId, crate::span::Span),
) -> TypeId {
    match t.as_unspanned() {
        TypeExpr::Unit => ctx.unit(),
        TypeExpr::I32 => ctx.i32(),
        TypeExpr::U8 => ctx.u8(),
        TypeExpr::F32 => ctx.f32(),
        TypeExpr::Bool => ctx.bool(),
        TypeExpr::Char => ctx.char(),
        TypeExpr::Str => ctx.str(),
        TypeExpr::Never => ctx.never(),
        TypeExpr::Named(name) => match intrinsic_type_from_name(ctx, name) {
            Some(ty) => ty,
            None => {
                // Only the implicit trait receiver uses an unprefixed label.
                // A declaration of `.Item` must not hide a type named `Item`.
                if name == "Self" {
                    if let Some(id) = labels.get(name) {
                        return *id;
                    }
                }
                if let Some(id) = ctx.lookup_named(name) {
                    id
                } else {
                    ctx.register_named(name.clone(), TypeKind::Named(name.clone()))
                }
            }
        },
        TypeExpr::Apply(base, args) => {
            let b = type_from_annotation(ctx, labels, base, label_used);
            let mut arg_tys = Vec::new();
            for a in args {
                arg_tys.push(type_from_annotation(ctx, labels, a, label_used));
            }
            ctx.apply(b, arg_tys)
        }
        TypeExpr::Label(label) => {
            let id = if let Some(name) = label {
                if let Some(existing) = labels.get(name) {
                    *existing
                } else {
                    let id = ctx.fresh_var(None);
                    labels.insert(name.clone(), id);
                    id
                }
            } else {
                ctx.fresh_var(None)
            };
            label_used(id, t.span());
            id
        }
        TypeExpr::Function {
            params,
            result,
            effect,
        } => {
            let mut p = Vec::new();
            for ty in params {
                p.push(type_from_annotation(ctx, labels, ty, label_used));
            }
            let r = type_from_annotation(ctx, labels, result, label_used);
            ctx.function(Vec::new(), p, r, *effect)
        }
        TypeExpr::Tuple(items) => {
            let mut elems = Vec::new();
            for ty in items {
                elems.push(type_from_annotation(ctx, labels, ty, label_used));
            }
            ctx.tuple(elems)
        }
        TypeExpr::Boxed(inner) => {
            let i = type_from_annotation(ctx, labels, inner, label_used);
            ctx.box_ty(i)
        }
        TypeExpr::Reference(inner, is_mut) => {
            let i = type_from_annotation(ctx, labels, inner, label_used);
            ctx.reference(i, *is_mut)
        }
        TypeExpr::Spanned(inner, _) => type_from_annotation(ctx, labels, inner, label_used),
    }
}

fn intrinsic_type_from_name(ctx: &mut TypeCtx, name: &str) -> Option<TypeId> {
    match name {
        "unit" => Some(ctx.unit()),
        "i32" => Some(ctx.i32()),
        "u8" => Some(ctx.u8()),
        "f32" => Some(ctx.f32()),
        "bool" => Some(ctx.bool()),
        "char" => Some(ctx.char()),
        "str" => Some(ctx.str()),
        "never" => Some(ctx.never()),
        _ => None,
    }
}
