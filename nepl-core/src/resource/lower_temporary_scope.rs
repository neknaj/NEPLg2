extern crate alloc;

use alloc::vec::Vec;

use crate::span::Span;
use crate::types::TypeCtx;

use super::lower_temporary_scope_op::push_copy_state_only_temporary_from_op;
use super::model::{Place, PlaceRoot, ResourceOp};

pub(super) fn push_line_temporary_scope(
    types: &TypeCtx,
    ops: &mut Vec<ResourceOp>,
    op_start: usize,
    value: &Place,
    discarded: bool,
    span: Span,
) {
    let mut temporary_locals = copy_state_only_temporaries_from_ops(types, &ops[op_start..]);
    // 文末で破棄する式にも、ローカル変数と同じ所有権検査を適用する。
    if discarded
        && matches!(value.root, PlaceRoot::Temporary(_))
        && !types.is_copy(value.ty)
        && super::owner_summary_owner_token_type::type_contains_owner_token(types, value.ty)
    {
        temporary_locals.push(value.clone());
    }
    if temporary_locals.is_empty() {
        return;
    }
    ops.push(ResourceOp::EndScope {
        locals: temporary_locals,
        result: (!discarded).then(|| value.clone()),
        span,
    });
}

fn copy_state_only_temporaries_from_ops(types: &TypeCtx, ops: &[ResourceOp]) -> Vec<Place> {
    let mut temporaries = Vec::new();
    for op in ops {
        push_copy_state_only_temporary_from_op(types, op, &mut temporaries);
    }
    temporaries
}
