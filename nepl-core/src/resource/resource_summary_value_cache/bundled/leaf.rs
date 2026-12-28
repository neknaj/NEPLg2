//! 配布時の検査を利用できる Resource IR の部分集合。
//! 純粋な直接呼び出しでは宣言の位置を記録し、その宣言の検査結果も照合する。
//! 入れ子の命令も同一の走査で検査し、未対応の演算を含む関数は全体を除外する。

use alloc::vec::Vec;

use crate::resource::model::{
    EffectOp, Place, PlaceRoot, RawAddressViewKind, RawBodyKind, ResourceExprKind,
    ResourceFunction, ResourceOp, ResourceTerminator,
};
use crate::span::{FileId, Span};
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::super::body_hash::{write_body, BodySink};
use super::super::context::{op_span, terminator_span};
use super::super::key::normalize_definition_span_mangle;

use super::dependencies::Targets;

mod direct;

#[cfg(test)]
pub(super) fn witness(types: &TypeCtx, function: &ResourceFunction) -> Option<Vec<u8>> {
    with_targets(types, function, None).map(|(body, _)| body)
}

pub(super) fn with_targets(
    types: &TypeCtx,
    function: &ResourceFunction,
    targets: Option<&Targets<'_>>,
) -> Option<(Vec<u8>, Vec<usize>)> {
    if !function.type_params.is_empty() || function.span.start >= function.span.end {
        return None;
    }
    let mut sink = Witness {
        file: function.span.file_id,
        bytes: Vec::new(),
        targets,
        calls: Vec::new(),
        checked_tail: 0,
        offset_view: false,
    };
    sink.write_str(&function.origin_name);
    sink.write_str(&normalize_definition_span_mangle(&function.name));
    sink.write_span(function.span)?;
    for block in &function.blocks {
        if matches!(block.terminator, ResourceTerminator::RawBody { kind: RawBodyKind::LlvmIr, .. }) {
            return None;
        }
        sink.write_span(block.span)?;
        sink.write_span(terminator_span(&block.terminator))?;
    }
    write_body(&mut sink, types, function)?;
    if sink.checked_tail != 0 {
        return None;
    }
    Some((sink.bytes, sink.calls))
}

struct Witness<'a, 'm> {
    file: FileId,
    bytes: Vec<u8>,
    targets: Option<&'a Targets<'m>>,
    calls: Vec<usize>,
    checked_tail: usize,
    offset_view: bool,
}

impl Witness<'_, '_> {
    fn write_span(&mut self, span: Span) -> Option<()> {
        if span.file_id != self.file || span.start > span.end {
            return None;
        }
        self.bytes.extend_from_slice(&span.start.to_le_bytes());
        self.bytes.extend_from_slice(&span.end.to_le_bytes());
        Some(())
    }
}

impl BodySink for Witness<'_, '_> {
    fn write_str(&mut self, value: &str) {
        self.write_usize(value.len());
        self.bytes.extend_from_slice(value.as_bytes());
    }

    fn write_u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn write_i64(&mut self, value: i64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn write_i32(&mut self, value: i32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn write_bool(&mut self, value: bool) {
        self.bytes.push(u8::from(value));
    }

    fn write_type(&mut self, types: &TypeCtx, ty: TypeId) -> Option<()> {
        let ty = types.resolve_id(ty);
        let tag = match types.get_ref(ty) {
            TypeKind::Unit => 0,
            TypeKind::I32 => 1,
            TypeKind::U8 => 2,
            TypeKind::F32 => 3,
            TypeKind::Bool => 4,
            TypeKind::Char => 5,
            TypeKind::Never => 6,
            _ => return None,
        };
        if types.compiler_memory_type(ty).is_some() || types.has_drop(ty) {
            return None;
        }
        self.bytes.push(tag);
        self.write_bool(types.is_copy(ty));
        self.write_bool(types.has_clone(ty));
        Some(())
    }

    fn check_place(&mut self, place: &Place) -> Option<()> {
        if (!self.offset_view && !place.projections.is_empty())
            || matches!(place.root, PlaceRoot::Storage(_) | PlaceRoot::Unknown)
        {
            return None;
        }
        Some(())
    }

    fn check_op(&mut self, ops: &[ResourceOp], index: usize) -> Option<()> {
        use ResourceExprKind as Expr;
        let op = &ops[index];
        self.offset_view = false;
        if self.checked_tail > 0 {
            self.checked_tail -= 1;
            self.offset_view = matches!(op, ResourceOp::RawAddressView {
                kind: RawAddressViewKind::Offset, ..
            });
            return self.write_span(op_span(op));
        }
        match op {
            ResourceOp::CallEffect { effect: EffectOp::Pure, span } => self.write_span(*span),
            ResourceOp::CallEffect { effect, span } => {
                let ResourceOp::Call { effect: next, span: at, .. } = ops.get(index + 1)? else {
                    return None;
                };
                if effect != next || span != at {
                    return None;
                }
                self.write_span(*span)
            }
            ResourceOp::Call { .. } => self.check_direct(ops, index),
            ResourceOp::Expr {
                kind: Expr::Literal | Expr::LiteralI32(_) | Expr::LiteralStrBytes(_)
                    | Expr::LocalRead | Expr::Branch
                    | Expr::Loop | Expr::Block | Expr::Let | Expr::Set | Expr::Intrinsic
                    | Expr::Drop,
                ..
            }
            | ResourceOp::DeclareLocal { .. }
            | ResourceOp::Read { .. }
            | ResourceOp::Assign { .. }
            | ResourceOp::Move { .. }
            | ResourceOp::EndScope { .. }
            | ResourceOp::Drop { .. }
            | ResourceOp::Branch { .. }
            | ResourceOp::Loop { .. } => self.write_span(op_span(op)),
            _ => None,
        }
    }
}
