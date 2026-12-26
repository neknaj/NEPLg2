extern crate alloc;

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use crate::span::Span;
use crate::types::TypeCtx;

use super::condition_fact::condition_fact_truth;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{
    CellState, Place, PlaceRoot, RawMemoryOp, ResourceFunction, ResourceId, ResourceOp,
};
use super::place_utils::{place_is_never, places_overlap};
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
                moved_at: Vec::new(),
            });
    }
}

/// 診断を生じた式から派生する一時値を追跡する。移動済みの局所変数に
/// ついては、再初期化で無効になった移動と、別の分岐内の移動を除外する。
pub(super) fn retain_primary_cell_diagnostics(
    function: &ResourceFunction,
    types: &TypeCtx,
    diagnostics: &mut Vec<ResourceCheckDiagnostic>,
) {
    if diagnostics.is_empty() {
        return;
    }
    let mut trace = DiagnosticTrace {
        types,
        diagnostics,
        failed: BTreeSet::new(),
    };
    for block in &function.blocks {
        trace.visit(&block.ops, &mut MoveSites::default());
    }
    let failed = trace.failed;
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

/// この経路で移動した値を表す。局所変数の一部を再初期化した場合は、
/// その部分に含まれる移動位置だけを取り除く。
#[derive(Clone, Default)]
struct MoveSites<'a>(Vec<(&'a Place, Span)>);

impl<'a> MoveSites<'a> {
    fn reset(&mut self, target: &Place) {
        self.0
            .retain(|(source, _)| source.suffix_after(target).is_none());
    }

    fn merge(&mut self, other: Self) {
        for site in other.0 {
            if !self.0.contains(&site) {
                self.0.push(site);
            }
        }
    }
}

struct DiagnosticTrace<'a> {
    types: &'a TypeCtx,
    diagnostics: &'a mut [ResourceCheckDiagnostic],
    failed: BTreeSet<ResourceId>,
}

impl DiagnosticTrace<'_> {
    fn access_failed<'a>(
        &mut self,
        sites: &mut MoveSites<'a>,
        source: &'a Place,
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        let mut failed = failed_temporary(source, &self.failed);
        let mut track = false;
        for diagnostic in &mut *self.diagnostics {
            let ResourceCheckDiagnostic::CellUnavailable {
                operation: access,
                place,
                state,
                span: at,
                moved_at,
                ..
            } = diagnostic
            else {
                continue;
            };
            let direct = *access == operation && *at == span && place == source;
            failed |= direct;
            if matches!(state, CellState::Moved | CellState::MaybeMoved)
                && matches!(source.root, PlaceRoot::Local(_))
                && places_overlap(place, source)
            {
                track = true;
                if direct {
                    for &(prior, origin) in &sites.0 {
                        if places_overlap(prior, source)
                            && origin != span
                            && !moved_at.iter().any(|(_, at)| *at == origin)
                        {
                            moved_at.push((prior.clone(), origin));
                        }
                    }
                }
            }
        }
        if track
            && !failed
            && !span.is_empty()
            && (operation == ResourceCheckOperation::Move
                || (operation == ResourceCheckOperation::Read && !self.types.is_copy(source.ty)))
        {
            sites.reset(source);
            sites.0.push((source, span));
        }
        failed
    }

    fn visit<'a>(&mut self, ops: &'a [ResourceOp], sites: &mut MoveSites<'a>) {
        use ResourceCheckOperation as Access;

        for op in ops {
            let output = match op {
                ResourceOp::DeclareLocal { place, .. } => {
                    sites.reset(place);
                    continue;
                }
                ResourceOp::EndScope { locals, .. } => {
                    for local in locals {
                        sites.reset(local);
                    }
                    continue;
                }
                ResourceOp::Assign { target, value, .. } => {
                    if !failed_temporary(value, &self.failed) {
                        sites.reset(target);
                    }
                    continue;
                }
                ResourceOp::Read {
                    source,
                    output,
                    span,
                } if self.access_failed(sites, source, Access::Read, *span) => output,
                ResourceOp::Move {
                    source,
                    output,
                    span,
                } if self.access_failed(sites, source, Access::Move, *span) => output,
                ResourceOp::Borrow {
                    source,
                    output,
                    span,
                    ..
                } if self.access_failed(sites, source, Access::Borrow, *span) => output,
                ResourceOp::RawMemory {
                    operation: RawMemoryOp::Load | RawMemoryOp::LoadU8,
                    output,
                    span,
                    ..
                } if !span.is_empty()
                    && self.diagnostics.iter().any(|d| {
                        matches!(d,
                            ResourceCheckDiagnostic::CellUnavailable {
                                operation: Access::RawMemoryLoadCell | Access::RawMemoryLoadAddress,
                                span: at, ..
                            } if at == span
                        )
                    }) =>
                {
                    output
                }
                ResourceOp::IndirectCall { callee, output, .. }
                    if failed_temporary(callee, &self.failed) =>
                {
                    output
                }
                ResourceOp::Call { args, output, .. }
                | ResourceOp::IndirectCall { args, output, .. }
                | ResourceOp::RawMemory { args, output, .. }
                | ResourceOp::Construct {
                    inputs: args,
                    output,
                    ..
                } if args.iter().any(|arg| failed_temporary(arg, &self.failed)) => output,
                ResourceOp::Branch {
                    condition,
                    condition_fact,
                    then_ops,
                    else_ops,
                    then_value,
                    else_value,
                    output,
                    ..
                } => {
                    let truth = condition_fact.as_ref().and_then(|fact| {
                        condition_fact_truth(&RawCellAddressAliases::default(), fact)
                    });
                    let mut failed = failed_temporary(condition, &self.failed);
                    let mut merged = MoveSites::default();
                    for (guard, body, value) in
                        [(true, then_ops, then_value), (false, else_ops, else_value)]
                    {
                        if truth == Some(!guard) {
                            continue;
                        }
                        let mut branch = sites.clone();
                        self.visit(body, &mut branch);
                        if !place_is_never(self.types, value) {
                            merged.merge(branch);
                            failed |= failed_temporary(value, &self.failed);
                        }
                    }
                    *sites = merged;
                    if !failed {
                        continue;
                    }
                    output
                }
                ResourceOp::Loop {
                    condition_ops,
                    body_ops,
                    ..
                } => {
                    self.visit(condition_ops, sites);
                    let mut iteration = sites.clone();
                    self.visit(body_ops, &mut iteration);
                    sites.merge(iteration);
                    continue;
                }
                ResourceOp::Match {
                    scrutinee,
                    arms,
                    output,
                    ..
                } => {
                    let mut merged = MoveSites::default();
                    let mut failed = failed_temporary(scrutinee, &self.failed);
                    for arm in arms {
                        let mut branch = sites.clone();
                        if let Some(local) = &arm.bind_local {
                            branch.reset(local);
                        }
                        self.visit(&arm.ops, &mut branch);
                        if !place_is_never(self.types, &arm.value) {
                            merged.merge(branch);
                            failed |= failed_temporary(&arm.value, &self.failed);
                        }
                    }
                    *sites = merged;
                    if !failed {
                        continue;
                    }
                    output
                }
                _ => continue,
            };
            if let PlaceRoot::Temporary(id) = output.root {
                self.failed.insert(id);
            }
        }
    }
}
