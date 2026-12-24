//! Ownership obligations of a concrete type. A reference never transfers its referent.
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId, TypeKind};

/// Products may be consumed one field at a time. For sums, the active variant
/// determines which obligation is transferred to a pattern binding.
#[derive(Clone, Debug)]
pub(crate) enum LinearShape {
    Fields(Vec<(usize, LinearShape)>),
    Enum {
        explicit: bool,
        payloads: Vec<String>,
    },
    Boxed,
}

impl LinearShape {
    pub(crate) fn of(types: &TypeCtx, ty: TypeId) -> Option<Self> {
        Self::resolve(types, ty, &BTreeMap::new(), &mut BTreeSet::new())
    }

    fn resolve(
        types: &TypeCtx,
        ty: TypeId,
        bindings: &BTreeMap<TypeId, Option<Self>>,
        visiting: &mut BTreeSet<TypeId>,
    ) -> Option<Self> {
        let ty = types.resolve_named_type_id(ty);
        if let Some(shape) = bindings.get(&ty) {
            return shape.clone();
        }
        if !visiting.insert(ty) {
            return None;
        }
        let shape = match types.get_ref(ty) {
            TypeKind::Apply { base, args } => {
                let base = types.resolve_named_type_id(*base);
                let params = match types.get_ref(base) {
                    TypeKind::Struct { type_params, .. } | TypeKind::Enum { type_params, .. } => {
                        type_params.as_slice()
                    }
                    _ => &[],
                };
                // Resolve arguments in the caller's environment. Rebinding a parameter
                // first would lose the outer T in e.g. Wrapper<Option<T>>.
                let mut nested = bindings.clone();
                for (&param, &arg) in params.iter().zip(args) {
                    let shape = Self::resolve(types, arg, bindings, visiting);
                    nested.insert(types.resolve_id(param), shape);
                }
                Self::resolve(types, base, &nested, visiting)
            }
            TypeKind::Struct { fields, .. } | TypeKind::Tuple { items: fields } => {
                let fields = fields
                    .iter()
                    .enumerate()
                    .filter_map(|(index, &field)| {
                        Self::resolve(types, field, bindings, visiting).map(|shape| (index, shape))
                    })
                    .collect::<Vec<_>>();
                (!fields.is_empty()).then_some(Self::Fields(fields))
            }
            TypeKind::Enum {
                is_linear,
                variants,
                ..
            } => {
                let payloads = variants
                    .iter()
                    .filter_map(|variant| {
                        Self::resolve(types, variant.payload?, bindings, visiting)?;
                        Some(variant.name.clone())
                    })
                    .collect::<Vec<_>>();
                (*is_linear || !payloads.is_empty()).then_some(Self::Enum {
                    explicit: *is_linear,
                    payloads,
                })
            }
            TypeKind::Box(inner) => {
                Self::resolve(types, *inner, bindings, visiting).map(|_| Self::Boxed)
            }
            TypeKind::Reference(..)
            | TypeKind::Function { .. }
            | TypeKind::Var(_)
            | TypeKind::Named(_)
            | TypeKind::Unit
            | TypeKind::Never
            | TypeKind::I32
            | TypeKind::U8
            | TypeKind::F32
            | TypeKind::Char
            | TypeKind::Str
            | TypeKind::Bool => None,
        };
        visiting.remove(&ty);
        shape
    }
}
