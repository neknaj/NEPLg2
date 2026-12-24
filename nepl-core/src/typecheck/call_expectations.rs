//! Propagate constraints through a chain without choosing a declaration.
//!
//! An incomplete result such as `Result (Stack i32) .` already rules out a
//! producer of `Result (Vec .) .`. Only facts shared by the viable candidates
//! are passed upstream. Normal overload selection still checks each call.

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{Literal, PrefixItem, Symbol};
use crate::hir::HirExprKind;
use crate::types::{TypeId, TypeKind};

use super::{BlockChecker, StackEntry};

impl BlockChecker<'_> {
    /// Return input types in reverse pipe order, ready for the forward sweep.
    /// The result of a stage constrains its input only through its signature.
    pub(super) fn pipe_input_types(
        &mut self,
        items: &[PrefixItem],
        mut expected: Option<TypeId>,
    ) -> Vec<Option<TypeId>> {
        let mut inputs = Vec::new();
        let mut end = items.len();
        for (pos, item) in items.iter().enumerate().rev() {
            if !matches!(item, PrefixItem::Pipe(_)) {
                continue;
            }
            expected = self.pipe_stage_input(&items[pos + 1..end], expected);
            inputs.push(expected);
            end = pos;
        }
        inputs
    }

    fn pipe_stage_input(
        &mut self,
        items: &[PrefixItem],
        expected: Option<TypeId>,
    ) -> Option<TypeId> {
        let (PrefixItem::Symbol(Symbol::Ident(id, type_args, false)), args) =
            items.split_first()?
        else {
            return None;
        };
        if !type_args.is_empty() {
            return None;
        }
        let lookup = self.lookup_callable_apply_bindings(&id.name, false, id.span);
        let signatures = if lookup.has_function_value_binding {
            vec![self.lookup_unqualified_value_for_read(id, true)?.ty]
        } else {
            lookup
                .bindings
                .into_iter()
                .map(|binding| binding.ty)
                .collect()
        };
        // An expression of unknown extent may consume the following items.
        // Only use arguments whose positions are unambiguous at this point.
        let mut known = Vec::new();
        let mut arity = Some(args.len() + 1);
        for (idx, arg) in args.iter().enumerate() {
            let ty = match arg {
                PrefixItem::Literal(Literal::Int(_), _) => self.ctx.i32(),
                PrefixItem::Literal(Literal::Float(_), _) => self.ctx.f32(),
                PrefixItem::Literal(Literal::Bool(_), _) => self.ctx.bool(),
                PrefixItem::Literal(Literal::Str(_), _) => self.ctx.str(),
                PrefixItem::Literal(Literal::Unit, _) => self.ctx.unit(),
                PrefixItem::Literal(Literal::Char(_), _) => continue,
                PrefixItem::Symbol(Symbol::Ident(name, _, false)) => {
                    let Some(value) = self.lookup_unqualified_value_for_read(name, false) else {
                        arity = None;
                        break;
                    };
                    if matches!(
                        self.ctx.get(self.ctx.resolve_id(value.ty)),
                        TypeKind::Function { .. }
                    ) {
                        arity = None;
                        break;
                    }
                    value.ty
                }
                _ => {
                    arity = None;
                    break;
                }
            };
            known.push((idx + 1, ty));
        }
        self.project_argument_type(&signatures, 0, expected, &known, arity)
    }

    /// In `f g h x` each open call consumes the value produced by the
    /// following one. Completed arguments before it refine the same signature.
    pub(super) fn prefix_chain_input(
        &mut self,
        stack: &[StackEntry],
        start: usize,
        end: usize,
        expected: TypeId,
    ) -> Option<TypeId> {
        let mut result = Some(expected);
        let mut pos = start;
        while pos < end {
            let entry = &stack[pos];
            if entry.assign.is_some() || !self.stack_entry_is_open_call(entry) {
                return None;
            }
            let next = (pos + 1..end)
                .find(|&i| self.stack_entry_is_open_call(&stack[i]))
                .unwrap_or(end);
            let known = stack[pos + 1..next]
                .iter()
                .enumerate()
                .map(|(i, arg)| (i, arg.ty))
                .collect::<Vec<_>>();
            let signatures = match &entry.expr.kind {
                HirExprKind::Var(name) if entry.type_args.is_empty() => {
                    let lookup = self.lookup_callable_apply_bindings(name, false, entry.expr.span);
                    if lookup.has_function_value_binding || lookup.bindings.is_empty() {
                        vec![entry.ty]
                    } else {
                        lookup
                            .bindings
                            .into_iter()
                            .map(|binding| binding.ty)
                            .collect()
                    }
                }
                _ if entry.type_args.is_empty() => vec![entry.ty],
                _ => return None,
            };
            result = self.project_argument_type(&signatures, known.len(), result, &known, None);
            pos = next;
        }
        result
    }

    pub(super) fn project_argument_type(
        &mut self,
        signatures: &[TypeId],
        index: usize,
        expected: Option<TypeId>,
        known: &[(usize, TypeId)],
        arity: Option<usize>,
    ) -> Option<TypeId> {
        let mut common = None;
        for &signature in signatures {
            let checkpoint = self.ctx.checkpoint();
            let signature = self.independent_type(signature);
            let (ty, _, _) = self.ctx.instantiate(signature);
            let TypeKind::Function { params, result, .. } = self.ctx.get(ty) else {
                self.ctx.rollback(checkpoint);
                continue;
            };
            if index >= params.len() || arity.is_some_and(|arity| params.len() != arity) {
                self.ctx.rollback(checkpoint);
                continue;
            }
            let matches = expected.is_none_or(|expected| {
                let target = self.independent_type(expected);
                self.ctx.unify(result, target).is_ok()
            }) && known.iter().all(|&(pos, actual)| {
                let ty = self.independent_type(actual);
                params
                    .get(pos)
                    .is_some_and(|&param| self.ctx.unify(param, ty).is_ok())
            });
            if !matches {
                self.ctx.rollback(checkpoint);
                continue;
            }
            let input = self.ctx.resolve_id(params[index]);
            self.ctx.commit(checkpoint);
            common = Some(match common {
                None => input,
                Some(previous) => self.merge_expected_argument_type(previous, input)?,
            });
        }
        common.filter(|&ty| {
            !matches!(self.ctx.get(ty), TypeKind::Var(_)) || self.ctx.is_rigid_parameter(ty)
        })
    }

    /// Each candidate must see independent holes. In particular one choice
    /// of an error payload must not rule out another candidate.
    fn independent_type(&mut self, ty: TypeId) -> TypeId {
        let ty = self.ctx.resolve_id(ty);
        let mut mapping = BTreeMap::new();
        if !super::hir_finalize::type_contains_unbound_var_outside(self.ctx, ty, &[]) {
            return ty;
        }
        for (id, binding) in self.ctx.snapshot_type_var_bindings(ty) {
            if binding.is_some() || self.ctx.is_rigid_parameter(id) {
                continue;
            }
            if let TypeKind::Var(var) = self.ctx.get(id) {
                if var.label.is_none() {
                    let fresh = self.ctx.fresh_var(None);
                    self.ctx
                        .set_var_capabilities(fresh, var.copy_cap, var.clone_cap, var.drop_cap);
                    mapping.insert(id, fresh);
                }
            }
        }
        if mapping.is_empty() {
            ty
        } else {
            self.ctx.substitute(ty, &mapping)
        }
    }
}
