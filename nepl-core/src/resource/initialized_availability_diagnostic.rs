extern crate alloc;

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use crate::span::Span;

use super::initialized::ResourceCheckEngine;
use super::model::{
    CellState, Place, PlaceRoot, RawMemoryOp, ResourceFunction, ResourceId, ResourceOp,
};
use super::report::{ResourceCheckDiagnostic, ResourceCheckOperation};

impl ResourceCheckEngine<'_> {
    pub(super) fn push_unavailable(
        &mut self,
        operation: ResourceCheckOperation,
        place: &Place,
        state: CellState,
        span: Span,
    ) {
        self.diagnostics
            .push(ResourceCheckDiagnostic::CellUnavailable {
                function: String::from(self.function),
                operation,
                place: place.clone(),
                state,
                span,
            });
    }
}

/// 読み出しに失敗した式に由来する一時値の診断を除く。
/// 局所変数とポインタの参照先は独立した検査対象として残す。
pub(super) fn retain_primary_cell_diagnostics(
    function: &ResourceFunction,
    diagnostics: &mut Vec<ResourceCheckDiagnostic>,
) {
    if diagnostics.len() < 2 {
        return;
    }
    let mut failed = BTreeSet::new();
    for block in &function.blocks {
        collect_failed_expressions(&block.ops, diagnostics, &mut failed);
    }
    diagnostics.retain(|diagnostic| {
        !matches!(diagnostic, ResourceCheckDiagnostic::CellUnavailable {
            place,
            state: CellState::Uninit,
            ..
        } if failed_temporary(place, &failed))
    });
}

fn failed_temporary(place: &Place, failed: &BTreeSet<ResourceId>) -> bool {
    place.projections.is_empty()
        && matches!(place.root, PlaceRoot::Temporary(id) if failed.contains(&id))
}

fn collect_failed_expressions(
    ops: &[ResourceOp],
    diagnostics: &[ResourceCheckDiagnostic],
    failed: &mut BTreeSet<ResourceId>,
) {
    for op in ops {
        let output = match op {
            ResourceOp::Read {
                source,
                output,
                span,
            } if diagnostics.iter().any(|d| {
                matches!(d,
                    ResourceCheckDiagnostic::CellUnavailable {
                        operation: ResourceCheckOperation::Read,
                        place, span: at, ..
                    } if place == source && at == span
                )
            }) =>
            {
                output
            }
            ResourceOp::RawMemory {
                operation: RawMemoryOp::Load | RawMemoryOp::LoadU8,
                output,
                span,
                ..
            } if !span.is_empty()
                && diagnostics.iter().any(|d| {
                    matches!(d,
                        ResourceCheckDiagnostic::CellUnavailable {
                            operation: ResourceCheckOperation::RawMemoryLoadCell
                                | ResourceCheckOperation::RawMemoryLoadAddress,
                            span: at, ..
                        } if at == span
                    )
                }) =>
            {
                output
            }
            ResourceOp::Call { args, output, .. }
            | ResourceOp::IndirectCall { args, output, .. }
            | ResourceOp::Construct {
                inputs: args,
                output,
                ..
            } if args.iter().any(|arg| failed_temporary(arg, failed)) => output,
            ResourceOp::Branch {
                then_ops, else_ops, ..
            } => {
                collect_failed_expressions(then_ops, diagnostics, failed);
                collect_failed_expressions(else_ops, diagnostics, failed);
                continue;
            }
            ResourceOp::Loop {
                condition_ops,
                body_ops,
                ..
            } => {
                collect_failed_expressions(condition_ops, diagnostics, failed);
                collect_failed_expressions(body_ops, diagnostics, failed);
                continue;
            }
            ResourceOp::Match { arms, .. } => {
                for arm in arms {
                    collect_failed_expressions(&arm.ops, diagnostics, failed);
                }
                continue;
            }
            _ => continue,
        };
        if let PlaceRoot::Temporary(id) = output.root {
            failed.insert(id);
        }
    }
}
