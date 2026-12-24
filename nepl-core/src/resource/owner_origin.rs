use alloc::collections::BTreeMap;

use crate::span::Span;

use super::model::{visit_ops, Place, PlaceRoot, ResourceFunction, ResourceOp};

/// 未解放の値があるときだけ、宣言、パターン、式の位置を関数内の格納場所に対応させる。
pub(super) fn owner_origins(function: &ResourceFunction) -> BTreeMap<PlaceRoot, Span> {
    let mut origins = BTreeMap::new();
    for block in &function.blocks {
        visit_ops(&block.ops, &mut |op| collect_origin(op, &mut origins));
    }
    origins
}

fn collect_origin(op: &ResourceOp, origins: &mut BTreeMap<PlaceRoot, Span>) {
    match op {
        ResourceOp::DeclareLocal { place, span, .. } => {
            remember(origins, place, *span);
        }
        ResourceOp::Expr { output, span, .. }
        | ResourceOp::Call { output, span, .. }
        | ResourceOp::IndirectCall { output, span, .. }
        | ResourceOp::Construct { output, span, .. }
        | ResourceOp::Branch { output, span, .. }
        | ResourceOp::RawMemory { output, span, .. } => {
            remember(origins, output, *span);
        }
        ResourceOp::Match {
            output, arms, span, ..
        } => {
            remember(origins, output, *span);
            for arm in arms {
                if let Some(place) = &arm.bind_local {
                    remember(origins, place, arm.span);
                }
            }
        }
        _ => {}
    }
}

fn remember(origins: &mut BTreeMap<PlaceRoot, Span>, place: &Place, span: Span) {
    let span = match &place.root {
        PlaceRoot::Local(name) => crate::hir::discard_span(name).unwrap_or(span),
        PlaceRoot::Temporary(_) => span,
        _ => return,
    };
    origins.entry(place.root.clone()).or_insert(span);
}
